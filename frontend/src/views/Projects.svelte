<script>
  import { api, qs } from '../lib/api.js';
  import { t } from '../lib/i18n.svelte.js';
  import { qty, date, pic } from '../lib/format.js';
  import { route, go } from '../lib/router.svelte.js';
  import { fail, toast } from '../lib/toast.svelte.js';
  import { lookups, loadLookups, opts } from '../lib/lookups.svelte.js';
  import FormDialog from '../components/FormDialog.svelte';
  import Photo from '../components/Photo.svelte';
  import Modal from '../components/Modal.svelte';
  import BomImport from '../components/BomImport.svelte';

  let list = $state([]);
  let q = $state('');
  let d = $state(null);
  let boards = $state(1);
  let avail = $state(null);
  let useRelated = $state(false);
  let busy = $state(false);
  let projOpen = $state(false);
  let projValues = $state({});
  let projId = $state(null);
  let posOpen = $state(false);
  let posValues = $state({});
  let posId = $state(null);
  let importOpen = $state(false);
  let timer;

  const sel = $derived(route.id ? Number(route.id) : null);

  async function loadList() {
    try { list = await api.get(`/projects${qs({ q })}`); } catch (e) { fail(e); }
  }
  async function loadDetail() {
    avail = null;
    if (!sel) { d = null; return; }
    try { d = await api.get(`/projects/${sel}`); } catch (e) { fail(e); }
  }
  $effect(() => { loadList(); if (!lookups.addresses.length) loadLookups().catch(() => {}); });
  $effect(() => { sel; loadDetail(); });
  function onQ() { clearTimeout(timer); timer = setTimeout(loadList, 200); }
  const refresh = () => { loadList(); loadDetail(); };

  async function check() {
    try { avail = await api.get(`/projects/${sel}/availability${qs({ quantity: boards })}`); } catch (e) { fail(e); }
  }
  async function produce() {
    if (!confirm(t('projects.produce_confirm', { n: boards }))) return;
    busy = true;
    try {
      const r = await api.post(`/projects/${sel}/produce`, { quantity: Number(boards), use_related: useRelated });
      toast(t('projects.produced', { n: qty(r.quantity) }));
      refresh();
    } catch (e) { fail(e); } finally { busy = false; }
  }
  async function orderMissing() {
    busy = true;
    try {
      const r = await api.post(`/projects/${sel}/order-missing`, { quantity: Number(boards) });
      toast(t('projects.ordered_missing', { n: Array.isArray(r.created) ? r.created.length : r.created }));
      check();
    } catch (e) { fail(e); } finally { busy = false; }
  }

  const projFields = $derived([
    { key: 'bezeichnung', label: t('common.name'), required: true, wide: true },
    { key: 'adr_id', label: t('projects.customer'), type: 'select', options: opts(lookups.addresses), numeric: true },
    { key: 'termin', label: t('projects.due') },
    { key: 'auftrag', label: t('orders.order_no') },
    { key: 'beschreibung', label: t('common.description'), type: 'textarea' },
  ]);
  function newProject() { projId = null; projValues = {}; projOpen = true; }
  function editProject() { projId = sel; projValues = { ...d.projekt }; projOpen = true; }
  async function saveProject(v) {
    try {
      if (projId) await api.put(`/projects/${projId}`, v);
      else { const r = await api.post('/projects', v); go('projects', r.id); }
      toast(t('common.saved')); refresh();
    } catch (e) { fail(e); throw e; }
  }

  const posFields = $derived([
    { key: 'symbol', label: t('projects.designator') },
    { key: 'menge', label: t('common.quantity'), type: 'number' },
    { key: 'wert', label: t('projects.value') },
    { key: 'gehause', label: t('projects.package') },
    { key: 'bezeichnung', label: t('common.name'), wide: true },
    { key: 'artikelnr', label: t('variant.article_no') },
    { key: 'bemerkung', label: t('common.note'), type: 'textarea' },
  ]);
  function newPos() { posId = null; posValues = { menge: 1 }; posOpen = true; }
  function editPos(p) { posId = p.id; posValues = { ...p }; posOpen = true; }
  async function savePos(v) {
    try {
      if (posId) await api.put(`/positions/${posId}`, v);
      else await api.post('/positions', { ...v, projekt_id: sel });
      toast(t('common.saved')); loadDetail();
    } catch (e) { fail(e); throw e; }
  }
  async function deletePos(p) {
    if (!confirm(t('common.confirm_delete', { name: p.symbol || p.bezeichnung || `#${p.id}` }))) return;
    try { await api.del(`/positions/${p.id}`); toast(t('common.deleted')); loadDetail(); } catch (e) { fail(e); }
  }
  const short = $derived(avail ? avail.lines.filter((l) => l.missing > 0).length : 0);
</script>

<div class="layout" class:has-detail={sel}>
  <aside class="list">
    <div class="tools">
      <input type="search" class="grow" bind:value={q} oninput={onQ} placeholder={t('common.filter')} aria-label={t('common.filter')} />
      <button class="btn" onclick={newProject}>{t('projects.new')}</button>
    </div>
    <div class="scroll">
      {#each list as p (p.id)}
        <button class="prow" class:sel={p.id === sel} onclick={() => go('projects', p.id)}>
          <strong>{p.bezeichnung}</strong>
          <span class="muted small">{p.kunde ?? ''}{#if p.termin} · {date(p.termin)}{/if}</span>
          <span class="muted small">{p.positionen} {t('projects.positions')}</span>
        </button>
      {:else}
        <p class="empty">{t('projects.empty')}</p>
      {/each}
    </div>
  </aside>

  <section class="detail scroll">
    {#if !sel}
      <p class="empty">{t('projects.select')}</p>
    {:else if d}
      <header class="head">
        <div class="grow">
          {#if d.projekt.kunde}<p class="muted small">{d.projekt.kunde}</p>{/if}
          <h1>{d.projekt.bezeichnung}</h1>
          {#if d.projekt.beschreibung}<p class="desc">{d.projekt.beschreibung}</p>{/if}
        </div>
        <button class="btn" onclick={editProject}>{t('common.edit')}</button>
      </header>

      <section class="panel check">
        <div class="row wrap">
          <label class="row">{t('projects.boards')} <input type="number" min="1" step="1" bind:value={boards} style="width: 90px" /></label>
          <button class="btn primary" onclick={check}>{t('projects.check')}</button>
          {#if avail}
            <span class="grow"></span>
            <label class="row small"><input type="checkbox" bind:checked={useRelated} />{t('projects.use_related')}</label>
            <button class="btn" onclick={produce} disabled={busy || (!avail.complete && !useRelated)}>{t('projects.produce')}</button>
            <button class="btn" onclick={orderMissing} disabled={busy || avail.complete}>{t('projects.order_missing')}</button>
          {/if}
        </div>
        {#if avail}
          <p class="verdict" class:ok={avail.complete} class:bad={!avail.complete}>
            {avail.complete ? t('projects.complete', { n: qty(avail.quantity) }) : t('projects.incomplete', { n: short, q: qty(avail.quantity) })}
            {#if avail.unlinked.length}<span class="muted"> {t('projects.unlinked', { n: avail.unlinked.length })}</span>{/if}
          </p>
          {#if short}
            <table class="data">
              <thead><tr><th>{t('parts.title')}</th><th>{t('projects.designator')}</th><th class="num">{t('projects.need')}</th><th class="num">{t('projects.available')}</th><th class="num">{t('projects.related')}</th><th class="num">{t('projects.missing')}</th></tr></thead>
              <tbody>
                {#each avail.lines.filter((l) => l.missing > 0) as l}
                  <tr>
                    <td>{#if l.bauteil_id}<a href={`#/parts/${l.bauteil_id}`}>{l.bezeichnung}</a>{:else}{l.bezeichnung}{/if}</td>
                    <td class="mono small">{l.designators.join(', ')}</td>
                    <td class="num mono">{qty(l.need)}</td>
                    <td class="num mono">{qty(l.available)}</td>
                    <td class="num mono">{l.related_allowed ? qty(l.related_available) : '–'}</td>
                    <td class="num mono miss">{qty(l.missing)}</td>
                  </tr>
                {/each}
              </tbody>
            </table>
          {/if}
        {/if}
      </section>

      <div class="row">
        <h2 class="grow">{t('projects.bom')} <span class="muted small">{d.positionen.length}</span></h2>
        <button class="btn" onclick={() => (importOpen = true)}>{t('projects.import_bom')}</button>
        <button class="btn" onclick={newPos}>{t('projects.new_position')}</button>
      </div>
      {#if d.positionen.length}
        <table class="data">
          <thead><tr><th>{t('projects.designator')}</th><th>{t('projects.value')}</th><th>{t('projects.package')}</th><th>{t('projects.part')}</th><th class="num">{t('common.quantity')}</th><th class="num">{t('projects.available')}</th><th></th></tr></thead>
          <tbody>
            {#each d.positionen as p (p.id)}
              <tr class:unlinked={!p.bauteilvariante_id}>
                <td class="mono">{p.symbol ?? ''}</td>
                <td>{p.wert ?? p.bezeichnung ?? ''}</td>
                <td class="muted">{p.gehause ?? ''}</td>
                <td class="withpic"><Photo id={pic(p)} alt={p.bauteil ?? p.wert} />{#if p.bauteil_id}<a href={`#/parts/${p.bauteil_id}`}>{p.bauteil}</a> <span class="muted">{p.variante ?? ''} {p.v_gehause ?? ''}</span>{:else}<span class="muted">—</span>{/if}</td>
                <td class="num mono">{qty(p.menge)}</td>
                <td class="num mono" class:miss={p.bauteilvariante_id && (p.verfuegbar ?? 0) < (p.menge ?? 0) * boards}>{p.bauteilvariante_id ? qty(p.verfuegbar) : ''}</td>
                <td class="num rowbtns">
                  <button class="btn small quiet" onclick={() => editPos(p)}>{t('common.edit')}</button>
                  <button class="btn small quiet danger" onclick={() => deletePos(p)} aria-label={t('common.delete')}>✕</button>
                </td>
              </tr>
            {/each}
          </tbody>
        </table>
      {:else}
        <p class="empty">{t('projects.no_positions')}</p>
      {/if}
    {/if}
  </section>
</div>

<FormDialog bind:open={projOpen} title={projId ? t('common.edit') : t('projects.new')} fields={projFields} values={projValues} onsave={saveProject} />
<FormDialog bind:open={posOpen} title={posId ? t('common.edit') : t('projects.new_position')} fields={posFields} values={posValues} onsave={savePos} />
<BomImport bind:open={importOpen} projectId={sel} ondone={loadDetail} />

<style>
  .layout { display: grid; grid-template-columns: 300px 1fr; height: 100%; min-height: 0; }
  .list { display: grid; grid-template-rows: auto 1fr; min-height: 0; border-right: 1px solid var(--line); background: var(--silk); }
  .tools { display: flex; gap: var(--s2); padding: var(--s3); border-bottom: 1px solid var(--line); }
  .prow { display: grid; width: 100%; text-align: left; border: 0; background: none; padding: var(--s2) var(--s3); cursor: pointer; border-left: 3px solid transparent; border-bottom: 1px solid var(--line); }
  .prow:hover { background: #eef2f0; }
  .prow.sel { background: var(--copper-tint); border-left-color: var(--copper); }
  .detail { padding: var(--s5); display: grid; gap: var(--s4); align-content: start; }
  .head { display: flex; gap: var(--s3); align-items: flex-start; }
  .desc { color: var(--ink-2); white-space: pre-line; max-width: 70ch; }
  .check { padding: var(--s4); display: grid; gap: var(--s3); }
  .wrap { flex-wrap: wrap; gap: var(--s3); }
  .verdict { padding: var(--s2) var(--s3); border-left: 4px solid; border-radius: var(--r-s); }
  .verdict.ok { border-color: var(--green); background: var(--green-tint); }
  .verdict.bad { border-color: var(--red); background: var(--red-tint); }
  .miss { color: var(--red); font-weight: 700; }
  tr.unlinked td { color: var(--ink-3); }
  .rowbtns { white-space: nowrap; }
  .withpic { display: flex; gap: var(--s2); align-items: center; }
  @media (max-width: 900px) {
    .layout { grid-template-columns: 1fr; }
    .layout.has-detail .list { display: none; }
    .layout:not(.has-detail) .detail { display: none; }
  }
</style>
