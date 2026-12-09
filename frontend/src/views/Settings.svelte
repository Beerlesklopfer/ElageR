<!-- SPDX-FileCopyrightText: 2026 ElageR contributors -->
<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script>
  import { t, languages } from '../lib/i18n.svelte.js';
  import { session, saveSession } from '../lib/session.svelte.js';
  import { app } from '../lib/app.svelte.js';
  import { remote } from '../lib/remote.svelte.js';
  import { camera, askPermission, refreshDevices, toggleCamera, cameraStream } from '../lib/camera.svelte.js';
  import AuditTable from '../components/AuditTable.svelte';
  import IniEditor from '../components/IniEditor.svelte';
  import LabelSettings from '../components/LabelSettings.svelte';
  import BoxKindSettings from '../components/BoxKindSettings.svelte';
  import { api } from '../lib/api.js';
  import { setLeaveGuard } from '../lib/router.svelte.js';
  $effect(() => { session.user; session.lang; session.token; session.ini; session.exe; session.remote; saveSession(); });

  $effect(() => { if (tab === 'general') refreshDevices(); });
  // live preview of a running camera
  function preview(node, id) {
    const set = (i) => { node.srcObject = cameraStream(i); };
    set(id);
    return { update: set, destroy: () => { node.srcObject = null; } };
  }

  const tabs = ['general', 'labels', 'boxes', 'elager', 'elela'];
  const iniTab = (k) => k === 'elager' || k === 'elela';
  let tab = $state('general');
  let dirty = $state(0);
  function switchTab(k) {
    if (k === tab) return;
    if (dirty && !confirm(t('ini.leave'))) return;
    dirty = 0;
    tab = k;
  }
  // closing or reloading the page, or going to another page of ElageR, with
  // unsaved settings asks first
  $effect(() => {
    if (!dirty) return;
    const h = (e) => { e.preventDefault(); e.returnValue = ''; };
    window.addEventListener('beforeunload', h);
    const unguard = setLeaveGuard(() => confirm(t('ini.leave')));
    return () => { window.removeEventListener('beforeunload', h); unguard(); };
  });
  let files = $state(null);
  let error = $state('');
  async function load() {
    error = '';
    try { files = await api.get('/settings'); } catch (e) { error = e.message; }
  }
  $effect(() => { if (iniTab(tab) && !files) load(); });
</script>

<div class="page">
  <h1>{t('settings.title')}</h1>
  <div class="tabs" role="tablist">
    {#each tabs as k}
      <button role="tab" aria-selected={tab === k} class:on={tab === k} onclick={() => switchTab(k)}>{t(`settings.tab.${k}`)}</button>
    {/each}
  </div>

  {#if tab === 'labels'}
    <LabelSettings />
  {:else if tab === 'boxes'}
    <BoxKindSettings />
  {:else if iniTab(tab)}
    {#if error}<p class="empty">{error}</p>
    {:else if !files}<p class="empty">{t('common.loading')}</p>
    {:else}{#key tab}<IniEditor file={files[tab]} maps={files.path_maps ?? []} bind:dirty onsaved={load} />{/key}{/if}
  {:else}
  <section class="panel form">
    <label class="field">{t('settings.user')}
      <input type="text" bind:value={session.user} />
      <span class="hint">{t('settings.user_hint')}</span>
    </label>
    <label class="field">{t('settings.language')}
      <select bind:value={session.lang}>
        {#each languages as l}<option value={l.code}>{l.name}</option>{/each}
      </select>
    </label>
    <label class="field">{t('settings.token')}
      <input type="text" bind:value={session.token} autocomplete="off" />
      <span class="hint">{t('settings.token_hint')}</span>
    </label>
    <label class="field check">
      <span><input type="checkbox" bind:checked={session.remote} /> {t('remote.allow')}</span>
      <span class="hint">{remote.error ? remote.error : remote.connected ? t('remote.connected_hint') : t('remote.allow_hint')}</span>
    </label>
    <div class="field camera">{t('camera.title')}
      {#if !camera.supported}<span class="hint">{t('camera.unsupported')}</span>
      {:else if !camera.secure}<span class="hint">{t('camera.insecure')}</span>
      {:else if !session.remote}<span class="hint">{t('camera.needs_remote')}</span>
      {:else}
        {#if camera.named && camera.devices.length}
          <ul class="cams">
            {#each camera.devices as d (d.id)}
              <li>
                <label><input type="checkbox" checked={camera.live.includes(d.id)} onchange={async (e) => { const el = e.currentTarget; await toggleCamera(d.id, el.checked); el.checked = camera.live.includes(d.id); }} /> {d.label}</label>
                {#if camera.live.includes(d.id)}<video use:preview={d.id} autoplay muted playsinline></video>{/if}
              </li>
            {/each}
          </ul>
        {:else}
          <span><button type="button" class="btn small" onclick={askPermission}>{t('camera.ask')}</button>{#if camera.named && camera.devices.length === 0} <span class="hint">{t('camera.none')}</span>{/if}</span>
        {/if}
        <span class="hint">{camera.error || t('camera.hint')}</span>
      {/if}
    </div>
    <label class="field">{t('settings.ini')}
      <input type="text" class="mono" bind:value={session.ini} placeholder={app.info?.ini_path ?? '/path/to/EleLa.ini'} spellcheck="false" />
      <span class="hint">{t('settings.ini_hint')}</span>
    </label>
    <label class="field">{t('settings.exe')}
      <input type="text" class="mono" bind:value={session.exe} placeholder={app.info?.exe_path ?? 'elager'} spellcheck="false" />
      <span class="hint">{t('settings.exe_hint')}</span>
    </label>
  </section>

  {#if app.info}
    <section class="panel">
      <h2>{t('settings.database')}</h2>
      <dl>
        <dt>{t('settings.database')}</dt><dd class="mono">{app.info.db} <span class="chip">{app.info.backend_name}</span>{#if app.info.readonly} <span class="chip warn">{t('common.readonly')}</span>{/if}</dd>
        <dt>{t('settings.elela_version')}</dt><dd class="mono">{app.info.elela_db_version ?? '?'}</dd>
        <dt>{t('settings.extension')}</dt><dd>{app.info.elager_ddl_version ? `v${app.info.elager_ddl_version}` : t('settings.not_installed')}</dd>
        <dt>ElageR</dt><dd class="mono">{app.info.version}{#if app.info.build?.git_hash} · {app.info.build.git_hash}{#if app.info.build.git_dirty} <span class="chip warn">{t('settings.build_dirty')}</span>{/if}{#if app.info.build.git_branch} <span class="chip">{app.info.build.git_branch}</span>{/if}{/if}</dd>
        {#if app.info.build?.build_time}<dt>{t('settings.build_time')}</dt><dd class="mono">{app.info.build.build_time}</dd>{/if}
      </dl>
    </section>
    {#if app.info.elager_ddl_version}
      <section class="panel">
        <h2>{t('settings.changelog')}</h2>
        <AuditTable limit={100} />
      </section>
    {/if}
  {/if}
  {/if}
</div>

<style>
  .cams { list-style: none; margin: 0.25rem 0; padding: 0; display: flex; flex-wrap: wrap; gap: 0.75rem; }
  .cams li { display: flex; flex-direction: column; gap: 0.35rem; }
  .cams video { width: 220px; aspect-ratio: 4 / 3; object-fit: cover; border-radius: 4px; background: #000; }
  .page { padding: var(--s5); display: grid; gap: var(--s4); max-width: 1100px; align-content: start; }
  .tabs { display: flex; flex-wrap: wrap; gap: 2px; border-bottom: 1px solid var(--line-2); }
  .tabs button { border: 0; background: none; padding: var(--s2) var(--s3); cursor: pointer; color: var(--ink-2); border-bottom: 3px solid transparent; margin-bottom: -1px; white-space: nowrap; font: inherit; }
  .tabs button.on { color: var(--ink); font-weight: 700; border-bottom-color: var(--copper); }
  section { padding: var(--s4); display: grid; gap: var(--s3); overflow: auto; }
  .form { max-width: 520px; }
  .hint { color: var(--ink-3); font-size: 0.82rem; }
  dl { display: grid; grid-template-columns: max-content 1fr; gap: var(--s2) var(--s4); margin: 0; }
  dt { color: var(--ink-2); }
  dd { margin: 0; word-break: break-all; }
</style>
