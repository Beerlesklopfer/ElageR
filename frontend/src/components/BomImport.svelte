<script>
  // KiCad BOM import: paste or load CSV/TSV, preview matches, then import.
  import Modal from './Modal.svelte';
  import { api } from '../lib/api.js';
  import { t } from '../lib/i18n.svelte.js';
  import { fail, toast } from '../lib/toast.svelte.js';
  let { open = $bindable(false), projectId, ondone } = $props();
  let csv = $state('');
  let replace = $state(false);
  let preview = $state(null);
  let busy = $state(false);

  $effect(() => { if (open) { preview = null; } });

  async function readFile(e) {
    const f = e.currentTarget.files?.[0];
    if (f) { csv = await f.text(); preview = null; }
  }
  async function run(dry) {
    if (!csv.trim()) return;
    busy = true;
    try {
      const r = await api.post(`/projects/${projectId}/bom`, { csv, replace, dry_run: dry });
      if (dry) preview = r;
      else {
        toast(t('projects.import_result', { n: r.imported, m: r.matched }));
        open = false; csv = ''; preview = null;
        ondone?.();
      }
    } catch (err) { fail(err); } finally { busy = false; }
  }
</script>

<Modal bind:open title={t('projects.import_bom')} width={860}>
  <p class="muted small">{t('projects.import_hint')}</p>
  <input type="file" accept=".csv,.tsv,.txt,text/csv" onchange={readFile} />
  <textarea rows="8" class="mono" bind:value={csv} oninput={() => (preview = null)}></textarea>
  <label class="row small"><input type="checkbox" bind:checked={replace} />{t('projects.import_replace')}</label>
  {#if preview}
    <p><strong>{t('projects.import_result', { n: preview.lines.length, m: preview.matched })}</strong></p>
    <div class="scroll prev">
      <table class="data">
        <thead><tr><th>{t('projects.designator')}</th><th>{t('projects.value')}</th><th>{t('projects.package')}</th><th>MPN</th><th>{t('projects.matched_by')}</th></tr></thead>
        <tbody>
          {#each preview.lines as l}
            <tr class:nomatch={!l.variante_id}>
              <td class="mono">{l.symbol}</td><td>{l.wert}</td><td class="muted small">{l.gehause}</td><td class="mono small">{l.mpn}</td>
              <td>{#if l.variante_id}<a href={`#/parts/${l.bauteil_id}`} target="_blank">{l.match_by}</a>{:else}—{/if}</td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
  {/if}
  {#snippet actions()}
    <button class="btn" type="button" onclick={() => (open = false)}>{t('common.cancel')}</button>
    <button class="btn" type="button" onclick={() => run(true)} disabled={busy || !csv.trim()}>{t('projects.import_preview')}</button>
    <button class="btn primary" type="button" onclick={() => run(false)} disabled={busy || !preview}>{t('projects.import_run')}</button>
  {/snippet}
</Modal>

<style>
  textarea { width: 100%; font-size: 0.82rem; }
  .prev { max-height: 320px; border: 1px solid var(--line); }
  tr.nomatch td { color: var(--ink-3); }
</style>
