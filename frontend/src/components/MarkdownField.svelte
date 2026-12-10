<!-- SPDX-FileCopyrightText: 2026 ElageR contributors -->
<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script>
  // Markdown editor with live preview: text on the left, the page as the server renders
  // it on the right (wiki links resolved), refreshed shortly after typing stops.
  import { api } from '../lib/api.js';
  import { t } from '../lib/i18n.svelte.js';

  // value: no fallback, a new record binds an undefined field
  let { value = $bindable(), id = undefined, maxlength = undefined } = $props();
  let html = $state('');
  let error = $state('');
  let seq = 0;
  let timer;
  async function render(md) {
    const my = ++seq;
    try {
      const r = await api.post('/knowledge/preview', { markdown: md ?? '' });
      if (my === seq) { html = r.html; error = ''; }
    } catch (e) {
      if (my === seq) error = e.message;
    }
  }
  // debounced: the first text right away, then 300 ms after the last key
  let first = true;
  $effect(() => {
    const md = value;
    clearTimeout(timer);
    if (first) { first = false; render(md); return; }
    timer = setTimeout(() => render(md), 300);
    return () => clearTimeout(timer);
  });
  // a click in the preview must not leave the dialog
  function click(e) {
    if (e.target.closest('a')) e.preventDefault();
  }
</script>

<div class="md">
  <textarea {id} bind:value {maxlength} spellcheck="true" aria-label={t('knowledge.text')}></textarea>
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div class="preview" aria-label={t('knowledge.preview')} aria-live="polite" onclick={click}>
    {#if error}<p class="bad small">{error}</p>
    {:else if html.trim()}<div class="wiki-text">{@html html}</div>
    {:else}<p class="muted small">{t('knowledge.preview_empty')}</p>{/if}
  </div>
</div>
<small class="hint">{t('knowledge.syntax_hint')}</small>

<style>
  .md { display: grid; grid-template-columns: 1fr 1fr; gap: var(--s3); min-height: 14em; height: 100%; }
  textarea { height: 100%; min-height: 14em; resize: none; font-family: var(--mono, ui-monospace, monospace); font-size: 0.88rem; color: var(--ink); }
  .preview { overflow: auto; min-height: 14em; border: 1px solid var(--line); border-radius: var(--r-s); padding: var(--s2) var(--s3); background: #fff; color: var(--ink); }
  .hint { color: var(--ink-3); font-size: 0.8rem; }
  .bad { color: var(--red); }
  @media (max-width: 700px) { .md { grid-template-columns: 1fr; } }
</style>
