<!-- SPDX-FileCopyrightText: 2026 ElageR contributors -->
<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script>
  // Login page: shown instead of the app while the server wants a login
  // (401 with login: true) and no token is typed in. Name and password go to
  // POST /api/login; the session cookie is set by the server (HttpOnly).
  import { t, languages } from '../lib/i18n.svelte.js';
  import { session, saveSession } from '../lib/session.svelte.js';
  import { login } from '../lib/auth.svelte.js';

  let name = $state('');
  let password = $state('');
  let busy = $state(false);
  let error = $state('');

  async function submit(e) {
    e.preventDefault();
    if (!name.trim() || !password) return;
    busy = true;
    error = '';
    try {
      await login(name.trim(), password);
    } catch (err) {
      error = err.message;
      password = '';
    } finally {
      busy = false;
    }
  }
</script>

<div class="wrap">
  <form class="panel card" onsubmit={submit}>
    <div class="brand">
      <svg viewBox="0 0 32 32" width="36" height="36" aria-hidden="true">
        <rect x="3" y="12" width="26" height="8" rx="4" fill="var(--copper)" />
        <rect x="10" y="12" width="2.4" height="8" fill="var(--silk)" />
        <rect x="15" y="12" width="2.4" height="8" fill="var(--silk)" />
        <rect x="20" y="12" width="2.4" height="8" fill="#1d1d1d" opacity=".55" />
      </svg>
      <div>
        <h1>ElageR</h1>
        <p class="sub">{t('auth.title')}</p>
      </div>
    </div>
    <label class="field">{t('auth.name')}
      <!-- svelte-ignore a11y_autofocus -->
      <input type="text" bind:value={name} autocomplete="username" autofocus required maxlength="50" />
    </label>
    <label class="field">{t('auth.password')}
      <input type="password" bind:value={password} autocomplete="current-password" required />
    </label>
    {#if error}<p class="error" role="alert">{error}</p>{/if}
    <button class="btn primary" type="submit" disabled={busy || !name.trim() || !password}>{busy ? t('auth.busy') : t('auth.login')}</button>
    <p class="hint">{t('auth.hint')}</p>
    <label class="field lang">{t('settings.language')}
      <select bind:value={session.lang} onchange={saveSession}>
        {#each languages as l}<option value={l.code}>{l.name}</option>{/each}
      </select>
    </label>
  </form>
</div>

<style>
  .wrap { min-height: 100%; display: grid; place-items: center; padding: var(--s5); background: var(--mask);
    background-image: linear-gradient(90deg, transparent 22px, rgba(184,105,46,.18) 22px, rgba(184,105,46,.18) 24px, transparent 24px); }
  .card { width: min(380px, 100%); padding: var(--s5); display: grid; gap: var(--s3); }
  .brand { display: flex; align-items: center; gap: var(--s3); margin-bottom: var(--s2); }
  h1 { margin: 0; font-size: 1.4rem; }
  .sub { margin: 0; color: var(--ink-2); }
  .error { margin: 0; color: var(--red, #b3261e); }
  .hint { margin: 0; color: var(--ink-3); font-size: 0.82rem; }
  .lang { margin-top: var(--s2); }
</style>
