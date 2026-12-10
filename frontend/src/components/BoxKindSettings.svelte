<!-- SPDX-FileCopyrightText: 2026 ElageR contributors -->
<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script>
  // the button must name its own form, even with several instances on one page
  const uid = $props.id();
  const formId = `boxkind-form-${uid}`;
  // Box templates (table elager_kistenart, e.g. a WORKZONE case, an Allit
  // drawer cabinet): the whole compartment grid, the inner size of the lid and
  // where to get another one. A box given a template takes its grid; its
  // contents list is printed at the real size of the lid.
  import { api } from '../lib/api.js';
  import { t } from '../lib/i18n.svelte.js';
  import { fail, toast } from '../lib/toast.svelte.js';
  import { go } from '../lib/router.svelte.js';
  import { lookups, loadLookups } from '../lib/lookups.svelte.js';
  import { createAddress } from '../lib/addressDialog.svelte.js';
  import { parseLayout, layoutTexts, fitLayout } from '../lib/fachraster.js';
  import { boxFromTemplate } from '../lib/boxtemplate.svelte.js';
  import Modal from './Modal.svelte';
  import GridEditor from './GridEditor.svelte';

  let kinds = $state([]);
  let loaded = $state(false);
  let open = $state(false);
  let editId = $state(null);
  let v = $state({});
  let layout = $state(parseLayout(null));
  let error = $state(null);
  let busy = $state(false);

  async function load() {
    try { kinds = await api.get('/boxes/kinds'); } catch (e) { fail(e); } finally { loaded = true; }
  }
  load();
  if (!lookups.addresses.length) loadLookups().catch(() => {});
  const suppliers = $derived(lookups.addresses.filter((a) => a.lieferant || a.id === v.lieferant_id));

  const KEYS = ['bezeichnung', 'spalten', 'zeilen', 'deckel_breite', 'deckel_hoehe', 'lieferant_id', 'produkttyp', 'bestellnr', 'url', 'preis', 'info'];
  function add() { editId = null; v = { spalten: 4, zeilen: 3 }; layout = parseLayout(null); error = null; open = true; }
  function edit(k) {
    editId = k.id;
    v = Object.fromEntries(KEYS.map((x) => [x, k[x] ?? null]));
    // a supplier address deleted meanwhile (EleLa has no foreign keys): shown as none
    if (!k.lieferant) v.lieferant_id = null;
    layout = parseLayout(k);
    error = null; open = true;
  }
  const n = (x) => (x === '' || x === undefined || x === null ? null : Number(x));
  const data0 = () => ({ cols: n(v.spalten), rows: n(v.zeilen) });
  const gridOk = ({ cols, rows }) => cols > 0 && rows > 0 && cols <= 100 && rows <= 100;
  async function save(e) {
    e?.preventDefault();
    busy = true;
    const data = {
      bezeichnung: (v.bezeichnung ?? '').trim(),
      spalten: n(v.spalten), zeilen: n(v.zeilen),
      deckel_breite: n(v.deckel_breite), deckel_hoehe: n(v.deckel_hoehe),
      lieferant_id: n(v.lieferant_id), produkttyp: (v.produkttyp ?? '').trim() || null, bestellnr: v.bestellnr || null, url: (v.url ?? '').trim() || null, preis: n(v.preis),
      info: v.info || null,
      // what the editor shows: cut to the grid, nothing without one
      ...layoutTexts(gridOk(data0()) ? fitLayout(layout, Number(v.spalten), Number(v.zeilen)) : parseLayout(null)),
    };
    try {
      if (editId) await api.put(`/t/elager_kistenart/${editId}`, data);
      else await api.post('/t/elager_kistenart', data);
      toast(t('common.saved')); error = null; open = false; await load();
    } catch (err) { error = err.message; } finally { busy = false; }
  }
  async function del() {
    if (!confirm(t('common.confirm_delete', { name: v.bezeichnung }))) return;
    try { await api.del(`/t/elager_kistenart/${editId}`); toast(t('common.deleted')); open = false; await load(); } catch (e) { error = e.message; }
  }
  async function newSupplier() {
    const id = await createAddress({ lieferant: 1 });
    if (id !== null && id !== undefined) v.lieferant_id = id;
  }
  function newBox(k) { boxFromTemplate.id = k.id; go('storage'); }
  const num = (x) => (x == null || x === '' ? '' : String(x).replace('.', ','));
  const price = (x) => (x == null || x === '' ? '' : Number(x).toLocaleString(undefined, { style: 'currency', currency: 'EUR' }));
  const special = (k) => [k.gesperrt && t('grid.n_blocked'), k.verbunden && t('grid.n_joined'), k.geteilt && t('grid.n_split')].filter(Boolean).join(', ');
  const safeUrl = (u) => (/^https?:\/\//i.test(u ?? '') ? u : null);
</script>

<section class="panel">
  <header class="bar">
    <h2>{t('boxkind.title')}</h2>
    <button class="btn" onclick={add}>{t('boxkind.new')}</button>
  </header>
  <p class="muted small">{t('boxkind.intro')}</p>
  {#if kinds.length}
    <table class="data">
      <thead><tr><th>{t('common.name')}</th><th>{t('boxkind.grid')}</th><th>{t('boxkind.lid')}</th><th>{t('boxkind.source')}</th><th>{t('boxkind.boxes')}</th><th></th></tr></thead>
      <tbody>
        {#each kinds as k (k.id)}
          <tr>
            <td><button class="link" onclick={() => edit(k)}>{k.bezeichnung}</button>{#if k.info}<div class="small muted">{k.info}</div>{/if}</td>
            <td><span class="mono">{k.spalten && k.zeilen ? `${k.spalten} × ${k.zeilen}` : ''}</span>{#if special(k)}<div class="small muted">{special(k)}</div>{/if}</td>
            <td class="mono">{k.deckel_breite && k.deckel_hoehe ? `${num(k.deckel_breite)} × ${num(k.deckel_hoehe)} mm` : ''}</td>
            <td class="small">
              {[k.lieferant, k.produkttyp, k.bestellnr, price(k.preis)].filter(Boolean).join(' – ')}
              {#if safeUrl(k.url)} <a href={safeUrl(k.url)} target="_blank" rel="noopener noreferrer">{t('boxkind.shop')}</a>{/if}
            </td>
            <td>{k.kisten || ''}</td>
            <td><button class="btn small" onclick={() => newBox(k)}>{t('boxkind.new_box')}</button></td>
          </tr>
        {/each}
      </tbody>
    </table>
  {:else if loaded}
    <p class="muted">{t('boxkind.none')}</p>
  {/if}
</section>

<Modal bind:open title={editId ? t('boxkind.edit') : t('boxkind.new')} width={720} name="boxkind" fill>
  <form id={formId} class="form" onsubmit={save}>
    <label class="field wide">{t('common.name')}<input type="text" bind:value={v.bezeichnung} required maxlength="100" /></label>
    <fieldset class="wide">
      <legend>{t('boxkind.grid')}</legend>
      <div class="row">
        <label class="field">{t('storage.drawer_cols')}<input type="number" min="1" max="100" step="1" bind:value={v.spalten} /></label>
        <label class="field">{t('storage.drawer_rows')}<input type="number" min="1" max="100" step="1" bind:value={v.zeilen} /></label>
      </div>
      <GridEditor cols={Number(v.spalten)} rows={Number(v.zeilen)} bind:layout />
    </fieldset>
    <fieldset class="wide">
      <legend>{t('boxkind.lid')}</legend>
      <div class="row">
        <label class="field">{t('boxkind.lid_w')}<input type="number" step="any" min="0" bind:value={v.deckel_breite} /></label>
        <label class="field">{t('boxkind.lid_h')}<input type="number" step="any" min="0" bind:value={v.deckel_hoehe} /></label>
      </div>
      <small class="hint">{t('boxkind.lid_hint')}</small>
    </fieldset>
    <fieldset class="wide">
      <legend>{t('boxkind.source')}</legend>
      <div class="row">
        <label class="field">{t('supplier.supplier')}
          <span class="pick">
            <select bind:value={v.lieferant_id}>
              <option value={null}>—</option>
              {#each suppliers as a (a.id)}<option value={a.id}>{a.bezeichnung}</option>{/each}
            </select>
            <button class="btn small" type="button" title={t('addresses.new')} aria-label={t('addresses.new')} onclick={newSupplier}>+</button>
          </span>
        </label>
        <label class="field">{t('boxkind.product_type')}<input type="text" bind:value={v.produkttyp} maxlength="100" placeholder={t('boxkind.product_type_hint')} /></label>
        <label class="field">{t('supplier.order_no')}<input type="text" bind:value={v.bestellnr} maxlength="100" /></label>
        <label class="field">{t('boxkind.price')}<input type="number" step="any" min="0" bind:value={v.preis} /></label>
      </div>
      <label class="field">{t('boxkind.url')}<input type="url" bind:value={v.url} maxlength="500" placeholder="https://" /></label>
    </fieldset>
    <label class="field wide">{t('common.note')}<input type="text" bind:value={v.info} maxlength="255" /></label>
  </form>
  {#if error}<p class="error" role="alert">{error}</p>{/if}
  {#snippet actions()}
    {#if editId}<button class="btn quiet danger" type="button" style="margin-right: auto" onclick={del}>{t('common.delete')}</button>{/if}
    <button class="btn" type="button" onclick={() => (open = false)}>{t('common.cancel')}</button>
    <button class="btn primary" type="submit" form={formId} disabled={busy}>{t('common.save')}</button>
  {/snippet}
</Modal>

<style>
  .bar { display: flex; gap: var(--s2); align-items: center; margin-bottom: var(--s2); }
  .bar h2 { margin: 0 auto 0 0; }
  .link { border: 0; background: none; padding: 0; color: var(--copper-2); cursor: pointer; font: inherit; font-weight: 700; text-align: left; }
  .link:hover { text-decoration: underline; }
  .form { display: grid; gap: var(--s3); }
  fieldset { border: 1px solid var(--line); border-radius: var(--r-m); padding: var(--s2) var(--s3) var(--s3); display: grid; gap: var(--s2); margin: 0; min-width: 0; }
  legend { font-size: 0.86rem; font-weight: 700; color: var(--ink-2); padding: 0 4px; }
  .row { display: grid; grid-template-columns: repeat(auto-fit, minmax(150px, 1fr)); gap: var(--s2); }
  .pick { display: flex; gap: 4px; }
  .pick select { flex: 1; min-width: 0; }
  .hint { color: var(--ink-3); font-size: 0.8rem; }
</style>
