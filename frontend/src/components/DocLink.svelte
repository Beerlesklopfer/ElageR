<script>
  // EleLa stores datasheets ("Handbuch") mostly as file paths (UNC, drive letters,
  // smb mounts). Browsers may not open those – show the path and offer to copy it.
  import { t } from '../lib/i18n.svelte.js';
  import { toast, fail } from '../lib/toast.svelte.js';
  import { copyText } from '../lib/clipboard.js';
  let { href } = $props();
  const isUrl = $derived(/^https?:\/\//i.test(href ?? ''));
  const name = $derived((href ?? '').split(/[\\/]/).filter(Boolean).pop() ?? href);
  async function copy() {
    try { await copyText(href); toast(t('ai.copied')); } catch { fail(new Error(t('common.copy_failed'))); }
  }
</script>

{#if href}
  {#if isUrl}
    <a class="small" href={href} target="_blank" rel="noopener">{t('common.datasheet')}</a>
  {:else}
    <span class="doc small" title={href}>
      {t('common.datasheet')}: <span class="mono">{name}</span>
      <button class="btn quiet small" onclick={copy} title={href}>{t('common.copy_path')}</button>
    </span>
  {/if}
{/if}

<style>
  .doc { display: inline-flex; align-items: center; gap: var(--s1); color: var(--ink-2); }
</style>
