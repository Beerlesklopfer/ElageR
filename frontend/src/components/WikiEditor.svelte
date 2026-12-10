<!-- SPDX-FileCopyrightText: 2026 ElageR contributors -->
<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script>
  // Visual editor of a wiki text (TinyMCE). `value` stays Markdown: the server renders it
  // for the editor (POST /knowledge/preview), every change is turned back into Markdown
  // (wikiMarkdown.js), debounced and on leaving the editor. Loaded on demand by
  // MarkdownField, together with TinyMCE.
  import { onMount } from 'svelte';
  import { api } from '../lib/api.js';
  import { t } from '../lib/i18n.svelte.js';
  import { session } from '../lib/session.svelte.js';
  import { createEditor, htmlToMarkdown, prepareHtml } from '../lib/wikiEditor.js';

  // onfail(message): the editor could not start (MarkdownField falls back to the text field)
  let { value = $bindable(), id = undefined, onfail = null } = $props();
  let host;
  let editor = null;
  let ready = $state(false);
  // the Markdown loaded into the editor and the one last handed out
  let original = '';
  let emitted = '';
  let timer;

  async function renderHtml(md) {
    return (await api.post('/knowledge/preview', { markdown: md ?? '' })).html;
  }
  /** HTML of one wiki link, resolved by the server (red if the page does not exist). */
  async function wikiLink(target, label) {
    const html = await renderHtml(label ? `[[${target}|${label}]]` : `[[${target}]]`);
    const doc = new DOMParser().parseFromString(html, 'text/html');
    return doc.querySelector('[data-wiki][data-target]')?.outerHTML ?? null;
  }

  function convert() {
    clearTimeout(timer);
    timer = null;
    if (!editor || !ready) return;
    // all changes undone: the text exactly as it was
    const md = editor.undoManager.hasUndo() ? htmlToMarkdown(editor.getContent()) : original;
    if (md !== emitted) {
      emitted = md;
      value = md;
    }
  }
  /** Hands out the Markdown of a change not converted yet (before switching the mode). */
  export function flush() {
    if (timer) convert();
  }
  function schedule() {
    clearTimeout(timer);
    timer = setTimeout(convert, 250);
  }

  async function load(md) {
    original = emitted = md ?? '';
    const html = await renderHtml(original);
    if (!editor) return;
    ready = false;
    editor.setContent(prepareHtml(html));
    editor.undoManager.clear();
    // the loaded text is the first undo level: the first change can be undone (and is seen)
    editor.undoManager.add();
    editor.setDirty(false);
    ready = true;
  }

  // value changed from outside (not by this editor): load it
  $effect(() => {
    const md = value ?? '';
    if (ready && md !== emitted) load(md);
  });

  onMount(() => {
    let gone = false;
    // TinyMCE inside a shadow root renders its menus and dialogs there, i.e. inside the
    // app's modal <dialog> (the top layer) instead of under it in <body>
    const root = host.attachShadow({ mode: 'open' });
    const style = document.createElement('style');
    style.textContent = ':host { display: block; height: 100%; } .tox-tinymce { border-radius: 6px; }';
    const ta = document.createElement('textarea');
    if (id) ta.id = id;
    root.append(style, ta);
    // Esc in one of TinyMCE's dialogs closes that dialog, not the app's window
    const dlg = host.closest('dialog');
    const cancel = (e) => {
      if (root.querySelector('.tox-dialog, .tox-menu, .tox-pop')) {
        e.preventDefault();
        e.stopImmediatePropagation();
      }
    };
    dlg?.addEventListener('cancel', cancel, true);
    (async () => {
      try {
        original = emitted = value ?? '';
        const html = await renderHtml(original);
        if (gone) return;
        const ed = await createEditor(ta, { html, t, lang: session.lang, wikiLink, onchange: schedule, onblur: convert });
        if (gone) { ed.remove(); return; }
        editor = ed;
        ready = true;
      } catch (e) {
        if (!gone) onfail?.(e?.message ?? String(e));
      }
    })();
    return () => {
      gone = true;
      dlg?.removeEventListener('cancel', cancel, true);
      // a change typed just before closing or switching still counts
      if (timer) convert();
      editor?.remove();
      editor = null;
    };
  });
</script>

<div class="visual" bind:this={host}></div>
{#if !ready}<p class="muted small loading">{t('common.loading')}</p>{/if}

<style>
  .visual { flex: 1; min-height: 16em; }
  .loading { margin: 0; }
</style>
