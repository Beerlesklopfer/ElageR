<!-- SPDX-FileCopyrightText: 2026 ElageR contributors -->
<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script>
  // Gerber view of the project's fabrication files (the set the board house gets):
  // pcb-stackup renders top, bottom and every single layer in the browser.
  import { api, qs } from '../lib/api.js';
  import { t } from '../lib/i18n.svelte.js';
  import { app } from '../lib/app.svelte.js';
  import { toast, fail } from '../lib/toast.svelte.js';

  let { path } = $props();

  let status = $state('idle'); // idle | loading | ready | empty | error
  let error = $state('');
  let dir = $state('');
  let layers = $state([]); // { name, side, type, url }
  let sides = $state({}); // top/bottom → url
  let shown = $state('top'); // 'top' | 'bottom' | layer index as string
  let urls = [];

  // single layers are drawn in the colour of their kind on the dark board background
  const COLOR = { copper: '#d8a040', soldermask: '#3f8f5f', silkscreen: '#f4f4f0', solderpaste: '#a8b0b8', drill: '#f0f0f0', outline: '#e8e080', drawing: '#9ab' };

  $effect(() => {
    const p = path;
    if (!p) return;
    let cancelled = false;
    status = 'loading';
    (async () => {
      try {
        const set = await api.get(`/gerbers${qs({ path: p })}`);
        if (!set.files.length) { if (!cancelled) status = 'empty'; return; }
        const [files, stackup, g2s] = await Promise.all([
          Promise.all(set.files.map(async (f) => ({ filename: f.name, gerber: await (await api.raw(`/files${qs({ path: f.path })}`)).text() }))),
          import('../lib/node-shim.js').then(() => import('pcb-stackup')).then((m) => m.default ?? m),
          import('../lib/node-shim.js').then(() => import('gerber-to-svg')).then((m) => m.default ?? m),
        ]);
        const s = await stackup(files, { outlineGapFill: 0.011 });
        if (cancelled) return;
        clear();
        sides = { top: blobUrl(s.top.svg), bottom: blobUrl(s.bottom.svg) };
        layers = s.layers
          .map((l, i) => ({
            name: l.filename,
            side: l.side,
            type: l.type,
            url: blobUrl(g2s.render(l.converter, { id: `${s.id}-l${i}`, color: COLOR[l.type] ?? '#ddd' })),
          }))
          .sort((a, b) => order(a) - order(b) || a.name.localeCompare(b.name));
        dir = set.dir;
        shown = 'top';
        status = 'ready';
      } catch (e) {
        if (!cancelled) { status = 'error'; error = e.message; }
      }
    })();
    return () => { cancelled = true; };
  });
  $effect(() => () => clear());

  const SIDE = { top: 0, inner: 1, bottom: 2, all: 3 };
  const order = (l) => (SIDE[l.side] ?? 4) * 10 + ['copper', 'soldermask', 'silkscreen', 'solderpaste', 'drill', 'outline'].indexOf(l.type);

  function blobUrl(svg) {
    const u = URL.createObjectURL(new Blob([svg], { type: 'image/svg+xml' }));
    urls.push(u);
    return u;
  }
  function clear() { urls.forEach((u) => URL.revokeObjectURL(u)); urls = []; }

  const current = $derived(shown === 'top' || shown === 'bottom' ? sides[shown] : layers[Number(shown)]?.url);
  const single = $derived(!(shown === 'top' || shown === 'bottom'));

  // zoom and pan: wheel zooms around the pointer, dragging moves
  let z = $state(1), x = $state(0), y = $state(0);
  let drag = null;
  $effect(() => { shown; z = 1; x = 0; y = 0; });
  function wheel(e) {
    e.preventDefault();
    const r = e.currentTarget.getBoundingClientRect();
    const px = e.clientX - r.left - r.width / 2, py = e.clientY - r.top - r.height / 2;
    const nz = Math.min(40, Math.max(0.5, z * Math.exp(-e.deltaY * 0.0015)));
    x = px - ((px - x) * nz) / z;
    y = py - ((py - y) * nz) / z;
    z = nz;
  }
  function down(e) { drag = { sx: e.clientX - x, sy: e.clientY - y }; e.currentTarget.setPointerCapture(e.pointerId); }
  function move(e) { if (drag) { x = e.clientX - drag.sx; y = e.clientY - drag.sy; } }

  async function openGerbview() {
    try { const r = await api.post('/open-gerbview', { path }); toast(t('gerber.opened', { n: r.opened })); } catch (e) { fail(e); }
  }
</script>

<div class="row bar">
  <h2 class="grow">{t('gerber.title')} {#if dir}<span class="muted small mono">{dir}</span>{/if}</h2>
  {#if app.info?.local}
    <button class="btn small" disabled={status !== 'ready'} onclick={openGerbview}>{t('gerber.open_gerbview')}</button>
  {/if}
</div>

{#if status === 'loading'}
  <p class="empty">{t('gerber.loading')}</p>
{:else if status === 'empty'}
  <p class="empty">{t('gerber.none')}</p>
{:else if status === 'error'}
  <p class="empty">{error}</p>
{:else if status === 'ready'}
  <div class="row bar wrap">
    <button class="btn small" class:on={shown === 'top'} onclick={() => (shown = 'top')}>{t('gerber.top')}</button>
    <button class="btn small" class:on={shown === 'bottom'} onclick={() => (shown = 'bottom')}>{t('gerber.bottom')}</button>
    <select aria-label={t('gerber.layer')} value={single ? shown : ''} onchange={(e) => e.currentTarget.value && (shown = e.currentTarget.value)}>
      <option value="">{t('gerber.layer')} …</option>
      {#each layers as l, i}<option value={String(i)}>{l.name} ({l.side} {l.type})</option>{/each}
    </select>
    <span class="grow"></span>
    <button class="btn small quiet" onclick={() => { z = 1; x = 0; y = 0; }}>{t('gerber.fit')}</button>
  </div>
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="stage" class:single onwheel={wheel} onpointerdown={down} onpointermove={move} onpointerup={() => (drag = null)}>
    {#if current}
      <img src={current} alt={shown} draggable="false" style:transform={`translate(${x}px, ${y}px) scale(${z})`} />
    {/if}
  </div>
  <p class="muted small">{t('gerber.hint')}</p>
{/if}

<style>
  .bar { margin-bottom: var(--s2); }
  .wrap { flex-wrap: wrap; }
  .btn.on { border-color: var(--copper); color: var(--copper); font-weight: 700; }
  .stage {
    height: min(70vh, 640px); border: 1px solid var(--line-2); border-radius: var(--r-m); overflow: hidden;
    position: relative; background: #e8ece9; cursor: grab; touch-action: none;
  }
  .stage.single { background: #1d2422; }
  .stage:active { cursor: grabbing; }
  img { position: absolute; inset: 3%; width: 94%; height: 94%; object-fit: contain; transform-origin: center; user-select: none; }
</style>
