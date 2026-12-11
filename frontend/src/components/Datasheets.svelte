<!-- SPDX-FileCopyrightText: 2026 ElageR contributors -->
<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script>
  // Datasheets of a part and its variants (ElageR table elager_datenblatt): files stored
  // in the database or references (URL, path). EleLa's single "Handbuch" field stays apart.
  import { api, qs, datasheetUrl, fileUrl } from '../lib/api.js';
  import { t } from '../lib/i18n.svelte.js';
  import { askDelete } from '../lib/confirm.svelte.js';
  import { fail, toast } from '../lib/toast.svelte.js';
  import { app } from '../lib/app.svelte.js';
  import FormDialog from './FormDialog.svelte';

  // rows: metadata from the part detail; variants with a label function for their names
  let { partId, rows = [], variants = [], vlabel, onchange } = $props();

  const writable = $derived(!app.info?.readonly);
  // owner of a new entry: '' = the part (all variants), else a variant id
  let owner = $state('');
  $effect(() => { partId; owner = ''; });
  const ownerOpts = $derived([{ value: '', label: t('datasheets.all_variants') }, ...variants.map((v) => ({ value: String(v.id), label: vlabel(v) }))]);
  const ownerQuery = (o) => (o ? { variant_id: Number(o) } : { part_id: partId });
  const forText = (r) => {
    if (r.variante_id == null) return t('datasheets.all_variants');
    const v = variants.find((x) => x.id === r.variante_id);
    return v ? vlabel(v) : (r.variante ?? `#${r.variante_id}`);
  };
  const size = (n) => (n == null ? '' : n >= 1048576 ? `${(n / 1048576).toFixed(1)} MB` : n >= 1024 ? `${Math.round(n / 1024)} KB` : `${n} B`);
  const typeText = (r) => (r.art === 'link' ? t('datasheets.link') : (r.dateiname?.split('.').pop() ?? '').toUpperCase() || r.mime);
  const isUrl = (s) => /^https?:\/\//i.test(s ?? '');
  // where an entry opens: a stored file through ElageR, an http(s) link directly, a path
  // through the document access of the server (if set up)
  const href = (r) => (r.art === 'datei' ? datasheetUrl(r.id) : isUrl(r.url) ? r.url : app.info?.files_enabled ? fileUrl(r.url) : null);

  let uploading = $state(false);
  async function upload(e) {
    const f = e.currentTarget.files?.[0];
    e.currentTarget.value = '';
    if (!f || uploading) return;
    uploading = true;
    try {
      await api.upload(`/datasheets/file${qs({ ...ownerQuery(owner), name: f.name })}`, f);
      toast(t('datasheets.stored', { name: f.name }));
      onchange?.();
    } catch (err) { fail(err); } finally { uploading = false; }
  }

  let linkOpen = $state(false);
  let linkValues = $state({});
  let linkError = $state(null);
  const linkFields = $derived([
    { key: 'owner', label: t('datasheets.for'), type: 'select', options: ownerOpts, always: true },
    { key: 'url', label: t('datasheets.url'), wide: true, required: true, hint: t('datasheets.url_hint'), max: 1000 },
    { key: 'bezeichnung', label: t('common.name'), wide: true, max: 255 },
    { key: 'info', label: t('common.info'), wide: true, max: 255 },
  ]);
  function newLink() { linkError = null; linkValues = { owner }; linkOpen = true; }
  async function saveLink(v) {
    linkError = null;
    try {
      await api.post('/datasheets/link', { ...ownerQuery(v.owner ?? ''), url: v.url ?? '', bezeichnung: v.bezeichnung ?? null, info: v.info ?? null });
      toast(t('common.saved'));
      onchange?.();
    } catch (e) { linkError = e.message; throw e; }
  }

  let editOpen = $state(false);
  let editValues = $state({});
  let editError = $state(null);
  const editFields = $derived([
    { key: 'bezeichnung', label: t('common.name'), wide: true, max: 255 },
    { key: 'info', label: t('common.info'), wide: true, max: 255 },
  ]);
  function edit(r) { editError = null; editValues = { id: r.id, bezeichnung: r.bezeichnung ?? '', info: r.info ?? '' }; editOpen = true; }
  async function saveEdit(v) {
    editError = null;
    try { await api.put(`/datasheets/${editValues.id}`, v); toast(t('common.saved')); onchange?.(); } catch (e) { editError = e.message; throw e; }
  }
  async function remove(r) {
    if (!(await askDelete(r.bezeichnung || r.dateiname || r.url))) return;
    try { await api.del(`/datasheets/${r.id}`); toast(t('common.deleted')); onchange?.(); } catch (e) { fail(e); }
  }
</script>

{#if rows.length}
  <table class="data">
    <thead><tr><th>{t('common.name')}</th><th>{t('datasheets.for')}</th><th>{t('datasheets.type')}</th><th class="num">{t('datasheets.size')}</th><th></th></tr></thead>
    <tbody>
      {#each rows as r (r.id)}
        <tr>
          <td>
            {#if href(r)}<a href={href(r)} target="_blank" rel="noopener noreferrer"><strong>{r.bezeichnung || r.dateiname || r.url}</strong></a>
            {:else}<strong>{r.bezeichnung || r.url}</strong>{/if}
            {#if r.art === 'datei' && r.dateiname && r.dateiname !== r.bezeichnung}<div class="mono muted small">{r.dateiname}</div>{/if}
            {#if r.art === 'link'}<div class="mono muted small url" title={r.url}>{r.url}</div>{/if}
            {#if r.info}<div class="muted small">{r.info}</div>{/if}
          </td>
          <td class:muted={r.variante_id == null}>{forText(r)}</td>
          <td><span class="chip">{typeText(r)}</span></td>
          <td class="num mono">{size(r.groesse)}</td>
          <td class="num rowbtns">
            {#if r.art === 'datei'}<a class="btn small quiet" href={datasheetUrl(r.id)} download={r.dateiname}>{t('datasheets.download')}</a>{/if}
            {#if writable}
              <button class="btn small quiet" onclick={() => edit(r)}>{t('common.edit')}</button>
              <button class="btn small quiet danger" onclick={() => remove(r)} aria-label={t('common.delete')}>✕</button>
            {/if}
          </td>
        </tr>
      {/each}
    </tbody>
  </table>
{:else}
  <p class="empty">{t('datasheets.none')}</p>
{/if}

{#if writable}
  <div class="row add">
    <label class="muted small" for="ds-owner">{t('datasheets.for')}</label>
    <select id="ds-owner" bind:value={owner}>
      {#each ownerOpts as o}<option value={o.value}>{o.label}</option>{/each}
    </select>
    <label class="btn upload" class:busy={uploading} title={t('datasheets.upload_hint')}>
      <span aria-live="polite">{uploading ? t('upload.busy') : t('datasheets.upload')}</span>
      <input type="file" disabled={uploading} onchange={upload} />
    </label>
    <button class="btn" onclick={newLink}>{t('datasheets.add_link')}</button>
  </div>
{/if}

<FormDialog bind:open={linkOpen} title={t('datasheets.add_link')} fields={linkFields} values={linkValues} onsave={saveLink} error={linkError} />
<FormDialog bind:open={editOpen} title={t('common.edit')} fields={editFields} values={editValues} onsave={saveEdit} error={editError} />

<style>
  .add { gap: var(--s2); flex-wrap: wrap; align-items: center; }
  .rowbtns { white-space: nowrap; }
  .url { max-width: 36rem; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .upload { position: relative; }
  .upload input { position: absolute; width: 1px; height: 1px; opacity: 0; overflow: hidden; }
  .upload:focus-within { outline: 2px solid var(--focus, currentColor); outline-offset: 2px; }
  .upload.busy { opacity: .6; }
</style>
