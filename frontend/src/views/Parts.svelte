<!-- SPDX-FileCopyrightText: 2026 ElageR contributors -->
<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script>
  import { api, qs } from '../lib/api.js';
  import { t } from '../lib/i18n.svelte.js';
  import { qty } from '../lib/format.js';
  import { route, go } from '../lib/router.svelte.js';
  import { fail, toast } from '../lib/toast.svelte.js';
  import { lookups, loadLookups } from '../lib/lookups.svelte.js';
  import TypeTree from '../components/TypeTree.svelte';
  import Photo from '../components/Photo.svelte';
  import PartDetail from './PartDetail.svelte';
  import FormDialog from '../components/FormDialog.svelte';

  let tree = $state([]);
  let typ = $state(null);
  let q = $state('');
  let inStock = $state(false);
  let belowMin = $state(false);
  let page = $state({ total: 0, rows: [] });
  let newOpen = $state(false);
  let timer;

  const selected = $derived(route.id ? Number(route.id) : null);

  // the part opens as a full-screen popup over the list (native <dialog>: Esc, focus trap);
  // closing goes back to #/parts, so the browser's back button closes it as well
  let dlg = $state();
  $effect(() => {
    if (!dlg) return;
    if (selected && !dlg.open) dlg.showModal();
    if (!selected && dlg.open) dlg.close();
  });
  function closePart() { if (selected) go('parts'); }

  $effect(() => {
    loadLookups().then((tr) => (tree = tr)).catch(fail);
  });

  async function load() {
    try {
      page = await api.get(`/parts${qs({ typ, q, nur_bestand: inStock, unter_min: belowMin, limit: 500 })}`);
    } catch (e) { fail(e); }
  }
  $effect(() => {
    // re-run when filters change
    typ; inStock; belowMin;
    load();
  });
  function onQ() { clearTimeout(timer); timer = setTimeout(load, 200); }

  async function createPart(v) {
    try {
      const r = await api.post('/parts', v);
      toast(t('parts.created'));
      await load();
      go('parts', r.id);
    } catch (e) { fail(e); throw e; }
  }
</script>

<div class="layout">
  <aside class="types scroll">
    <button class="all" class:sel={typ === null} onclick={() => (typ = null)}>{t('parts.all_types')}</button>
    <TypeTree nodes={tree} selected={typ} onselect={(id) => (typ = id)} />
  </aside>

  <section class="list">
    <div class="tools">
      <input type="search" class="grow" bind:value={q} oninput={onQ} placeholder={t('common.filter')} aria-label={t('common.filter')} />
      <label class="row small"><input type="checkbox" bind:checked={inStock} />{t('parts.in_stock_only')}</label>
      <label class="row small"><input type="checkbox" bind:checked={belowMin} />{t('parts.below_min_only')}</label>
      <button class="btn primary" onclick={() => (newOpen = true)}>{t('parts.new')}</button>
    </div>
    <div class="scroll">
      {#if page.rows.length}
        <table class="data">
          <thead><tr><th>{t('common.name')}</th><th>{t('parts.type')}</th><th class="num">{t('parts.variants_n')}</th><th class="num">{t('parts.stock')}</th></tr></thead>
          <tbody>
            {#each page.rows as p (p.id)}
              <tr class="click" class:sel={p.id === selected} onclick={() => go('parts', p.id)}>
                <td><div class="namecell"><Photo id={p.foto_id} alt={p.bezeichnung} /><div class="grow"><strong>{p.bezeichnung}</strong>{#if p.unter_min > 0} <span class="chip warn">min</span>{/if}
                  {#if p.info}<div class="small muted clip">{p.info}</div>{/if}</div></div></td>
                <td class="muted">{p.typ ?? ''}</td>
                <td class="num">{p.varianten}</td>
                <td class="num mono" class:zero={!p.menge}>{qty(p.menge)}</td>
              </tr>
            {/each}
          </tbody>
        </table>
      {:else}
        <p class="empty">{t('parts.empty')}</p>
      {/if}
    </div>
    <footer class="muted small">{t('parts.count', { n: qty(page.total) })}</footer>
  </section>

</div>

<dialog class="partpop" bind:this={dlg} onclose={closePart} aria-label={t('parts.title')}>
  <div class="pophead">
    <button type="button" class="btn quiet" onclick={closePart} aria-label={t('common.close')} title={t('common.close')}>✕</button>
  </div>
  <div class="popbody scroll">
    {#if selected}
      {#key selected}<PartDetail id={selected} onchange={load} />{/key}
    {/if}
  </div>
</dialog>

<FormDialog
  bind:open={newOpen}
  title={t('parts.new')}
  values={{ tree_typ_id: typ }}
  fields={[
    { key: 'bezeichnung', label: t('common.name'), required: true, wide: true },
    { key: 'tree_typ_id', label: t('parts.type'), type: 'select', options: lookups.types, numeric: true, required: true, always: true, wide: true },
    { key: 'beschreibung', label: t('common.description'), type: 'textarea' },
    { key: 'handbuch', label: t('common.datasheet'), type: 'file', wide: true },
  ]}
  onsave={createPart}
/>

<style>
  .layout { display: grid; grid-template-columns: 240px minmax(360px, 1fr); height: 100%; min-height: 0; }
  .types { padding: var(--s3) var(--s2); border-right: 1px solid var(--line); background: var(--silk); }
  .all { width: 100%; text-align: left; border: 0; background: none; padding: 4px var(--s2) 4px 22px; border-radius: var(--r-s); cursor: pointer; }
  .all.sel { background: var(--copper-tint); font-weight: 700; }
  .list { display: grid; grid-template-rows: auto 1fr auto; min-height: 0; background: var(--silk); }
  .tools { display: flex; gap: var(--s3); align-items: center; padding: var(--s3); border-bottom: 1px solid var(--line); flex-wrap: wrap; }
  .list footer { padding: var(--s2) var(--s3); border-top: 1px solid var(--line); }
  .zero { color: var(--ink-3); }
  .namecell { display: flex; gap: var(--s2); align-items: flex-start; min-height: 28px; }
  .clip { max-width: 60ch; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .partpop {
    width: 100vw; height: 100dvh; max-width: none; max-height: none; margin: 0; padding: 0; border: 0;
    background: var(--bench); color: var(--ink);
  }
  .partpop[open] { display: grid; grid-template-rows: auto 1fr; }
  .partpop::backdrop { background: rgba(11, 61, 54, 0.35); }
  .pophead { display: flex; justify-content: flex-end; padding: var(--s2) var(--s3); border-bottom: 1px solid var(--line); background: var(--silk); }
  .popbody { min-height: 0; overflow: auto; }
  .popbody > :global(*) { max-width: 1400px; margin-inline: auto; }
  @media (max-width: 900px) {
    .layout { grid-template-columns: 1fr; }
    .types { display: none; }
  }
</style>
