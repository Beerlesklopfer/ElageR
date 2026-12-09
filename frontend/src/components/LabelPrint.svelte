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
  import { drawBox, drawContents, drawProject, maskOf, paint, dilate, thin, rotate, bitsOf, thickening, dots, mm } from '../lib/labels.js';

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
  let media = $state([]); // all media, for the names in the choice
  let chosen = $state(null); // medium picked in the dialog when several match
  let seq = 0; // answers of an earlier printer or opening are dropped
  let send = null; // the mask sent to the printer (thinned by what the server thickens)

  const title = $derived(t(`print.title_${kind}`));
  const geo = $derived(area?.area);
  const width = $derived(geo?.dots ?? 0);
  // along the tape; endless labels 13–300 mm (Brother's shortest is 12.7 mm)
  const height = $derived(geo ? (geo.length ?? dots(Math.min(300, Math.max(13, Number(lengthMm) || 0)), geo.dpi)) : 0);
  const loaded = $derived(area?.status);
  // PT tapes are narrow: the label is drawn along the tape and turned for the head
  const pt = $derived(loaded?.serie === 'PT');
  const drawW = $derived(pt ? height : width);
  const drawH = $derived(pt ? width : height);

  // fresh state each time the window opens
  $effect(() => {
    if (!open) return;
    untrack(() => {
      v = { ...defaults };
      copies = 1;
      error = null;
      check = null;
      area = null;
      chosen = null;
      init();
    });
  });

  async function init() {
    const n = ++seq;
    try {
      const [ps, ls, md] = await Promise.all([api.get('/printers'), api.get(`/labels/${owner.tabelle}/${owner.id}`).catch(() => []), api.get('/printers/media').catch(() => [])]);
      if (n !== seq) return;
      media = md;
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
    const n = ++seq;
    asking = true;
    error = null;
    check = null;
    chosen = null;
    try {
      const a = await api.get(`/printers/${printerId}/area`);
      if (n !== seq) return;
      area = a;
      if (!a.area) error = t('print.unknown_medium');
      if (label?.medium_id) {
        const c = await api.post('/printers/check', { drucker_id: printerId, tabelle: owner.tabelle, ref_id: owner.id, art: kind });
        if (n === seq) check = c;
      }
    } catch (e) { if (n === seq) { error = e.message; area = null; } }
    finally { if (n === seq) asking = false; }
  }

  // redraw whenever texts, size or outline change
  $effect(() => {
    if (!canvas || !geo || !drawW || !drawH) return;
    const r = thick;
    canvas.width = drawW;
    canvas.height = drawH;
    const ctx = canvas.getContext('2d');
    const opts = { ...v, frame: outline, outline };
    if (kind === 'inhalt') drawContents(ctx, drawW, drawH, geo.dpi, opts);
    else if (kind === 'projekt') drawProject(ctx, drawW, drawH, geo.dpi, opts);
    else drawBox(ctx, drawW, drawH, geo.dpi, opts);
    // the server thickens strokes for pale media: send them thinner by as much,
    // and preview what comes out of the printer
    const drawn = maskOf(canvas);
    send = r ? thin(drawn, r) : drawn;
    paint(canvas, r ? dilate(send, r) : drawn);
  });

  // the medium the label is printed on: the one set up for it, else the printer's own
  // if it matches what is loaded, else the only match; several matches: the user picks
  const printerMedium = $derived(printers.find((p) => p.id === printerId)?.medium_id ?? null);
  const matches = $derived(loaded?.medien ?? []);
  const ambiguous = $derived(!label?.medium_id && !matches.includes(printerMedium) && matches.length > 1);
  const mediumId = $derived(
    label?.medium_id ?? (matches.includes(printerMedium) ? printerMedium : matches.length === 1 ? matches[0] : ambiguous ? chosen : printerMedium),
  );
  const thick = $derived(thickening(media.find((m) => m.id === mediumId)));
  const mediumName = (id) => media.find((m) => m.id === id)?.bezeichnung ?? `#${id}`;

  async function print() {
    busy = true;
    error = null;
    try {
      const body = { drucker_id: printerId, copies: Math.min(50, Math.max(1, Math.round(Number(copies) || 1))), ...bitsOf(pt ? rotate(send) : send) };
      if (label?.medium_id) Object.assign(body, { tabelle: owner.tabelle, ref_id: owner.id, art: kind });
      else body.medium_id = mediumId;
      const r = await api.post('/printers/print', body);
      if (remember && mediumId) {
        await api.put(`/labels/${owner.tabelle}/${owner.id}/${kind}`, {
          medium_id: mediumId,
          umriss: outline,
          hoehe: geo.length ? null : Math.round(mm(height, geo.dpi)),
        });
      }
      toast(r.meldung);
      open = false;
    } catch (e) { error = e.message; }
    finally { busy = false; }
  }

  const sizeText = $derived(geo ? `${Math.round(mm(drawW, geo.dpi))} × ${Math.round(mm(drawH, geo.dpi))} mm` : '');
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
      {#if ambiguous}
        <label>{t('print.choose_medium')}
          <select bind:value={chosen}>
            <option value={null}>–</option>
            {#each matches as id (id)}<option value={id}>{mediumName(id)}</option>{/each}
          </select>
        </label>
      {/if}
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
        <label>{t('print.length')}<input type="number" min="13" max="300" step="1" bind:value={lengthMm} /></label>
      {/if}
      <label class="row"><input type="checkbox" bind:checked={outline} /> {kind === 'inhalt' ? t('labels.outline') : t('print.frame')}</label>
      <label>{t('print.copies')}<input type="number" min="1" max="50" bind:value={copies} /></label>
      <label class="row small"><input type="checkbox" bind:checked={remember} /> {t('print.remember')}</label>
    </div>
    <div class="preview">
      {#if geo}
        <canvas bind:this={canvas} style:width={`${Math.min(360, mm(drawW, geo.dpi) * 5)}px`} aria-label={t('print.preview')}></canvas>
        <p class="muted small">{sizeText} · {geo.dpi} dpi</p>
      {:else}
        <div class="empty muted small">{t('print.no_preview')}</div>
      {/if}
    </div>
  </div>
  {#if error}<p class="bad">{error}</p>{/if}
  {#snippet actions()}
    <button class="btn" onclick={() => (open = false)}>{t('common.cancel')}</button>
    <button class="btn primary" onclick={print} disabled={busy || !geo || !printerId || (check && !check.ok) || (ambiguous && !chosen)}>{busy ? t('print.printing') : t('print.print')}</button>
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
