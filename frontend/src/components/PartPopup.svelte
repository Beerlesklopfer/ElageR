<!-- SPDX-FileCopyrightText: 2026 ElageR contributors -->
<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script>
  // A part as a window over the current page, zoomed to the full screen at first.
  // onclose decides; if the part is still set afterwards (unsaved changes kept), it stays open.
  // trail: where it was opened from (box / drawer / part), shown as the window's path.
  import PartDetail from '../views/PartDetail.svelte';
  import Window from './Window.svelte';
  import { t } from '../lib/i18n.svelte.js';

  let { id, onclose, onchange, trail = [] } = $props();
  let zoomed = $state(true);
  const open = $derived(!!id);
  // every part opens zoomed, even after the last one was made smaller
  $effect(() => { if (!id) zoomed = true; });
  function close() { if (id) onclose?.(); }
</script>

<Window open={open} bind:zoomed width={1200} flush bench title={t('parts.title')} {trail} onclose={close}>
  {#if id}
    <div class="part">{#key id}<PartDetail {id} {onchange} onclose={close} />{/key}</div>
  {/if}
</Window>

<style>
  .part { max-width: 1400px; margin-inline: auto; }
</style>
