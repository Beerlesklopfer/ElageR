<!-- SPDX-FileCopyrightText: 2026 ElageR contributors -->
<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script>
  // Generic edit dialog driven by a field list.
  import Modal from './Modal.svelte';
  import PathField from './PathField.svelte';
  import { t } from '../lib/i18n.svelte.js';
  let { open = $bindable(false), title, fields, values = {}, onsave, saveLabel, ondelete = null } = $props();
  // several dialogs live on one page: the save button must name its own form
  const uid = $props.id();
  const formId = `form-dialog-${uid}`;
  let v = $state({});
  let busy = $state(false);
  $effect(() => {
    if (open) v = { ...values };
  });
  async function submit(e) {
    e?.preventDefault();
    busy = true;
    try {
      const out = {};
      for (const f of fields) {
        let x = v[f.key];
        if (f.type === 'number' || f.type === 'int') x = x === '' || x === undefined || x === null ? null : Number(x);
        if (f.type === 'int' && x !== null) x = Math.round(x);
        if (f.type === 'checkbox') x = x ? 1 : 0;
        if (f.type === 'select' && f.numeric) x = x === '' || x === undefined || x === null ? null : Number(x);
        // edits send only what changed; a new record (no id) also sends its preset values
        const preset = !('id' in values) && x !== undefined && x !== null && x !== '';
        if (x !== values[f.key] || f.always || preset) out[f.key] = x;
      }
      await onsave(out);
      open = false;
    } finally { busy = false; }
  }
</script>

<Modal bind:open {title} width={560}>
  <form class="grid" onsubmit={submit} id={formId}>
    {#each fields as f}
      {#if f.type === 'checkbox'}
        <label class="check" class:wide={f.wide}><input type="checkbox" bind:checked={v[f.key]} /> {f.label}</label>
      {:else if f.type === 'dir' || f.type === 'file'}
        <!-- no <label> around it: the chooser dialog inside would forward clicks to the input -->
        <div class="field" class:wide={f.wide}>
          <label for={`${formId}-${f.key}`}>{f.label}</label>
          <PathField id={`${formId}-${f.key}`} mode={f.type} ext={f.ext ?? ''} bind:value={v[f.key]} />
          {#if f.hint}<small class="hint">{f.hint}</small>{/if}
        </div>
      {:else}
        <label class="field" class:wide={f.wide || f.type === 'textarea'}>
          {f.label}
          {#if f.type === 'textarea'}
            <textarea rows="4" bind:value={v[f.key]}></textarea>
          {:else if f.type === 'select'}
            <select bind:value={v[f.key]}>
              {#if !f.required}<option value={null}>—</option>{/if}
              {#each f.options as o}<option value={o.value}>{o.label}</option>{/each}
            </select>
          {:else if f.type === 'number'}
            <input type="number" step="any" bind:value={v[f.key]} />
          {:else if f.type === 'int'}
            <input type="number" step="1" bind:value={v[f.key]} />
          {:else}
            <input type="text" bind:value={v[f.key]} required={f.required} />
          {/if}
          {#if f.hint}<small class="hint">{f.hint}</small>{/if}
        </label>
      {/if}
    {/each}
  </form>
  {#snippet actions()}
    {#if ondelete}<button class="btn quiet danger" type="button" style="margin-right: auto" onclick={ondelete}>{t('common.delete')}</button>{/if}
    <button class="btn" type="button" onclick={() => (open = false)}>{t('common.cancel')}</button>
    <button class="btn primary" type="submit" form={formId} disabled={busy}>{saveLabel ?? t('common.save')}</button>
  {/snippet}
</Modal>

<style>
  .grid { display: grid; grid-template-columns: 1fr 1fr; gap: var(--s3); }
  .wide { grid-column: 1 / -1; }
  .hint { color: var(--ink-3); font-size: 0.8rem; }
  div.field { display: grid; gap: 2px; font-size: 0.86rem; color: var(--ink-2); }
  div.field :global(input) { font-size: 0.95rem; color: var(--ink); }
  .check { display: flex; align-items: center; gap: var(--s2); align-self: end; height: 34px; }
</style>
