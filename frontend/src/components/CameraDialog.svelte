<!-- SPDX-FileCopyrightText: 2026 ElageR contributors -->
<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script>
  // Camera popup (header button): which cameras of this workstation the AI may look through.
  import { untrack } from 'svelte';
  import Modal from './Modal.svelte';
  import { t } from '../lib/i18n.svelte.js';
  import { session, saveSession } from '../lib/session.svelte.js';
  import { camera, askPermission, refreshDevices, toggleCamera, cameraStream } from '../lib/camera.svelte.js';
  import { remote, askState, askAI } from '../lib/remote.svelte.js';
  let question = $state('');
  const canAsk = $derived(remote.connected && askState.state !== 'sending' && askState.state !== 'queued');
  function ask() {
    if (canAsk && askAI(question.trim() || t('camera.ask_ai_default'))) question = '';
  }
  const askHint = $derived(
    askState.state === 'error' ? askState.error
    : askState.state ? t(`camera.ask_${askState.state}`)
    : remote.connected ? t('camera.ask_ai_hint') : t('camera.ask_offline'));
  let { open = $bindable(false) } = $props();

  $effect(() => { if (open) untrack(refreshDevices); });
  // live preview of a running camera
  function preview(node, id) {
    const set = (i) => { node.srcObject = cameraStream(i); };
    set(id);
    return { update: set, destroy: () => { node.srcObject = null; } };
  }
</script>

<Modal bind:open title={t('camera.title')} width={560} passive>
{#if open}
  {#if !camera.supported}<span class="hint">{t('camera.unsupported')}</span>
  {:else if !camera.secure}<span class="hint">{t('camera.insecure')}</span>
  {:else if !session.remote}
    <label class="check"><input type="checkbox" bind:checked={session.remote} onchange={saveSession} /> {t('remote.allow')}</label>
    <span class="hint">{t('camera.needs_remote')}</span>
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
    {#if camera.live.length}
      <div class="ask">
        <input type="text" bind:value={question} placeholder={t('camera.ask_ai_default')} maxlength="200" onkeydown={(e) => e.key === 'Enter' && !e.isComposing && ask()} />
        <button type="button" class="btn" disabled={!canAsk} onclick={ask}>{t('camera.ask_ai')}</button>
      </div>
      <span class="hint" class:copper={askState.state === 'taken'} role="status">{askHint}</span>
    {/if}
  {/if}
{/if}
</Modal>

<style>
  .cams { list-style: none; margin: 0; padding: 0; display: flex; flex-wrap: wrap; gap: var(--s3); }
  .cams li { display: flex; flex-direction: column; gap: 0.35rem; }
  .ask { display: flex; gap: var(--s2); }
  .ask input { flex: 1; }
  .copper { color: var(--copper-2); }
  .cams video { width: 240px; aspect-ratio: 4 / 3; object-fit: cover; border-radius: 4px; background: #000; }
</style>
