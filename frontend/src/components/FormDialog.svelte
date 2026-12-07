<!-- SPDX-FileCopyrightText: 2026 ElageR contributors -->
<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script>
  // Generic edit dialog driven by a field list.
  // A select field may carry `add: async () => id | null` (e.g. "new address"):
  // a "+" next to it creates the entry and selects it.
  import { tick } from 'svelte';
  import Modal from './Modal.svelte';
  import { t } from '../lib/i18n.svelte.js';
  // `error`: message shown inside the dialog (toasts sit behind the modal backdrop).
  let { open = $bindable(false), title, fields, values = {}, onsave, saveLabel, ondelete = null, error = null } = $props();
  let v = $state({});
  let busy = $state(false);
  // Several dialogs live on one page (and may be stacked): the submit button needs its own form.
  const formId = `form-dialog-${Math.random().toString(36).slice(2, 10)}`;
  let errorEl = $state(null);
  $effect(() => {
    if (error && errorEl) errorEl.scrollIntoView({ block: 'nearest' });
  });
  async function addEntry(f) {
    const id = await f.add();
    if (id === null || id === undefined) return;
    await tick(); // let the new option appear first
    v[f.key] = id;
  }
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
        if (x !== values[f.key] || f.always) out[f.key] = x;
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
      {:else}
        <label class="field" class:wide={f.wide || f.type === 'textarea'}>
          {f.label}
          {#if f.type === 'textarea'}
            <textarea rows="4" bind:value={v[f.key]}></textarea>
          {:else if f.type === 'select'}
            <span class="pick">
              <select bind:value={v[f.key]}>
                {#if !f.required}<option value={null}>—</option>{/if}
                {#each f.options as o}<option value={o.value}>{o.label}</option>{/each}
              </select>
              {#if f.add}<button class="btn small" type="button" title={f.addLabel} aria-label={f.addLabel} onclick={() => addEntry(f)}>+</button>{/if}
            </span>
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
  {#if error}<p class="error" role="alert" bind:this={errorEl}>{error}</p>{/if}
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
  .error { margin: 0; padding: var(--s2) var(--s3); border-left: 3px solid var(--red); color: var(--red); background: rgba(23, 32, 30, 0.04); border-radius: var(--r-s); }
  .pick { display: flex; gap: var(--s2); align-items: center; }
  .pick select { flex: 1; min-width: 0; font-size: 0.95rem; color: var(--ink); }
  .check { display: flex; align-items: center; gap: var(--s2); align-self: end; height: 34px; }
</style>
