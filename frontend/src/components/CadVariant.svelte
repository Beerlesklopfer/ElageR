<!-- SPDX-FileCopyrightText: 2026 ElageR contributors -->
<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<!-- ECAD data of one variant, shown in the variants tree below its row and grouped
     by CAD program. EleLa keeps the symbol at the variant (Library + LibraryRef)
     and the footprints at the variant's package (gehause.LibraryRef,
     {"F1": "Lib:Fp", …}); 3D models come from the footprint files. -->
<script>
  import { untrack } from 'svelte';
  import { api } from '../lib/api.js';
  import { t } from '../lib/i18n.svelte.js';
  import { fail, toast } from '../lib/toast.svelte.js';

  // `cad`: CAD data of the whole part, loaded once by the part view for all its
  // variant rows; `onsaved` reloads it, so every open variant shows the new state
  let { cad, variantId, onsaved } = $props();
  const v = $derived(cad?.variants.find((x) => x.variant_id === variantId) ?? null);
  // edit state: { symbol: 'Lib:Name', footprints: [{ slot: 'F1' | null, ref: 'Lib:Fp' }] }
  let edit = $state(null);
  let baseline = null;
  let saving = $state(false);
  // EleLa: Library and LibraryRef of a variant are VARCHAR(70)
  const MAXLEN = 70;

  function initial(v) {
    return { symbol: v.symbol?.reference ?? '', footprints: v.footprints.map((f) => ({ slot: f.slot, ref: f.reference })) };
  }
  const fpList = (list) => list.map((f) => [f.slot, f.ref.trim()]).filter(([, r]) => r);
  const key = (e) => JSON.stringify([e.symbol.trim(), fpList(e.footprints)]);
  $effect(() => {
    if (!v) return;
    const init = initial(v);
    untrack(() => {
      // new data (own save, another variant with the same package): take it over
      // unless this variant has unsaved edits
      if (!edit || !baseline || key(edit) === key(baseline)) edit = init;
      baseline = init;
    });
  });

  const dirtySymbol = $derived(!!v && !!edit && edit.symbol.trim() !== (v.symbol?.reference ?? ''));
  const dirtyFootprints = $derived(
    !!v && !!edit && JSON.stringify(fpList(edit.footprints)) !== JSON.stringify(v.footprints.map((f) => [f.slot, f.reference])),
  );
  // the same package may serve several variants of this part
  const sharing = $derived(v?.gehause_id ? cad.variants.filter((w) => w.gehause_id === v.gehause_id).length : 0);

  /** gehause.LibraryRef with the edited footprints: only the F<n> keys are replaced,
   *  every other key stays; kept footprints keep their slot, new ones get a free F<n>. */
  function packageRef() {
    const obj = {};
    for (const [k, val] of Object.entries(v.package_ref ?? {})) {
      if (/^F\d+$/.test(k) && (typeof val === 'string' || val === null)) continue;
      obj[k] = val;
    }
    const list = edit.footprints.map((f) => ({ slot: f.slot, ref: f.ref.trim() })).filter((f) => f.ref);
    const used = new Set([...Object.keys(obj), ...list.map((f) => f.slot).filter(Boolean)]);
    let n = 1;
    for (const f of list) {
      if (!f.slot) {
        while (used.has(`F${n}`)) n++;
        f.slot = `F${n}`;
        used.add(f.slot);
      }
      obj[f.slot] = f.ref;
    }
    return Object.keys(obj).length ? obj : null;
  }

  async function save() {
    let library = null;
    let libraryref = null;
    if (dirtySymbol) {
      const s = edit.symbol.trim();
      const i = s.indexOf(':');
      library = (i >= 0 ? s.slice(0, i).trim() : '') || null;
      libraryref = (i >= 0 ? s.slice(i + 1).trim() : s) || null;
      if ((library ?? '').length > MAXLEN || (libraryref ?? '').length > MAXLEN) {
        fail(t('cad.too_long', { n: MAXLEN }));
        return;
      }
    }
    saving = true;
    try {
      if (dirtySymbol) await api.put(`/variants/${v.variant_id}`, { library, libraryref });
      if (dirtyFootprints && v.gehause_id) await api.put(`/t/gehause/${v.gehause_id}`, { libraryref: packageRef() });
      toast(t('common.saved'));
      baseline = null;
      edit = null;
      await onsaved?.();
    } catch (err) { fail(err); } finally { saving = false; }
  }

  function libStatus(item) {
    if (!cad?.resolved) return { cls: '', text: t('cad.unchecked') };
    if (!item.library) return { cls: 'warn', text: t('cad.no_library') };
    if (!item.library_known) return { cls: 'bad', text: t('cad.library_unknown') };
    return item.found ? { cls: 'ok', text: t('cad.found') } : { cls: 'bad', text: t('cad.missing') };
  }
</script>

{#if !cad || !edit}
  <p class="muted">…</p>
{:else}
  {#if !cad.resolved}
    <p class="muted small">{cad.kicad_config === null ? t('cad.no_kicad') : t('cad.unchecked_hint')}</p>
  {/if}
  {#if v}
    {@const e = edit}
    <section class="variant">
      <div class="app">
        <h4>KiCad</h4>
        <div class="grid">
          <label for="sym-{v.variant_id}">{t('cad.symbol')}</label>
          <div class="field">
            <input id="sym-{v.variant_id}" class="mono" placeholder="Library:Symbol" maxlength={2 * MAXLEN + 1} bind:value={e.symbol} />
            {#if v.symbol && !dirtySymbol}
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
                {t('cad.at_package', { name: v.gehause ?? `#${v.gehause_id}` })}{#if sharing > 1} {t('cad.shared', { n: sharing })}{/if}
              </p>
              {#each e.footprints as fp, i}
                {@const f = !dirtyFootprints ? v.footprints[i] : null}
                <div class="fp">
                  <div class="row">
                    <span class="slot mono">{fp.slot ?? '+'}</span>
                    <input class="mono" placeholder="Library:Footprint" bind:value={fp.ref} aria-label="{t('cad.footprint')} {fp.slot ?? ''}" />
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
              <div><button class="btn small" onclick={() => e.footprints.push({ slot: null, ref: '' })}>{t('cad.add_footprint')}</button></div>
            {/if}
          </div>
        </div>
        {#if dirtySymbol || dirtyFootprints}
          <div class="actions">
            <button class="btn primary" disabled={saving} onclick={save}>{t('common.save')}</button>
            <button class="btn quiet" onclick={() => (edit = initial(v))}>{t('common.discard')}</button>
          </div>
        {/if}
      </div>
    </section>
  {/if}
{/if}

<style>
  .variant { display: grid; gap: var(--s2); padding: var(--s2) 0 var(--s2) var(--s5); }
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
