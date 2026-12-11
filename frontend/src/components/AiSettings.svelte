<!-- SPDX-FileCopyrightText: 2026 ElageR contributors -->
<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script>
  // AI servers of the chat in the camera window: sections [KI <name>] of the ElageR.ini
  // (Url, Modell, ApiKey, CA), the default server ([KI] Standard) and the SearXNG
  // address ([KI] Suche). Written through the settings writer (PUT /settings/elager):
  // only changed keys are sent, other keys and comments of a section stay.
  // The API key is write-only: the server only says whether one is set; an empty
  // field keeps it, "remove key" deletes it.
  import { api } from '../lib/api.js';
  import { t } from '../lib/i18n.svelte.js';
  import { toast, fail } from '../lib/toast.svelte.js';
  import PathField from './PathField.svelte';
  import Modal from './Modal.svelte';

  let { file, onsaved, dirty = $bindable(0) } = $props();
  // unique per instance: ids and the radio group must not clash with another copy
  const uid = $props.id();

  const lc = (s) => String(s ?? '').trim().toLowerCase();
  const endpointName = (sec) => { const m = /^ki (.+)$/i.exec(sec.trim()); return m ? m[1].trim() : null; };
  const FIELDS = [['url', 'Url'], ['model', 'Modell'], ['ca', 'CA']];
  // the local AI (LM Studio style) listens on port 1234 under /v1: a bare host
  // ("eliezer", "http://eliezer") becomes http://eliezer:1234/v1, a host with
  // port but without path gets /v1; an address with a path stays as it is
  function completeUrl(v) {
    let u = String(v ?? '').trim();
    if (!u) return u;
    if (!/^[a-z][a-z0-9+.-]*:\/\//i.test(u)) u = `http://${u}`;
    const m = /^([a-z][a-z0-9+.-]*:\/\/)([^/?#]+)(\/?)$/i.exec(u);
    if (!m) return u;
    const host = m[2];
    const hasPort = /^\[[^\]]*\]:\d+$/.test(host) || (!host.startsWith('[') && /:\d+$/.test(host));
    return `${m[1]}${host}${hasPort ? '' : ':1234'}/v1`;
  }

  let servers = $state([]);
  let defaultId = $state(null);
  let defaultTouched = $state(false);
  let search = $state('');
  let origSearch = '';
  let origDefault = '';
  let nextId = 0;
  let saving = $state(false);
  let tests = $state({}); // id → {busy} | {ok, message, models}

  function first(sec, key) {
    return file.entries.find((e) => lc(e.section) === lc(sec) && lc(e.key) === lc(key));
  }

  function load() {
    const list = [];
    const seen = new Set();
    for (const e of file.entries) {
      const name = endpointName(e.section);
      if (!name || seen.has(lc(e.section))) continue;
      seen.add(lc(e.section));
      const val = (k) => (first(e.section, k)?.value ?? '').trim();
      const orig = { url: val('Url'), model: val('Modell'), ca: val('CA') };
      list.push({
        id: nextId++, section: e.section, saved: true, name, ...orig, orig,
        keySet: !!first(e.section, 'ApiKey')?.set, key: '', removeKey: false, deleted: false,
        // every key of the section as written: deleting the server removes them all
        keys: [...new Set(file.entries.filter((x) => lc(x.section) === lc(e.section)).map((x) => x.key))],
      });
    }
    servers = list;
    origDefault = (first('KI', 'Standard')?.value ?? '').trim();
    defaultId = list.find((s) => lc(s.name) === lc(origDefault))?.id ?? null;
    defaultTouched = false;
    origSearch = (first('KI', 'Suche')?.value ?? '').trim();
    search = origSearch;
    tests = {};
    models = {};
  }
  $effect(() => { file.fingerprint; load(); });

  const ro = $derived(!file.writable);
  const visible = $derived(servers.filter((s) => !s.deleted));
  // like the server: without a valid setting the first server is the default
  const effectiveDefault = $derived(visible.find((s) => s.id === defaultId)?.id ?? visible[0]?.id ?? null);

  function serverChanges(s) {
    const sec = s.saved ? s.section : `KI ${s.name.trim()}`;
    const out = [];
    if (s.deleted) {
      if (s.saved) for (const k of s.keys) out.push({ section: sec, key: k, value: null });
      return out;
    }
    for (const [f, k] of FIELDS) {
      const v = f === 'url' ? completeUrl(s[f]) : s[f].trim();
      if (!s.saved ? v : v !== s.orig[f]) out.push({ section: sec, key: k, value: v || null });
    }
    if (s.key.trim()) out.push({ section: sec, key: 'ApiKey', value: s.key.trim() });
    else if (s.removeKey && s.keySet) out.push({ section: sec, key: 'ApiKey', value: null });
    return out;
  }

  const changes = $derived.by(() => {
    const out = servers.flatMap(serverChanges);
    const d = visible.find((s) => s.id === defaultId);
    const name = d ? d.name.trim() : '';
    // the stored default goes when its server is deleted or another is chosen
    const lost = origDefault && !visible.some((s) => lc(s.name) === lc(origDefault)) && servers.some((s) => s.deleted && lc(s.name) === lc(origDefault));
    if ((defaultTouched || lost) && name !== origDefault) out.push({ section: 'KI', key: 'Standard', value: name || null });
    if (search.trim() !== origSearch) out.push({ section: 'KI', key: 'Suche', value: search.trim() || null });
    return out;
  });
  $effect(() => { dirty = changes.length; });

  function error(s) {
    const n = s.name.trim();
    if (!n || /[[\]=;#\r\n]/.test(n)) return t('aiset.err_name');
    if (visible.some((x) => x !== s && lc(x.name) === lc(n))) return t('aiset.err_dup', { name: n });
    if (!/^https?:\/\/\S+$/i.test(completeUrl(s.url))) return t('aiset.err_url');
    if (!s.model.trim()) return t('aiset.err_model');
    return '';
  }
  const searchError = $derived(search.trim() && !/^https?:\/\/\S+$/i.test(search.trim()) ? t('aiset.err_url') : '');
  const invalid = $derived(visible.some((s) => error(s)) || !!searchError);

  function add() {
    const s = { id: nextId++, section: '', saved: false, name: '', url: '', model: '', ca: '', orig: { url: '', model: '', ca: '' }, keySet: false, key: '', removeKey: false, deleted: false, keys: [] };
    servers.push(s);
  }
  function makeDefault(s) { defaultId = s.id; defaultTouched = true; }

  let delOpen = $state(false);
  let delTarget = $state(null);
  function askDelete(s) { delTarget = s; delOpen = true; }
  function doDelete() {
    const s = servers.find((x) => x.id === delTarget?.id);
    if (s) {
      if (s.saved) s.deleted = true;
      else servers = servers.filter((x) => x !== s);
      if (defaultId === s.id) { defaultId = null; defaultTouched = true; }
    }
    delOpen = false;
  }

  async function save() {
    saving = true;
    try {
      await api.put('/settings/elager', { fingerprint: file.fingerprint, changes });
      toast(t('common.saved'));
      onsaved?.();
    } catch (e) {
      fail(e);
    } finally {
      saving = false;
    }
  }

  // model list per server: from GET <Url>/models through the server
  let models = $state({}); // id → {busy, list, error, tried}
  async function queryModels(s) {
    const prev = models[s.id]?.list ?? [];
    models[s.id] = { busy: true, list: prev, error: '', tried: true };
    const url = completeUrl(s.url);
    // a saved, unchanged address is asked by name (with the stored key); otherwise
    // the form's address, the typed key only in the request body
    const body = s.saved && url === s.orig.url && !s.key.trim() && s.ca.trim() === s.orig.ca
      ? { name: s.name }
      : { name: s.saved ? s.name : null, url, key: s.key.trim() || null, ca: s.ca.trim() || null };
    try {
      const r = await api.post('/ai/models', body);
      models[s.id] = { busy: false, list: r.ok ? r.models : prev, error: r.ok ? (r.models.length ? '' : t('aiset.models_none')) : r.message, tried: true };
    } catch (e) {
      models[s.id] = { busy: false, list: prev, error: e.message, tried: true };
    }
  }
  // opening the list loads it once, if it is still empty and an address is there
  function autoModels(s) {
    const m = models[s.id];
    if (!m?.tried && !m?.list?.length && /^https?:\/\/\S+$/i.test(completeUrl(s.url))) queryModels(s);
  }

  async function test(s) {
    tests[s.id] = { busy: true };
    try {
      tests[s.id] = await api.post('/ai/test', { name: s.name });
      if (tests[s.id].models?.length) models[s.id] = { busy: false, list: tests[s.id].models, error: '', tried: true };
    } catch (e) {
      tests[s.id] = { ok: false, message: e.message };
    }
  }
  const fid = (s, f) => `${uid}-${s.id}-${f}`;
  // the server refuses to send the stored key to a changed address
  const keyStale = (s) => s.saved && s.keySet && !s.key.trim() && !s.removeKey && completeUrl(s.url) !== s.orig.url;
</script>

<div class="aiset">
  <p class="note">{t('aiset.intro')}</p>
  {#if file.locked}<p class="note warn">{file.locked}</p>{/if}

  {#if !visible.length}<p class="empty">{t('aiset.none')}</p>{/if}

  {#each visible as s (s.id)}
    {@const err = error(s)}
    {@const res = tests[s.id]}
    {@const changed = serverChanges(s).length > 0}
    {@const ml = models[s.id]}
    <section class="panel server" class:changed>
      <div class="row head">
        <h3>{s.name.trim() || t('aiset.new')}</h3>
        <label class="check small"><input type="radio" name={`${uid}-default`} checked={effectiveDefault === s.id} disabled={ro} onchange={() => makeDefault(s)} /> {t('aiset.default')}</label>
        <span class="grow"></span>
        <button type="button" class="btn small" disabled={!s.saved || changed || res?.busy} title={!s.saved || changed ? t('aiset.test_save_first') : ''} onclick={() => test(s)}>{res?.busy ? t('common.loading') : t('aiset.test')}</button>
        <button type="button" class="btn small quiet danger" disabled={ro} onclick={() => askDelete(s)}>{t('common.delete')}</button>
      </div>
      <div class="grid">
        <div class="f">
          <label for={fid(s, 'name')}>{t('aiset.name')}</label>
          <input id={fid(s, 'name')} type="text" bind:value={s.name} disabled={ro || s.saved} spellcheck="false" />
          {#if s.saved}<span class="hint">{t('aiset.name_fixed')}</span>{/if}
        </div>
        <div class="f">
          <label for={fid(s, 'url')}>{t('aiset.url')}</label>
          <input id={fid(s, 'url')} type="text" class="mono" bind:value={s.url} disabled={ro} placeholder="http://<host>:1234/v1" spellcheck="false"
            onchange={() => { s.url = completeUrl(s.url); }} />
          <span class="hint">{t('aiset.url_hint')}</span>
        </div>
        <div class="f">
          <label for={fid(s, 'model')}>{t('aiset.model')}</label>
          <div class="row">
            <input id={fid(s, 'model')} type="text" class="mono grow" bind:value={s.model} disabled={ro} spellcheck="false" autocomplete="off"
              list={fid(s, 'models')} placeholder={t('aiset.model_ph')} onfocus={() => autoModels(s)} onclick={() => autoModels(s)} />
            <button type="button" class="btn small" disabled={ro || ml?.busy || !/^https?:\/\/\S+$/i.test(completeUrl(s.url))} title={t('aiset.models_query')} aria-label={t('aiset.models_query')} onclick={() => queryModels(s)}>{ml?.busy ? '…' : '↻'}</button>
          </div>
          <datalist id={fid(s, 'models')}>{#each ml?.list ?? [] as m}<option value={m}></option>{/each}</datalist>
          {#if ml?.error}<span class="bad small" role="alert">{ml.error}</span>
          {:else if ml?.list?.length}<span class="hint">{t('aiset.models_count', { n: ml.list.length })}</span>{/if}
        </div>
        <div class="f">
          <label for={fid(s, 'key')}>{t('aiset.key')}</label>
          <div class="row">
            <input id={fid(s, 'key')} type="password" class="grow" autocomplete="new-password" disabled={ro || s.removeKey} bind:value={s.key}
              placeholder={s.removeKey ? t('aiset.key_removing') : s.keySet ? t('aiset.key_set') : t('aiset.key_unset')} />
            {#if s.removeKey}
              <button type="button" class="btn small quiet" onclick={() => (s.removeKey = false)}>{t('ini.undo')}</button>
            {:else if s.keySet}
              <button type="button" class="btn small quiet danger" disabled={ro} onclick={() => { s.removeKey = true; s.key = ''; }}>{t('aiset.key_remove')}</button>
            {/if}
          </div>
          <span class="hint">{s.keySet ? t('aiset.key_is_set') : t('aiset.key_not_set')}</span>
          {#if keyStale(s)}<span class="bad small" role="alert">{t('aiset.key_stale')}</span>{/if}
        </div>
        <div class="f">
          <label for={fid(s, 'ca')}>{t('aiset.ca')}</label>
          <PathField id={fid(s, 'ca')} mode="file" ext="pem,crt,cer" disabled={ro} bind:value={s.ca} />
          <span class="hint">{t('aiset.ca_hint')}</span>
        </div>
      </div>
      {#if err}<p class="bad small" role="alert">{err}</p>{/if}
      {#if res && !res.busy}
        <p class="small" class:ok={res.ok} class:bad={!res.ok} role="status">{res.message}</p>
      {/if}
    </section>
  {/each}

  {#if !ro}<div><button type="button" class="btn" onclick={add}>{t('aiset.add')}</button></div>{/if}

  <section class="panel">
    <div class="f">
      <label for={`${uid}-search`}>{t('aiset.search')} <span class="mono key">[KI] Suche</span></label>
      <input id={`${uid}-search`} type="text" class="mono" bind:value={search} disabled={ro} placeholder="http://searx:8080" spellcheck="false" />
      <span class="hint">{t('aiset.search_hint')}</span>
      {#if searchError}<span class="bad small">{searchError}</span>{/if}
    </div>
  </section>

  {#if changes.length}
    <div class="savebar panel" role="region" aria-label={t('ini.unsaved', { n: changes.length })}>
      <span class="grow">{t('ini.unsaved', { n: changes.length })}</span>
      <button class="btn" onclick={load} disabled={saving}>{t('ini.discard')}</button>
      <button class="btn primary" onclick={save} disabled={saving || ro || invalid}>{t('common.save')}</button>
    </div>
  {/if}
</div>

<Modal bind:open={delOpen} title={t('aiset.delete_title')} width={440} name="aiset-delete">
  {#if delTarget}<p>{t('aiset.delete_q', { name: delTarget.name.trim() || t('aiset.new') })}</p>{/if}
  {#snippet actions()}
    <button class="btn" type="button" onclick={() => (delOpen = false)}>{t('common.cancel')}</button>
    <button class="btn danger" type="button" onclick={doDelete}>{t('common.delete')}</button>
  {/snippet}
</Modal>

<style>
  .aiset { display: grid; gap: var(--s4); }
  section { padding: var(--s4); display: grid; gap: var(--s3); }
  .server { border-left: 3px solid transparent; }
  .server.changed { border-left-color: var(--copper); }
  .head { align-items: center; gap: var(--s3); flex-wrap: wrap; }
  h3 { margin: 0; font-size: 1rem; }
  .note { margin: 0; color: var(--ink-2); font-size: 0.88rem; max-width: 75ch; }
  .note.warn { color: #6d4c06; }
  .grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(min(100%, 22rem), 1fr)); gap: var(--s3) var(--s4); }
  .f { display: grid; gap: 2px; align-content: start; font-size: 0.86rem; color: var(--ink-2); }
  .f input { font-size: 0.95rem; color: var(--ink); width: 100%; }
  .f .row input { width: auto; }
  .key { color: var(--ink-3); font-size: 0.78rem; }
  .check { display: flex; gap: var(--s1); align-items: center; }
  .check input { width: auto; }
  .hint { color: var(--ink-3); font-size: 0.8rem; }
  .ok { color: var(--green); margin: 0; }
  .bad { color: var(--red); margin: 0; }
  .muted { margin: 0; }
  .savebar { position: sticky; bottom: var(--s3); display: flex; gap: var(--s2); align-items: center; padding: var(--s3) var(--s4); border-color: var(--copper); box-shadow: 0 2px 10px rgba(11, 61, 54, 0.15); }
</style>
