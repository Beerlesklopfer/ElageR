<!-- SPDX-FileCopyrightText: 2026 ElageR contributors -->
<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script>
  // A part as a full-screen popup (native <dialog>: Esc, focus trap, nested dialogs on top).
  // onclose decides; if the part is still set afterwards (unsaved changes kept), it reopens.
  import PartDetail from '../views/PartDetail.svelte';
  import { t } from '../lib/i18n.svelte.js';

  let { id, onclose, onchange } = $props();
  let dlg = $state();

  $effect(() => {
    if (!dlg) return;
    if (id && !dlg.open) dlg.showModal();
    if (!id && dlg.open) dlg.close();
  });
  function close() {
    if (!id) return;
    onclose?.();
    setTimeout(() => { if (id && dlg && !dlg.open) dlg.showModal(); }, 50);
  }
</script>

<dialog class="partpop" bind:this={dlg} onclose={close} aria-label={t('parts.title')}>
  <div class="pophead">
    <button type="button" class="btn quiet" onclick={close} aria-label={t('common.close')} title={t('common.close')}>✕</button>
  </div>
  <div class="popbody">
    {#if id}
      {#key id}<PartDetail {id} {onchange} onclose={close} />{/key}
    {/if}
  </div>
</dialog>

<style>
  .partpop {
    width: 100vw; height: 100dvh; max-width: none; max-height: none; margin: 0; padding: 0; border: 0;
    background: var(--bench); color: var(--ink);
  }
  .partpop[open] { display: grid; grid-template-rows: auto 1fr; }
  .partpop::backdrop { background: rgba(11, 61, 54, 0.35); }
  .pophead { display: flex; justify-content: flex-end; padding: var(--s2) var(--s3); border-bottom: 1px solid var(--line); background: var(--silk); }
  .popbody { min-height: 0; overflow: auto; }
  .popbody > :global(*) { max-width: 1400px; margin-inline: auto; }
</style>
