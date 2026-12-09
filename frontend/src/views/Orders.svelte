<!-- SPDX-FileCopyrightText: 2026 ElageR contributors -->
<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script>
  import { partClick } from '../lib/partpopup.svelte.js';
  import { api, qs } from '../lib/api.js';
  import { t, codeText } from '../lib/i18n.svelte.js';
  import { qty, money, date, pic, parseQty } from '../lib/format.js';
  import { fail, toast } from '../lib/toast.svelte.js';
  import { lookups, loadLookups } from '../lib/lookups.svelte.js';
  import FormDialog from '../components/FormDialog.svelte';
  import Photo from '../components/Photo.svelte';
  import Modal from '../components/Modal.svelte';

  let archive = $state(false);
  let q = $state('');
  let rows = $state([]);
  let editOpen = $state(false);
  let editValues = $state({});
  let recvOpen = $state(false);
  let recv = $state(null);
  let recvQty = $state('');
  let recvBox = $state(null);
  let timer;

  async function load() {
    try { rows = await api.get(`/orders${qs({ archiv: archive, q })}`); } catch (e) { fail(e); }
  }
  $effect(() => { archive; load(); });
  $effect(() => { if (!lookups.boxes.length) loadLookups().catch(() => {}); });
  function onQ() { clearTimeout(timer); timer = setTimeout(load, 200); }

  // Which supplier the line is ordered from (UseLief12 = 2 → supplier 2).
  const sup = (o) => (o.uselief12 === 2
    ? { name: o.lieferant2, nr: o.lief2_bestellnr, vpe: o.lief2_mengevpe, ep: o.lief2_epreis, rab: o.lief2_rabatt }
    : { name: o.lieferant1, nr: o.lief1_bestellnr, vpe: o.lief1_mengevpe, ep: o.lief1_epreis, rab: o.lief1_rabatt });
  const total = (o) => {
    const s = sup(o);
    return s.ep == null ? null : (o.menge ?? 0) * s.ep * (1 - (s.rab ?? 0) / 100);
  };

  const groups = $derived.by(() => {
    const m = new Map();
    for (const o of rows) {
      const k = sup(o).name || '—';
      if (!m.has(k)) m.set(k, []);
      m.get(k).push(o);
    }
    return [...m.entries()].map(([name, list]) => ({ name, list, sum: list.reduce((s, o) => s + (total(o) ?? 0), 0) }));
  });
  const sumAll = $derived(groups.reduce((s, g) => s + g.sum, 0));

  const statusOpts = Array.from({ length: 7 }, (_, i) => ({ value: i, label: codeText('bestell_status', i) }));
  const canReceive = (o) => o.bauteilvariante_id && [0, 1, 2, 5].includes(o.status);
  const statusClass = (s) => ({ 0: '', 1: 'copper', 2: 'ok', 3: 'ok', 4: '', 5: 'warn', 6: 'bad' })[s] ?? '';

  async function setStatus(o, s) {
    try { await api.post(`/orders/${o.id}/status`, { status: Number(s) }); toast(t('common.saved')); load(); } catch (e) { fail(e); load(); }
  }
  async function setArchive(o, a) {
    try { await api.post(`/orders/${o.id}/archive`, { archiv: a }); toast(t('common.saved')); load(); } catch (e) { fail(e); }
  }
  async function del(o) {
    if (!confirm(t('common.confirm_delete', { name: o.bezeichnung || o.bauteil }))) return;
    try { await api.del(`/orders/${o.id}`); toast(t('common.deleted')); load(); } catch (e) { fail(e); }
  }
  function edit(o) { editValues = { ...o }; editOpen = true; }
  const editFields = $derived([
    { key: 'bezeichnung', label: t('orders.item'), wide: true },
    { key: 'menge', label: t('orders.packs'), type: 'number' },
    { key: 'auftrag', label: t('orders.order_no') },
    { key: 'lief1_bestellnr', label: `${t('supplier.order_no')} 1` },
    { key: 'lief2_bestellnr', label: `${t('supplier.order_no')} 2` },
    { key: 'uselief12', label: t('orders.supplier'), type: 'select', numeric: true, required: true, options: [{ value: 1, label: editValues.lieferant1 ?? '1' }, { value: 2, label: editValues.lieferant2 ?? '2' }] },
    { key: 'bemerkung', label: t('common.note'), type: 'textarea' },
  ]);
  async function saveEdit(v) {
    try { await api.put(`/orders/${editValues.id}`, v); toast(t('common.saved')); load(); } catch (e) { fail(e); throw e; }
  }

  function openReceive(o) {
    recv = o;
    recvQty = Math.max((o.menge ?? 0) - (o.lager_mengevpesum ?? 0), 0);
    recvBox = null;
    recvOpen = true;
  }
  async function doReceive(e) {
    e.preventDefault();
    try {
      // an unreadable quantity must not book the whole rest (no menge = rest)
      const menge = parseQty(recvQty);
      if (menge == null) throw new Error(t('kanban.bad_qty'));
      const r = await api.post(`/orders/${recv.id}/receive`, {
        menge,
        kiste_id: recvBox ? Number(recvBox) : null,
      });
      toast(t('orders.received_msg', { n: qty(r.stueck) }));
      recvOpen = false;
      load();
    } catch (err) { fail(err); }
  }
</script>

<div class="page">
  <header class="head">
    <h1>{t('orders.title')}</h1>
    <div class="seg" role="tablist">
      <button role="tab" aria-selected={!archive} class:on={!archive} onclick={() => (archive = false)}>{t('orders.current')}</button>
      <button role="tab" aria-selected={archive} class:on={archive} onclick={() => (archive = true)}>{t('orders.archive')}</button>
    </div>
    <input type="search" class="grow" bind:value={q} oninput={onQ} placeholder={t('common.filter')} aria-label={t('common.filter')} />
    {#if !archive && rows.length}<p class="sum">{t('orders.sum_open')} <strong class="mono">{money(sumAll)}</strong></p>{/if}
  </header>

  {#if rows.length}
    {#each groups as g (g.name)}
      <section class="panel">
        <header class="ghead"><h2>{g.name}</h2><span class="muted">{g.list.length}</span><span class="grow"></span><span class="mono">{money(g.sum)}</span></header>
        <table class="data">
          <thead><tr>
            <th>{t('orders.item')}</th><th>{t('supplier.order_no')}</th><th class="num">{t('orders.packs')}</th><th class="num">{t('supplier.pack')}</th>
            <th class="num">{t('common.price')}</th><th class="num">{t('orders.total')}</th><th>{t('common.status')}</th><th></th>
          </tr></thead>
          <tbody>
            {#each g.list as o (o.id)}
              {@const s = sup(o)}
              <tr>
                <td class="withpic"><Photo id={pic(o)} alt={o.bauteil ?? o.bezeichnung} /><div>
                  {#if o.bauteil_id}<a href={`#/parts/${o.bauteil_id}`} onclick={partClick(o.bauteil_id, load)}><strong>{o.bauteil ?? o.bezeichnung}</strong></a>{:else}<strong>{o.bezeichnung}</strong>{/if}
                  <span class="muted">{o.variante ?? ''} {o.gehause ?? ''}</span>
                  {#if o.projekt}<div class="small muted">{t('projects.title')}: {o.projekt}</div>{/if}
                  {#if o.auftrag}<div class="small mono muted">{o.auftrag}</div>{/if}
                </div></td>
                <td class="mono">{s.nr ?? ''}</td>
                <td class="num mono">{qty(o.menge)}{#if o.lager_mengevpesum > 0}<div class="small muted">{t('orders.received')}: {qty(o.lager_mengevpesum)}</div>{/if}</td>
                <td class="num mono">{qty(s.vpe)}</td>
                <td class="num mono">{money(s.ep)}</td>
                <td class="num mono">{money(total(o))}</td>
                <td>
                  <select class="status {statusClass(o.status)}" value={o.status} onchange={(e) => setStatus(o, e.currentTarget.value)} aria-label={t('orders.set_status')}>
                    {#each statusOpts as so}<option value={so.value}>{so.label}</option>{/each}
                  </select>
                  {#if o.sdatum}<div class="small muted">{date(o.sdatum)}</div>{/if}
                </td>
                <td class="num rowbtns">
                  {#if !archive && canReceive(o)}<button class="btn small primary" onclick={() => openReceive(o)}>{t('orders.receive')}</button>{/if}
                  <button class="btn small quiet" onclick={() => edit(o)}>{t('common.edit')}</button>
                  <button class="btn small quiet" onclick={() => setArchive(o, !archive)}>{archive ? t('orders.unarchive') : t('orders.archive_it')}</button>
                  <button class="btn small quiet danger" onclick={() => del(o)} aria-label={t('common.delete')}>✕</button>
                </td>
              </tr>
            {/each}
          </tbody>
        </table>
      </section>
    {/each}
  {:else}
    <p class="empty">{t('orders.empty')}</p>
  {/if}
</div>

<FormDialog bind:open={editOpen} title={t('common.edit')} fields={editFields} values={editValues} onsave={saveEdit} />

<Modal bind:open={recvOpen} title={t('orders.receive')} width={420}>
  {#if recv}
    <form id="recv-form" class="form" onsubmit={doReceive}>
      <p class="muted">{recv.bauteil ?? recv.bezeichnung} {recv.variante ?? ''} · {sup(recv).name ?? ''}</p>
      <label class="field">{t('orders.packs')} ({t('supplier.pack')} {qty(sup(recv).vpe || 1)})
        <input class="big" type="text" inputmode="decimal" bind:value={recvQty} required />
      </label>
      <p class="small muted">= {qty(Number(String(recvQty).replace(',', '.')) * (sup(recv).vpe || 1))} {t('storage.pieces')}</p>
      <label class="field">{t('storage.box')}
        <select bind:value={recvBox}>
          <option value={null}>{recv.kiste ?? t('orders.box_auto')}</option>
          {#each lookups.boxes as b}<option value={b.id}>{b.bezeichnung}</option>{/each}
        </select>
      </label>
    </form>
  {/if}
  {#snippet actions()}
    <button class="btn" type="button" onclick={() => (recvOpen = false)}>{t('common.cancel')}</button>
    <button class="btn primary" type="submit" form="recv-form">{t('orders.receive')}</button>
  {/snippet}
</Modal>

<style>
  .page { padding: var(--s5); display: grid; gap: var(--s4); max-width: 1400px; align-content: start; }
  .head { display: flex; gap: var(--s4); align-items: center; flex-wrap: wrap; }
  .seg { display: inline-flex; border: 1px solid var(--line-2); border-radius: var(--r-s); overflow: hidden; }
  .seg button { border: 0; background: var(--silk); padding: 6px var(--s4); cursor: pointer; }
  .seg button.on { background: var(--ink); color: #fff; font-weight: 700; }
  .sum strong { font-size: 1.15rem; }
  .panel { padding: var(--s3) var(--s4) var(--s4); overflow: auto; }
  .ghead { display: flex; gap: var(--s3); align-items: baseline; padding-bottom: var(--s2); }
  .rowbtns { white-space: nowrap; }
  .withpic { display: flex; gap: var(--s2); align-items: flex-start; }
  select.status { height: 28px; font-size: 0.88rem; }
  select.status.copper { border-color: var(--copper); }
  select.status.ok { border-color: var(--green); }
  select.status.warn { border-color: var(--amber); background: var(--amber-tint); }
  select.status.bad { border-color: var(--red); color: var(--red); }
  .form { display: grid; gap: var(--s3); }
  .big { height: 48px; font-size: 1.5rem; font-family: var(--mono); }
</style>
