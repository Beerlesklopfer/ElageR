<!-- SPDX-FileCopyrightText: 2026 ElageR contributors -->
<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script>
  // Camera popup (header button): which cameras of this workstation the AI may look through.
  import { untrack } from 'svelte';
  import Modal from './Modal.svelte';
  import AiChat from './AiChat.svelte';
  import { t } from '../lib/i18n.svelte.js';
  import { session, saveSession } from '../lib/session.svelte.js';
  import { camera, askPermission, refreshDevices, toggleCamera, cameraStream, held, holdPictures, releasePictures, setEnhance } from '../lib/camera.svelte.js';
  import { remote, askState, askAI } from '../lib/remote.svelte.js';
  let question = $state('');
  let snapError = $state('');
  let snapping = $state(false);
  const canAsk = $derived(remote.connected && !snapping && askState.state !== 'sending' && askState.state !== 'queued');
  /** the frozen picture of camera `id`, if one is held */
  const frozen = (id) => held.pics.find((p) => p.id === id);
  async function snapshot() {
    snapError = '';
    snapping = true;
    try { await holdPictures(false); } catch (e) { snapError = String(e?.message || e); } finally { snapping = false; }
  }
  // the question goes with the pictures of this moment: without a Snapshot of the user, a new one
  // is taken for every question (never the picture of an earlier one)
  async function ask() {
    if (!canAsk) return;
    snapError = '';
    if (!held.pics.length || held.auto) {
      snapping = true;
      try { await holdPictures(true); } catch (e) { snapError = String(e?.message || e); return; } finally { snapping = false; }
    }
    if (askAI(question.trim() || t('camera.ask_ai_default'))) question = '';
    else if (held.auto) releasePictures();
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

<!-- preview of the marking enhancement (the pictures for the AI get the exact one, camera.svelte.js) -->
<svg width="0" height="0" style="position:absolute" aria-hidden="true">
  <filter id="elager-enhance" color-interpolation-filters="sRGB">
    <feColorMatrix type="saturate" values="0" />
    <feComponentTransfer><feFuncR type="linear" slope="1.8" intercept="-0.4" /><feFuncG type="linear" slope="1.8" intercept="-0.4" /><feFuncB type="linear" slope="1.8" intercept="-0.4" /></feComponentTransfer>
    <feConvolveMatrix order="3" kernelMatrix="0 -1 0 -1 5 -1 0 -1 0" preserveAlpha="true" />
  </filter>
</svg>

<Modal bind:open title={t('camera.title')} width={640} passive>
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
            {#if frozen(d.id)}<img src={frozen(d.id).url} alt={t('camera.frozen_alt', { name: d.label })} class="frozen" />
            {:else if camera.live.includes(d.id)}<video use:preview={d.id} class:enhanced={camera.enhance.includes(d.id)} autoplay muted playsinline></video>{/if}
            {#if camera.live.includes(d.id)}
              <label class="small" title={t('camera.enhance_hint')}><input type="checkbox" checked={camera.enhance.includes(d.id)} onchange={(e) => setEnhance(d.id, e.currentTarget.checked)} /> {t('camera.enhance')}</label>
            {/if}
          </li>
        {/each}
      </ul>
    {:else}
      <span><button type="button" class="btn small" onclick={askPermission}>{t('camera.ask')}</button>{#if camera.named && camera.devices.length === 0} <span class="hint">{t('camera.none')}</span>{/if}</span>
    {/if}
    <span class="hint">{camera.error || t('camera.hint')}</span>
    {#if camera.live.length}
      <div class="snap">
        {#if held.pics.length && !held.auto}
          <button type="button" class="btn small" onclick={releasePictures}>{t('camera.snap_discard')}</button>
          <span class="hint copper">{t('camera.snap_held', { time: new Date(held.at).toLocaleTimeString() })}</span>
        {:else}
          <button type="button" class="btn small" disabled={snapping} onclick={snapshot}>{t('camera.snap')}</button>
          <span class="hint">{snapError || (held.pics.length ? t('camera.snap_question') : t('camera.snap_hint'))}</span>
        {/if}
      </div>
      <div class="ask">
        <input type="text" bind:value={question} placeholder={t('camera.ask_ai_default')} maxlength="200" onkeydown={(e) => e.key === 'Enter' && !e.isComposing && ask()} />
        <button type="button" class="btn" disabled={!canAsk} onclick={ask}>{t('camera.ask_ai')}</button>
      </div>
      <span class="hint" class:copper={askState.state === 'taken'} role="status">{askHint}</span>
    {/if}
  {/if}
  <AiChat />
{/if}
</Modal>

<style>
  .cams { list-style: none; margin: 0; padding: 0; display: flex; flex-wrap: wrap; gap: var(--s3); }
  .cams li { display: flex; flex-direction: column; gap: 0.35rem; }
  .ask { display: flex; gap: var(--s2); }
  .snap { display: flex; gap: var(--s2); align-items: center; }
  .ask input { flex: 1; }
  .copper { color: var(--copper-2); }
  .cams video, .cams img { width: 240px; aspect-ratio: 4 / 3; object-fit: cover; border-radius: 4px; background: #000; }
  .cams video.enhanced { filter: url(#elager-enhance); }
  .cams label.small { font-size: 0.85em; }
  /* a frozen picture is not live: copper frame */
  .cams img.frozen { outline: 2px solid var(--copper-2); outline-offset: 1px; }
</style>
