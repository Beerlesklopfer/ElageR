<!-- SPDX-FileCopyrightText: 2026 ElageR contributors -->
<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script>
  // Create or edit an address (supplier, manufacturer, customer).
  // Only changed fields are sent; logins and bank details are neither loaded nor sent.
  import { untrack } from 'svelte';
  import { api } from '../lib/api.js';
  import { t } from '../lib/i18n.svelte.js';
  import { toast } from '../lib/toast.svelte.js';
  import { loadLookups } from '../lib/lookups.svelte.js';
  import FormDialog from './FormDialog.svelte';

  // lockRoles: the preset roles cannot be unticked (new address from a supplier /
  // manufacturer / customer picker must stay selectable there).
  let { open = $bindable(false), id = null, defaults = {}, lockRoles = false, onsaved = null, ondeleted = null } = $props();
  const ROLES = ['lieferant', 'hersteller', 'kunde'];
  const locked = (k) => lockRoles && !id && !!defaults[k];
  let show = $state(false);
  let values = $state({});
  let error = $state(null);

  $effect(() => {
    if (open) untrack(prepare);
    else show = false;
  });

  async function prepare() {
    error = null;
    try {
      values = id ? await api.get(`/t/adr/${id}`) : { ...defaults };
      show = true;
    } catch (e) {
      toast(e?.message || String(e), 'error', 7000);
      open = false;
    }
  }

  const fields = $derived([
    { key: 'bezeichnung', label: t('common.name'), required: true, wide: true },
    { key: 'firma', label: t('addresses.company'), wide: true },
    { key: 'name', label: t('addresses.contact') },
    { key: 'kundnr', label: t('addresses.customer_no') },
    { key: 'strasse', label: t('addresses.street'), wide: true },
    { key: 'plz', label: t('addresses.zip') },
    { key: 'ort', label: t('addresses.city') },
    { key: 'land', label: t('addresses.country') },
    { key: 'usstid', label: t('addresses.vat_id') },
    { key: 'telefon', label: t('addresses.phone') },
    { key: 'telefon2', label: t('addresses.phone2') },
    { key: 'mobil', label: t('addresses.mobile') },
    { key: 'fax', label: t('addresses.fax') },
    { key: 'email', label: t('addresses.email') },
    { key: 'email2', label: t('addresses.email2') },
    { key: 'internet', label: t('addresses.web'), wide: true, hint: t('addresses.web_hint') },
    { key: 'rabatt', label: t('supplier.discount'), type: 'number' },
    { key: 'bewertung', label: t('addresses.rating'), type: 'int' },
    { key: 'lieferant', label: t('addresses.is_supplier'), type: 'checkbox', disabled: locked('lieferant') },
    { key: 'hersteller', label: t('addresses.is_manufacturer'), type: 'checkbox', disabled: locked('hersteller') },
    { key: 'kunde', label: t('addresses.is_customer'), type: 'checkbox', disabled: locked('kunde') },
    { key: 'gesperrt', label: t('addresses.blocked'), type: 'checkbox' },
    { key: 'bemerkung', label: t('common.note'), type: 'textarea' },
  ]);

  async function save(v) {
    error = null;
    try {
      let newId = id;
      if (id) {
        if (Object.keys(v).length) await api.put(`/t/adr/${id}`, v);
      } else {
        // Role presets (e.g. "supplier" from the supplier picker) count even when untouched;
        // flags nobody set stay unset (NULL) as in EleLa.
        const preset = {};
        for (const k of ROLES) if (defaults[k]) preset[k] = 1;
        newId = (await api.post('/t/adr', { ...preset, ...v, ...(lockRoles ? preset : {}) })).id;
      }
      toast(t('common.saved'));
      await loadLookups().catch(() => {});
      onsaved?.(newId);
    } catch (e) {
      error = e?.message || String(e);
      throw e; // keeps the dialog open
    }
  }

  async function del() {
    if (!confirm(t('common.confirm_delete', { name: values.bezeichnung }))) return;
    error = null;
    try {
      await api.del(`/t/adr/${id}`);
      toast(t('common.deleted'));
      show = false;
      open = false;
      loadLookups().catch(() => {});
      ondeleted?.();
    } catch (e) {
      error = e?.message || String(e); // e.g. "Wird noch verwendet: 3 Lieferantenangebote"
    }
  }
</script>

<FormDialog
  bind:open={() => show, (o) => { show = o; if (!o) open = false; }}
  title={id ? t('addresses.edit') : t('addresses.new')}
  {fields}
  {values}
  {error}
  onsave={save}
  ondelete={id ? del : null}
/>
