<!-- SPDX-FileCopyrightText: 2026 ElageR contributors -->
<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script>
  // Book in / take out / stocktaking / move for one storage place or variant.
  import Modal from './Modal.svelte';
  import { api } from '../lib/api.js';
  import { t } from '../lib/i18n.svelte.js';
  import { qty } from '../lib/format.js';
  import { toast } from '../lib/toast.svelte.js';
  import { untrack } from 'svelte';

  // variant mode (no entry): `variants` are the part's variants to choose from (a selector
  // appears with more than one), `places` its storage entries (to book onto an existing place)
  let { open = $bindable(false), mode = 'in', entry = null, variant = null, variants = [], places = [], boxes = [], ondone } = $props();

  // several instances can be on one page (storage view and part window): the button must name its own form

  const uid = $props.id();
  const formId = `stock-form-${uid}`;
  let amount = $state('');
  let reason = $state('');
  let boxId = $state(null);
  let compartment = $state('');
  let busy = $state(false);
  let input = $state();
  let error = $state(null);
  // variant mode: the chosen variant and the target ('e:<entry id>' = existing place,
  // 'k:<box id>' = new place in a box, '' = without box)
  let variantId = $state(null);
  let target = $state('');

  const variantMode = $derived(!entry && mode === 'in');
  const vlabel = (v) => [v.bezeichnung, v.gehause, v.artikelnr].filter(Boolean).join(' · ') || v.info || `#${v.id}`;
  const variantList = $derived(variants.length ? variants : variant ? [variant] : []);
  const chosen = $derived(variantList.find((v) => v.id === variantId) ?? null);
  const ownPlaces = $derived(variantId == null ? [] : places.filter((e) => e.bauteilvariante_id === variantId));
  // a place without box that exists already is listed among the existing ones
  const hasLoose = $derived(ownPlaces.some((e) => !e.kiste_id));
  const placeLabel = (e) => [e.kiste ?? t('storage.without_box'), e.lagernr ? `${t('storage.compartment')} ${e.lagernr}` : '', `${t('storage.quantity')} ${qty(e.menge)}`].filter(Boolean).join(' · ');
  // an existing place first: the one with the most stock
  function defaultTarget(vid) {
    const own = places.filter((e) => e.bauteilvariante_id === vid);
    if (!own.length) return '';
    const best = own.reduce((a, b) => ((b.menge ?? 0) > (a.menge ?? 0) ? b : a));
    return `e:${best.id}`;
  }

  $effect(() => {
    if (open) {
      untrack(() => {
        // a move takes the whole place by default (also an empty one, which has nothing to book)
        amount = mode === 'count' || (mode === 'move' && entry) ? (entry?.menge ?? 0) : '';
        reason = '';
        boxId = entry?.kiste_id ?? null;
        compartment = '';
        error = null;
        // with several variants nothing is preselected: the user has to pick one
        variantId = variant?.id ?? (variantList.length === 1 ? variantList[0].id : null);
        target = variantId == null ? '' : defaultTarget(variantId);
      });
      setTimeout(() => input?.select(), 50);
    }
  });
  function pickVariant(vid) {
    variantId = vid;
    target = vid == null ? '' : defaultTarget(vid);
    error = null;
  }

  const title = $derived(
    { in: t('storage.book_in'), out: t('storage.book_out'), count: t('storage.count'), move: t('storage.transfer') }[mode],
  );

  async function submit(e) {
    e.preventDefault();
    const n = Number(String(amount).replace(',', '.'));
    // moving the whole place (stock 0 included) moves the entry itself when the variant has
    // no place at the target yet (decided by the server like any move)
    const whole = mode === 'move' && entry && n === Number(entry.menge ?? 0);
    const text = String(amount).trim();
    if (!text || !isFinite(n) || n < 0 || (n === 0 && mode !== 'count' && !whole)) {
      error = mode === 'count' ? t('storage.qty_invalid_count') : t('storage.qty_invalid');
      setTimeout(() => input?.select(), 0);
      return;
    }
    if (variantMode && !chosen) { error = t('storage.variant_required'); return; }
    error = null;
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
        let placeId = !entry && target.startsWith('e:') ? Number(target.slice(2)) : null;
        // a new place in a box is created first (refused if the variant has that place
        // already), so the booking never lands silently on another place of the variant
        if (!entry && target.startsWith('k:')) {
          placeId = (await api.post('/stock/entries', { variante_id: chosen.id, kiste_id: Number(target.slice(2)), lagernr: compartment.trim() || null })).id;
        }
        r = await api.post('/stock/book', {
          bauteilkiste_id: entry?.id ?? placeId,
          variante_id: entry || placeId ? null : chosen?.id,
          // "without box": only the variant's place without box (created if missing)
          ohne_kiste: !entry && !placeId,
          delta: mode === 'out' ? -n : n,
          reason: reason || null,
          anlegen: true,
        });
      }
      if (r) toast(t('storage.booked', { before: qty(r.menge_vorher), after: qty(r.menge_nachher) }));
      open = false;
      ondone?.();
    } catch (err) { error = err?.message || String(err); } finally { busy = false; }
  }
</script>

<Modal bind:open {title} width={420} name="stock">
  <form id={formId} class="form" onsubmit={submit}>
    <p class="muted">
      {#if entry}{entry.variante ?? ''} · {entry.kiste ?? t('storage.without_box')} {entry.lagernr ?? ''} · {t('storage.quantity')} <strong>{qty(entry.menge)}</strong>
      {:else if chosen && variantList.length === 1}{vlabel(chosen)}{/if}
    </p>
    {#if variantMode && variantList.length > 1}
      <label class="field">{t('variant.name')}
        <select value={variantId ?? ""} onchange={(e) => pickVariant(e.currentTarget.value === "" ? null : Number(e.currentTarget.value))}>
          <option value="">{t('storage.variant_pick')}</option>
          {#each variantList as v (v.id)}<option value={v.id}>{vlabel(v)}</option>{/each}
        </select>
      </label>
    {/if}
    <label class="field">{mode === 'count' ? t('storage.counted') : t('common.quantity')}
      <input bind:this={input} class="big" type="text" inputmode="decimal" bind:value={amount} required />
    </label>
    {#if variantMode}
      <label class="field">{t('storage.place')}
        <select bind:value={target} disabled={!chosen}>
          {#if ownPlaces.length}
            <optgroup label={t('storage.place_existing')}>
              {#each ownPlaces as e (e.id)}<option value={`e:${e.id}`}>{placeLabel(e)}</option>{/each}
            </optgroup>
          {/if}
          <optgroup label={t('storage.place_new')}>
            {#if !hasLoose}<option value="">{t('storage.without_box')}</option>{/if}
            {#each boxes as b (b.id)}<option value={`k:${b.id}`}>{b.bezeichnung}</option>{/each}
          </optgroup>
        </select>
      </label>
    {:else if mode === 'move'}
      <label class="field">{t('storage.target_box')}
        <select bind:value={boxId} required={mode === 'move'}>
          <option value={null}>{t('storage.without_box')}</option>
          {#each boxes as b}<option value={b.id}>{b.bezeichnung}</option>{/each}
        </select>
      </label>
    {/if}
    {#if mode === 'move' || (variantMode && target.startsWith('k:'))}
      <label class="field">{t('storage.compartment')}<input type="text" bind:value={compartment} /></label>
    {/if}
    {#if mode !== 'move'}
      <label class="field">{t('storage.reason')}<input type="text" bind:value={reason} /></label>
    {/if}
    {#if error}<p class="error" role="alert">{error}</p>{/if}
  </form>
  {#snippet actions()}
    <button class="btn" type="button" onclick={() => (open = false)}>{t('common.cancel')}</button>
    <button class="btn primary" type="submit" form={formId} disabled={busy}>{title}</button>
  {/snippet}
</Modal>

<style>
  .form { display: grid; gap: var(--s3); }
  .error { margin: 0; padding: var(--s2) var(--s3); border-left: 3px solid var(--red); color: var(--red); background: rgba(23, 32, 30, 0.04); border-radius: var(--r-s); }
  .big { height: 48px; font-size: 1.5rem; font-family: var(--mono); }
</style>
