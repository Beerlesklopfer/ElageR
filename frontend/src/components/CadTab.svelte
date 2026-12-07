<!-- SPDX-FileCopyrightText: 2026 ElageR contributors -->
<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<!-- ECAD data per variant, grouped by CAD program. EleLa keeps the symbol at
     the variant (Library + LibraryRef) and the footprints at the variant's
     package (gehause.LibraryRef, {"F1": "Lib:Fp", …}); 3D models come from
     the footprint files. -->
<script>
  import { api } from '../lib/api.js';
  import { t } from '../lib/i18n.svelte.js';
  import { fail, toast } from '../lib/toast.svelte.js';

  let { partId, variants = [], onchange } = $props();
  let cad = $state(null);
  // edit state per variant id: { symbol: 'Lib:Name', footprints: ['Lib:Fp', …] }
  let edit = $state({});
  let saving = $state(null);

  async function load() {
    try {
      cad = await api.get(`/parts/${partId}/cad`);
      edit = Object.fromEntries(cad.variants.map((v) => [v.variant_id, initial(v)]));
    } catch (e) { fail(e); }
  }
  $effect(() => { partId; load(); });

  function initial(v) {
    return { symbol: v.symbol?.reference ?? '', footprints: v.footprints.map((f) => f.reference) };
  }
  const clean = (list) => list.map((s) => s.trim()).filter(Boolean);
  const same = (a, b) => a.length === b.length && a.every((x, i) => x === b[i]);
  function dirtySymbol(v) { return (edit[v.variant_id]?.symbol ?? '').trim() !== (v.symbol?.reference ?? ''); }
  function dirtyFootprints(v) { return !same(clean(edit[v.variant_id]?.footprints ?? []), v.footprints.map((f) => f.reference)); }

  const label = (v) => {
    const x = variants.find((y) => y.id === v.variant_id);
    return [x?.bezeichnung, v.gehause, x?.artikelnr].filter(Boolean).join(' · ') || `#${v.variant_id}`;
  };
  // the same package may serve several variants of this part
  const sharing = (v) => cad.variants.filter((w) => w.gehause_id && w.gehause_id === v.gehause_id).length;

  async function save(v) {
    const e = edit[v.variant_id];
    saving = v.variant_id;
    try {
      if (dirtySymbol(v)) {
        const s = e.symbol.trim();
        const i = s.indexOf(':');
        const library = i >= 0 ? s.slice(0, i).trim() : '';
        const libraryref = i >= 0 ? s.slice(i + 1).trim() : s;
        await api.put(`/variants/${v.variant_id}`, { library: library || null, libraryref: libraryref || null });
      }
      if (dirtyFootprints(v) && v.gehause_id) {
        const list = clean(e.footprints);
        const obj = Object.fromEntries(list.map((f, i) => [`F${i + 1}`, f]));
        await api.put(`/t/gehause/${v.gehause_id}`, { libraryref: list.length ? obj : null });
      }
      toast(t('common.saved'));
      await load();
      onchange?.();
    } catch (err) { fail(err); } finally { saving = null; }
  }

  function libStatus(item) {
    if (!cad?.resolved) return { cls: '', text: t('cad.unchecked') };
    if (!item.library) return { cls: 'warn', text: t('cad.no_library') };
    if (!item.library_known) return { cls: 'bad', text: t('cad.library_unknown') };
    return item.found ? { cls: 'ok', text: t('cad.found') } : { cls: 'bad', text: t('cad.missing') };
  }
</script>

{#if !cad}
  <p class="muted">…</p>
{:else if !cad.variants.length}
  <p class="empty">{t('part.no_variants')}</p>
{:else}
  {#if !cad.resolved}
    <p class="muted small">{cad.kicad_config === null ? t('cad.no_kicad') : t('cad.unchecked_hint')}</p>
  {/if}
  {#each cad.variants as v (v.variant_id)}
    {@const e = edit[v.variant_id]}
    <section class="variant">
      <h3>{label(v)}</h3>
      <div class="app">
        <h4>KiCad</h4>
        <div class="grid">
          <label for="sym-{v.variant_id}">{t('cad.symbol')}</label>
          <div class="field">
            <input id="sym-{v.variant_id}" class="mono" placeholder="Library:Symbol" bind:value={e.symbol} />
            {#if v.symbol && !dirtySymbol(v)}
              {@const st = libStatus(v.symbol)}
              <span class="chip {st.cls}">{st.text}</span>
              {#if v.symbol.file}<div class="path mono small muted">{v.symbol.file}</div>{/if}
            {/if}
          </div>

          <span class="lbl">{t('cad.footprints')}</span>
          <div class="field">
            {#if !v.gehause_id}
              <p class="muted small">{t('cad.no_package')}</p>
            {:else}
              <p class="muted small">
                {t('cad.at_package', { name: v.gehause ?? `#${v.gehause_id}` })}{#if sharing(v) > 1} {t('cad.shared', { n: sharing(v) })}{/if}
              </p>
              {#each e.footprints as _, i}
                {@const f = !dirtyFootprints(v) ? v.footprints[i] : null}
                <div class="fp">
                  <div class="row">
                    <span class="slot mono">F{i + 1}</span>
                    <input class="mono" placeholder="Library:Footprint" bind:value={e.footprints[i]} aria-label="{t('cad.footprint')} F{i + 1}" />
                    {#if f}{@const st = libStatus(f)}<span class="chip {st.cls}">{st.text}</span>{/if}
                    <button class="btn small quiet danger" onclick={() => e.footprints.splice(i, 1)} aria-label={t('common.delete')}>✕</button>
                  </div>
                  {#if f?.file}<div class="path mono small muted">{f.file}</div>{/if}
                  {#if f?.found}
                    <div class="models">
                      <span class="small">{t('cad.models')}</span>
                      {#if !f.models.length}
                        <span class="chip warn">{t('cad.no_model')}</span>
                      {:else}
                        <ul>
                          {#each f.models as m}
                            <li>
                              <span class="chip {m.found ? 'ok' : 'bad'}">{m.found ? t('cad.found') : m.file ? t('cad.missing') : t('cad.unresolved')}</span>
                              <span class="mono small" title={m.file ?? ''}>{m.path}</span>
                            </li>
                          {/each}
                        </ul>
                      {/if}
                    </div>
                  {/if}
                </div>
              {/each}
              <div><button class="btn small" onclick={() => e.footprints.push('')}>{t('cad.add_footprint')}</button></div>
            {/if}
          </div>
        </div>
        {#if dirtySymbol(v) || dirtyFootprints(v)}
          <div class="actions">
            <button class="btn primary" disabled={saving === v.variant_id} onclick={() => save(v)}>{t('common.save')}</button>
            <button class="btn quiet" onclick={() => (edit[v.variant_id] = initial(v))}>{t('common.discard')}</button>
          </div>
        {/if}
      </div>
    </section>
  {/each}
{/if}

<style>
  .variant { display: grid; gap: var(--s2); padding: var(--s3) 0; border-bottom: 1px solid var(--line); }
  .variant:last-child { border-bottom: 0; }
  h3 { margin: 0; font-size: 1.05rem; }
  h4 { margin: 0 0 var(--s2); font-size: 0.95rem; color: var(--ink-2); }
  .app { padding-left: var(--s3); border-left: 3px solid var(--line-2); }
  .grid { display: grid; grid-template-columns: max-content minmax(0, 1fr); gap: var(--s2) var(--s4); align-items: start; }
  .grid > label, .lbl { padding-top: 6px; color: var(--ink-2); }
  .field { display: grid; gap: 4px; justify-items: start; }
  .field > input { width: min(100%, 64ch); }
  .fp { display: grid; gap: 2px; width: 100%; }
  .row { display: flex; gap: var(--s2); align-items: center; flex-wrap: wrap; }
  .row input { width: min(100%, 64ch); flex: 1 1 auto; }
  .slot { color: var(--ink-3); width: 2.2em; }
  .path { word-break: break-all; padding-left: 2.2em; }
  .field > .path { padding-left: 0; }
  .models { display: grid; gap: 2px; padding-left: 2.2em; }
  .models ul { margin: 0; padding: 0; list-style: none; display: grid; gap: 2px; }
  .models li { display: flex; gap: var(--s2); align-items: baseline; word-break: break-all; }
  .actions { display: flex; gap: var(--s2); margin-top: var(--s2); }
</style>
