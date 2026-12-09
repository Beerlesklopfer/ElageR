<!-- SPDX-FileCopyrightText: 2026 ElageR contributors -->
<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script>
  // Kinds of boxes (e.g. a WORKZONE case, an Allit drawer cabinet): their
  // compartments and the inner size of the lid. A box of a kind gets its grid
  // from it, and its contents list is printed at the real size of the lid.
  import { api } from '../lib/api.js';
  import { t } from '../lib/i18n.svelte.js';
  import { fail, toast } from '../lib/toast.svelte.js';
  import FormDialog from './FormDialog.svelte';

  let kinds = $state([]);
  let loaded = $state(false);
  let open = $state(false);
  let editId = $state(null);
  let values = $state({});
  let error = $state(null);

  async function load() {
    try { kinds = await api.get('/boxes/kinds'); } catch (e) { fail(e); } finally { loaded = true; }
  }
  load();

  const fields = $derived([
    { key: 'bezeichnung', label: t('common.name'), required: true, wide: true, max: 100 },
    { key: 'spalten', label: t('storage.drawer_cols'), type: 'int' },
    { key: 'zeilen', label: t('storage.drawer_rows'), type: 'int' },
    { key: 'deckel_breite', label: t('boxkind.lid_w'), type: 'number', hint: t('boxkind.lid_hint') },
    { key: 'deckel_hoehe', label: t('boxkind.lid_h'), type: 'number' },
    { key: 'info', label: t('common.note'), wide: true, max: 255 },
  ]);
  function add() { editId = null; values = {}; error = null; open = true; }
  function edit(k) { editId = k.id; values = { ...k }; error = null; open = true; }
  async function save(v) {
    const { kisten, ...data } = v;
    try {
      if (editId) await api.put(`/t/elager_kistenart/${editId}`, data);
      else await api.post('/t/elager_kistenart', data);
      toast(t('common.saved')); error = null; await load();
    } catch (e) { error = e.message; throw e; }
  }
  async function del() {
    if (!confirm(t('common.confirm_delete', { name: values.bezeichnung }))) return;
    try { await api.del(`/t/elager_kistenart/${editId}`); toast(t('common.deleted')); open = false; await load(); } catch (e) { error = e.message; }
  }
  const num = (x) => (x == null || x === '' ? '' : String(x).replace('.', ','));
</script>

<section class="panel">
  <header class="bar">
    <h2>{t('boxkind.title')}</h2>
    <button class="btn" onclick={add}>{t('boxkind.new')}</button>
  </header>
  <p class="muted small">{t('boxkind.intro')}</p>
  {#if kinds.length}
    <table class="data">
      <thead><tr><th>{t('common.name')}</th><th>{t('boxkind.grid')}</th><th>{t('boxkind.lid')}</th><th>{t('boxkind.boxes')}</th><th>{t('common.note')}</th></tr></thead>
      <tbody>
        {#each kinds as k (k.id)}
          <tr>
            <td><button class="link" onclick={() => edit(k)}>{k.bezeichnung}</button></td>
            <td class="mono">{k.spalten && k.zeilen ? `${k.spalten} × ${k.zeilen}` : ''}</td>
            <td class="mono">{k.deckel_breite && k.deckel_hoehe ? `${num(k.deckel_breite)} × ${num(k.deckel_hoehe)} mm` : ''}</td>
            <td>{k.kisten || ''}</td>
            <td class="small">{k.info ?? ''}</td>
          </tr>
        {/each}
      </tbody>
    </table>
  {:else if loaded}
    <p class="muted">{t('boxkind.none')}</p>
  {/if}
</section>

<FormDialog bind:open title={editId ? t('common.edit') : t('boxkind.new')} {fields} {values} onsave={save} ondelete={editId ? del : null} {error} />

<style>
  .bar { display: flex; gap: var(--s2); align-items: center; margin-bottom: var(--s2); }
  .bar h2 { margin: 0 auto 0 0; }
  .link { border: 0; background: none; padding: 0; color: var(--copper-2); cursor: pointer; font: inherit; font-weight: 700; text-align: left; }
  .link:hover { text-decoration: underline; }
</style>
