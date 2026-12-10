<!-- SPDX-FileCopyrightText: 2026 ElageR contributors -->
<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script>
  // Book in / take out / stocktaking / move for one storage place or variant.
  import Modal from './Modal.svelte';
  import { api } from '../lib/api.js';
  import { t } from '../lib/i18n.svelte.js';
  import { qty } from '../lib/format.js';
  import { toast, fail } from '../lib/toast.svelte.js';

  let { open = $bindable(false), mode = 'in', entry = null, variant = null, boxes = [], ondone } = $props();

  // several instances can be on one page (storage view and part window): the button must name its own form

  const uid = $props.id();
  const formId = `stock-form-${uid}`;
  let amount = $state('');
  let reason = $state('');
  let boxId = $state(null);
  let compartment = $state('');
  let busy = $state(false);
  let input = $state();

  $effect(() => {
    if (open) {
      // a move takes the whole place by default (also an empty one, which has nothing to book)
      amount = mode === 'count' || (mode === 'move' && entry) ? (entry?.menge ?? 0) : '';
      reason = '';
      boxId = entry?.kiste_id ?? null;
      compartment = '';
      setTimeout(() => input?.select(), 50);
    }
  });

  const title = $derived(
    { in: t('storage.book_in'), out: t('storage.book_out'), count: t('storage.count'), move: t('storage.transfer') }[mode],
  );

  async function submit(e) {
    e.preventDefault();
    const n = Number(String(amount).replace(',', '.'));
    // moving the whole place (stock 0 included) moves the entry itself when the variant has
    // no place at the target yet (decided by the server like any move)
    const whole = mode === 'move' && entry && n === Number(entry.menge ?? 0);
    if (!isFinite(n) || n < 0 || (n === 0 && mode !== 'count' && !whole)) return;
    busy = true;
    try {
      let r;
      if (mode === 'count') {
        r = (await api.post('/stock/count', { bauteilkiste_id: entry.id, quantity: n, reason: reason || null })).booking;
      } else if (mode === 'move') {
        r = await api.post('/stock/transfer', { from_bauteilkiste_id: entry.id, to_kiste_id: Number(boxId), quantity: n, to_lagernr: compartment.trim() || null, whole_place: whole });
        // the entry itself moved (no booking)
        if (r.from.bewegung_id === 0) { toast(t('common.saved')); r = null; } else r = r.from;
      } else {
        r = await api.post('/stock/book', {
          bauteilkiste_id: entry?.id ?? null,
          variante_id: entry ? null : variant?.id,
          kiste_id: entry ? null : boxId ? Number(boxId) : null,
          delta: mode === 'out' ? -n : n,
          reason: reason || null,
          anlegen: true,
        });
      }
      if (r) toast(t('storage.booked', { before: qty(r.menge_vorher), after: qty(r.menge_nachher) }));
      open = false;
      ondone?.();
    } catch (err) { fail(err); } finally { busy = false; }
  }
</script>

<Modal bind:open {title} width={420} name="stock">
  <form id={formId} class="form" onsubmit={submit}>
    <p class="muted">
      {#if entry}{entry.variante ?? ''} · {entry.kiste ?? t('storage.without_box')} {entry.lagernr ?? ''} · {t('storage.quantity')} <strong>{qty(entry.menge)}</strong>
      {:else if variant}{variant.bezeichnung ?? ''}{/if}
    </p>
    <label class="field">{mode === 'count' ? t('storage.counted') : t('common.quantity')}
      <input bind:this={input} class="big" type="text" inputmode="decimal" bind:value={amount} required />
    </label>
    {#if (!entry && mode === 'in') || mode === 'move'}
      <label class="field">{mode === 'move' ? t('storage.target_box') : t('storage.box')}
        <select bind:value={boxId} required={mode === 'move'}>
          <option value={null}>{t('storage.without_box')}</option>
          {#each boxes as b}<option value={b.id}>{b.bezeichnung}</option>{/each}
        </select>
      </label>
    {/if}
    {#if mode === 'move'}
      <label class="field">{t('storage.compartment')}<input type="text" bind:value={compartment} /></label>
    {:else}
      <label class="field">{t('storage.reason')}<input type="text" bind:value={reason} /></label>
    {/if}
  </form>
  {#snippet actions()}
    <button class="btn" type="button" onclick={() => (open = false)}>{t('common.cancel')}</button>
    <button class="btn primary" type="submit" form={formId} disabled={busy}>{title}</button>
  {/snippet}
</Modal>

<style>
  .form { display: grid; gap: var(--s3); }
  .big { height: 48px; font-size: 1.5rem; font-family: var(--mono); }
</style>
