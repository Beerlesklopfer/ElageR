<!-- SPDX-FileCopyrightText: 2026 ElageR contributors -->
<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script>
  // Print a label of a box (front label, contents list for the lid) or a project.
  // The label is drawn at the printer's resolution for the medium it reports; before
  // printing the server checks that the medium set up for this label is loaded.
  import { untrack } from 'svelte';
  import Modal from './Modal.svelte';
  import { api } from '../lib/api.js';
  import { t } from '../lib/i18n.svelte.js';
  import { fail, toast } from '../lib/toast.svelte.js';
  import { drawBox, drawContents, drawProject, toBits, threshold, dots, mm } from '../lib/labels.js';

  /** kind: 'kiste' | 'inhalt' | 'projekt'; owner: { tabelle, id }; defaults: the texts (and for 'inhalt' cols, rows, cells) */
  let { open = $bindable(false), kind = 'kiste', owner, defaults = {} } = $props();

  let printers = $state([]);
  let printerId = $state(null);
  let area = $state(null); // { status, area } of the chosen printer
  let label = $state(null); // the saved label of this owner and kind, if any
  let check = $state(null); // { ok, meldung } for the saved label's medium
  let v = $state({});
  let lengthMm = $state(25);
  let outline = $state(true);
  let copies = $state(1);
  let remember = $state(true);
  let busy = $state(false);
  let asking = $state(false);
  let error = $state(null);
  let canvas = $state();

  const title = $derived(t(`print.title_${kind}`));
  const geo = $derived(area?.area);
  const width = $derived(geo?.dots ?? 0);
  const height = $derived(geo ? (geo.length ?? Math.max(dots(12, geo.dpi), dots(lengthMm || 0, geo.dpi))) : 0);
  const loaded = $derived(area?.status);

  // fresh state each time the window opens
  $effect(() => {
    if (!open) return;
    untrack(() => {
      v = { ...defaults };
      copies = 1;
      error = null;
      check = null;
      area = null;
      init();
    });
  });

  async function init() {
    try {
      const [ps, ls] = await Promise.all([api.get('/printers'), api.get(`/labels/${owner.tabelle}/${owner.id}`).catch(() => [])]);
      printers = ps.filter((p) => p.aktiv !== 0);
      label = ls.find((l) => l.art === kind) ?? null;
      lengthMm = label?.hoehe ?? (kind === 'inhalt' ? 12 * (defaults.rows ?? 4) + (defaults.title ? 6 : 0) : kind === 'projekt' ? 30 : 25);
      outline = label?.umriss != null ? !!label.umriss : kind !== 'projekt';
      const pref = printers.find((p) => p.verwendung === kind) ?? printers.find((p) => label?.medium_id && p.medium_id === label.medium_id) ?? printers[0];
      printerId = pref?.id ?? null;
      if (printerId) await ask();
    } catch (e) { error = e.message; }
  }

  async function ask() {
    if (!printerId) return;
    asking = true;
    error = null;
    check = null;
    try {
      area = await api.get(`/printers/${printerId}/area`);
      if (!area.area) error = t('print.unknown_medium');
      if (label?.medium_id) check = await api.post('/printers/check', { drucker_id: printerId, tabelle: owner.tabelle, ref_id: owner.id, art: kind });
    } catch (e) { error = e.message; area = null; }
    finally { asking = false; }
  }

  // redraw whenever texts, size or outline change
  $effect(() => {
    if (!canvas || !geo || !width || !height) return;
    canvas.width = width;
    canvas.height = height;
    const ctx = canvas.getContext('2d');
    const opts = { ...v, frame: outline, outline };
    if (kind === 'inhalt') drawContents(ctx, width, height, geo.dpi, opts);
    else if (kind === 'projekt') drawProject(ctx, width, height, geo.dpi, opts);
    else drawBox(ctx, width, height, geo.dpi, opts);
    threshold(canvas);
  });

  // the medium the label is printed on: the one set up for it, else the matching one loaded
  const mediumId = $derived(label?.medium_id ?? loaded?.medien?.[0] ?? printers.find((p) => p.id === printerId)?.medium_id ?? null);

  async function print() {
    busy = true;
    error = null;
    try {
      const body = { drucker_id: printerId, copies, ...toBits(canvas) };
      if (label?.medium_id) Object.assign(body, { tabelle: owner.tabelle, ref_id: owner.id, art: kind });
      else body.medium_id = mediumId;
      const r = await api.post('/printers/print', body);
      if (remember && mediumId) {
        await api.put(`/labels/${owner.tabelle}/${owner.id}/${kind}`, {
          medium_id: mediumId,
          umriss: outline,
          hoehe: geo.length ? null : Number(lengthMm) || null,
        });
      }
      toast(r.meldung);
      open = false;
    } catch (e) { error = e.message; }
    finally { busy = false; }
  }

  const sizeText = $derived(geo ? `${Math.round(mm(width, geo.dpi))} × ${Math.round(mm(height, geo.dpi))} mm` : '');
  const fields = $derived(
    kind === 'projekt'
      ? [['name', t('print.name')], ['subtitle', t('print.subtitle')], ['version', t('print.version')]]
      : [['title', t('print.text')], ...(kind === 'kiste' ? [['subtitle', t('print.subtitle')]] : [])],
  );
</script>

<Modal bind:open {title} width={760}>
  <div class="cols">
    <div class="side">
      <label>{t('print.printer')}
        <select bind:value={printerId} onchange={ask}>
          {#each printers as p (p.id)}<option value={p.id}>{p.bezeichnung}{p.medium ? ` · ${p.medium}` : ''}</option>{/each}
        </select>
      </label>
      {#if !printers.length}<p class="bad small">{t('print.no_printer')}</p>{/if}
      {#if loaded}
        <p class="small">{t('print.loaded')}: <strong>{loaded.serie} {loaded.medium.breite} mm{loaded.medium.laenge ? ` × ${loaded.medium.laenge} mm` : ''} {loaded.medium.art}</strong>
          {#if loaded.fehler.length}<span class="bad"> · {loaded.fehler.join(', ')}</span>{/if}
          <button class="btn small quiet" onclick={ask} disabled={asking}>{t('labels.ask')}</button></p>
      {:else if asking}<p class="muted small">{t('labels.asking')}</p>{/if}
      {#if label?.medium}
        <p class="small">{t('print.needed')}: <strong>{label.medium}</strong></p>
        {#if check}<p class="small" class:good={check.ok} class:bad={!check.ok}>{check.meldung}</p>{/if}
      {/if}

      {#each fields as [k, l] (k)}
        <label>{l}<input type="text" bind:value={v[k]} /></label>
      {/each}
      {#if kind === 'inhalt'}
        <p class="muted small">{t('print.cells', { n: (v.cols ?? 0) * (v.rows ?? 0) })}</p>
      {/if}
      {#if geo && !geo.length}
        <label>{t('print.length')}<input type="number" min="12" max="300" step="1" bind:value={lengthMm} /></label>
      {/if}
      <label class="row"><input type="checkbox" bind:checked={outline} /> {kind === 'inhalt' ? t('labels.outline') : t('print.frame')}</label>
      <label>{t('print.copies')}<input type="number" min="1" max="50" bind:value={copies} /></label>
      <label class="row small"><input type="checkbox" bind:checked={remember} /> {t('print.remember')}</label>
    </div>
    <div class="preview">
      {#if geo}
        <canvas bind:this={canvas} style:width={`${Math.min(360, mm(width, geo.dpi) * 5)}px`} aria-label={t('print.preview')}></canvas>
        <p class="muted small">{sizeText} · {geo.dpi} dpi</p>
      {:else}
        <div class="empty muted small">{t('print.no_preview')}</div>
      {/if}
    </div>
  </div>
  {#if error}<p class="bad">{error}</p>{/if}
  {#snippet actions()}
    <button class="btn" onclick={() => (open = false)}>{t('common.cancel')}</button>
    <button class="btn primary" onclick={print} disabled={busy || !geo || !printerId || (check && !check.ok)}>{busy ? t('print.printing') : t('print.print')}</button>
  {/snippet}
</Modal>

<style>
  .cols { display: grid; grid-template-columns: minmax(0, 1fr) minmax(0, 1fr); gap: var(--s4); align-items: start; }
  .side { display: grid; gap: var(--s2); }
  .side label { display: grid; gap: 2px; }
  .side label.row { display: flex; gap: var(--s2); align-items: center; }
  .preview { display: grid; justify-items: center; gap: var(--s2); }
  canvas { background: #fff; border: 1px solid var(--line, #ccc); box-shadow: 0 1px 4px rgb(0 0 0 / 0.15); image-rendering: auto; max-width: 100%; height: auto; }
  .empty { padding: var(--s5) var(--s3); border: 1px dashed var(--line, #ccc); border-radius: 6px; text-align: center; }
  .good { color: var(--green, #2e7d32); }
  .bad { color: var(--red); }
  @media (max-width: 640px) { .cols { grid-template-columns: 1fr; } }
</style>
