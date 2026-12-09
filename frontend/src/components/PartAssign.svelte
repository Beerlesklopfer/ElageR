<!-- SPDX-FileCopyrightText: 2026 ElageR contributors -->
<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script>
  // Links BOM positions to a part variant: search a part, pick one of its
  // variants (those matching the position's footprint first), or remove the link.
  import Modal from './Modal.svelte';
  import { api, qs } from '../lib/api.js';
  import { t } from '../lib/i18n.svelte.js';
  import { qty } from '../lib/format.js';
  import { toast } from '../lib/toast.svelte.js';

  // `target`: { positions: [ids], label, query, gehause, variantId } or null
  let { open = $bindable(false), projectId, target = null, onassigned } = $props();

  let q = $state('');
  let parts = $state([]);
  let part = $state(null);
  let busy = $state(false);
  let error = $state(null);
  let req = 0;
  let timer;

  $effect(() => {
    if (open && target) {
      q = target.query ?? '';
      part = null;
      error = null;
    }
  });

  $effect(() => {
    const term = q.trim();
    if (!open) return;
    clearTimeout(timer);
    if (!term) { parts = []; return; }
    timer = setTimeout(() => {
      const k = ++req;
      api.get(`/parts${qs({ q: term, limit: 25 })}`)
        .then((r) => { if (k === req) parts = r.rows; })
        .catch((e) => { if (k === req) error = e.message; });
    }, 250);
    return () => clearTimeout(timer);
  });

  async function pick(p) {
    error = null;
    try { part = await api.get(`/parts/${p.id}`); } catch (e) { error = e.message; }
  }

  // KiCad footprints ("SOT-23", "R_0805_2012Metric") against package names ("SOT 23", "0805")
  const norm = (s) => String(s ?? '').toLowerCase().replace(/[^a-z0-9]/g, '');
  function fits(v) {
    const a = norm(v.gehause), b = norm(target?.gehause);
    return !!a && !!b && (a === b || b.includes(a) || a.includes(b));
  }
  const variants = $derived(part ? [...part.varianten].sort((x, y) => Number(fits(y)) - Number(fits(x))) : []);

  async function assign(variantId) {
    busy = true;
    error = null;
    try {
      const r = await api.post(`/projects/${projectId}/assign`, { positions: target.positions, variante_id: variantId });
      toast(variantId ? t('assign.done', { n: r.changed }) : t('assign.removed', { n: r.changed }));
      open = false;
      onassigned?.();
    } catch (e) {
      error = e.message;
    } finally { busy = false; }
  }
</script>

<Modal bind:open title={t('assign.title')} width={620}>
  {#if target}
    <p class="muted small">{t('assign.for', { refs: target.label })}{#if target.gehause} · {target.gehause}{/if}</p>
    {#if error}<p class="err">{error}</p>{/if}
    {#if !part}
      <!-- svelte-ignore a11y_autofocus -->
      <input class="search" type="search" bind:value={q} placeholder={t('assign.search')} autofocus />
      {#if parts.length}
        <ul class="list">
          {#each parts as p (p.id)}
            <li><button type="button" onclick={() => pick(p)}>
              <strong>{p.bezeichnung}</strong> <span class="muted small">{p.typ ?? ''}</span>
              <span class="right muted small">{t('assign.variants', { n: p.varianten })} · {qty(p.menge)} {t('assign.pcs')}</span>
            </button></li>
          {/each}
        </ul>
      {:else if q.trim()}
        <p class="empty">{t('assign.no_parts')}</p>
      {/if}
    {:else}
      <div class="row">
        <button type="button" class="btn small quiet" onclick={() => (part = null)}>← {t('assign.back')}</button>
        <strong class="grow">{part.bauteil.bezeichnung}</strong>
      </div>
      {#if variants.length}
        <ul class="list">
          {#each variants as v (v.id)}
            <li><button type="button" disabled={busy} class:fit={fits(v)} class:cur={v.id === target.variantId} onclick={() => assign(v.id)}>
              <strong>{v.bezeichnung ?? `#${v.id}`}</strong> <span class="muted small">{v.gehause ?? ''} {v.hersteller ?? ''}</span>
              {#if fits(v)}<span class="tag">{t('assign.fits')}</span>{/if}
              <span class="right muted small">{qty(v.menge)} {t('assign.pcs')}</span>
            </button></li>
          {/each}
        </ul>
      {:else}
        <p class="empty">{t('assign.no_variants')}</p>
      {/if}
    {/if}
  {/if}
  {#snippet actions()}
    {#if target?.variantId}
      <button class="btn danger quiet" disabled={busy} onclick={() => assign(null)}>{t('assign.remove')}</button>
    {/if}
    <button class="btn" onclick={() => (open = false)}>{t('common.cancel')}</button>
  {/snippet}
</Modal>

<style>
  .search { width: 100%; margin-bottom: var(--s3); }
  .list { list-style: none; margin: 0; padding: 0; max-height: 50vh; overflow: auto; border: 1px solid var(--line); border-radius: var(--r-m); }
  .list li + li { border-top: 1px solid var(--line); }
  .list button { display: flex; gap: var(--s2); align-items: baseline; width: 100%; text-align: left; padding: var(--s2) var(--s3); background: none; border: 0; cursor: pointer; font: inherit; color: inherit; }
  .list button:hover:not(:disabled), .list button:focus-visible { background: var(--copper-tint); }
  .list button.cur { font-weight: 600; }
  .right { margin-left: auto; white-space: nowrap; }
  .tag { font-size: .8em; padding: 0 .4em; border-radius: var(--r-s); background: var(--green-tint); color: var(--green); }
  .row { display: flex; gap: var(--s2); align-items: center; margin-bottom: var(--s3); }
  .grow { flex: 1; }
  .err { color: var(--red); }
</style>
