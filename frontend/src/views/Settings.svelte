<!-- SPDX-FileCopyrightText: 2026 ElageR contributors -->
<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script>
  import { t, languages } from '../lib/i18n.svelte.js';
  import { session, saveSession } from '../lib/session.svelte.js';
  import { app } from '../lib/app.svelte.js';
  import AuditTable from '../components/AuditTable.svelte';
  $effect(() => { session.user; session.lang; session.token; session.ini; session.exe; saveSession(); });
</script>

<div class="page">
  <h1>{t('settings.title')}</h1>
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
        <dt>ElageR</dt><dd class="mono">{app.info.version}</dd>
      </dl>
    </section>
    {#if app.info.elager_ddl_version}
      <section class="panel">
        <h2>{t('settings.changelog')}</h2>
        <AuditTable limit={100} />
      </section>
    {/if}
  {/if}
</div>

<style>
  .page { padding: var(--s5); display: grid; gap: var(--s4); max-width: 900px; align-content: start; }
  section { padding: var(--s4); display: grid; gap: var(--s3); overflow: auto; }
  .form { max-width: 520px; }
  .hint { color: var(--ink-3); font-size: 0.82rem; }
  dl { display: grid; grid-template-columns: max-content 1fr; gap: var(--s2) var(--s4); margin: 0; }
  dt { color: var(--ink-2); }
  dd { margin: 0; word-break: break-all; }
</style>
