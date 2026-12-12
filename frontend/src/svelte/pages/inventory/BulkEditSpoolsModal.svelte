<script lang="ts">
  import { dismissOutside } from './dialog';
  import { X, Loader2 } from '@lucide/svelte';
  import { api, type InventorySpool } from '../../../api/client';
  import Button from '../../Button.svelte';
  import { MATERIALS, DEFAULT_BRANDS, KNOWN_VARIANTS } from '../../../components/spool-form/constants';
  import { buildFilamentOptions } from '../../../components/spool-form/utils';
  import SearchableSelect from './SearchableSelect.svelte';
  import { createQuery } from './query.svelte';
  import { t as translations } from '../../i18n';
  import {
    type EditableField,
    type FieldSpec,
    FIELDS,
    type BulkEditSpoolsModalProps,
    type Option,
    combineUnique,
  } from './BulkEditSpoolsModalTypes';

  let {
    isOpen,
    selectedCount,
    isPending,
    availableLocations,
    availableMaterials,
    availableSubtypes,
    availableBrands,
    availableCategories,
    availableSlicerFilaments,
    availableSlicerFilamentNames,
    onClose,
    onApply,
  }: BulkEditSpoolsModalProps = $props();
  const t = $derived($translations);
  let dialogRef = $state.raw<HTMLDivElement | null>(null);

  function focusBulkEditor(dialog: HTMLDivElement) {
    const opener = document.activeElement;
    dialog.querySelector<HTMLInputElement>('input[type=checkbox]')?.focus();
    return () => {
      if (opener instanceof HTMLElement && opener.isConnected) opener.focus();
    };
  }
  // Slicer preset sources — match the per-spool form (cloud Bambu + cloud Orca
  // + local + built-in). Gated on `isOpen` so closed modal doesn't fetch.
  const bambu = createQuery(() => ({
    queryKey: ['bulk-edit-cloud-presets', 'bambu'],
    enabled: isOpen,
    staleTime: 300000,
    queryFn: async () => (await api.getCloudStatus()).is_authenticated ? api.getFilamentPresets() : [],
  }));
  const orca = createQuery(() => ({
    queryKey: ['bulk-edit-cloud-presets', 'orca'],
    enabled: isOpen,
    staleTime: 300000,
    queryFn: async () => (await api.orcaCloudStatus()).connected ? (await api.orcaCloudListProfiles()).filament : [],
  }));
  const cloudPresets = $derived([...(bambu.current.data ?? []), ...(orca.current.data ?? [])]);
  const localPresetsRespQuery = createQuery(() => ({
    queryKey: ['bulk-edit-local-presets'],
    enabled: isOpen,
    staleTime: 5 * 60 * 1000,
    queryFn: api.getLocalPresets,
  }));
  const { data: localPresetsResp } = $derived(localPresetsRespQuery.current);
  const builtinFilamentsQuery = createQuery(() => ({
    queryKey: ['builtin-filaments'],
    enabled: isOpen,
    staleTime: 5 * 60 * 1000,
    queryFn: api.getBuiltinFilaments,
  }));
  const { data: builtinFilaments = [] } = $derived(builtinFilamentsQuery.current);
  const filamentOptions = $derived.by(() =>
    buildFilamentOptions(cloudPresets, new Set(), localPresetsResp?.filament ?? [], builtinFilaments),
  );
  // Per-field state: each entry is either undefined (leave unchanged) or
  // the new value. Clearing fields in bulk is intentionally NOT supported
  // (user decision on #1795): leave clearing to the per-spool editor so
  // an accidental "blank everything" isn't a single mis-click away.
  let values = $state.raw<Record<string, string>>({});
  $effect.pre(() => {
    if (!isOpen) values = {};
  });
  $effect(() => {
    if (isOpen && isPending) dialogRef?.focus();
  });
  // Merge inventory-seen values with the canonical option lists so users
  // see the same dropdown choices the per-spool editor surfaces.
  const materialOptions: Option[] = $derived.by(() =>
    combineUnique(MATERIALS, availableMaterials).map((m) => ({ value: m, label: m })),
  );
  const subtypeOptions: Option[] = $derived.by(() =>
    combineUnique(KNOWN_VARIANTS, availableSubtypes).map((m) => ({ value: m, label: m })),
  );
  const brandOptions: Option[] = $derived.by(() =>
    combineUnique(DEFAULT_BRANDS, availableBrands).map((m) => ({ value: m, label: m })),
  );
  const categoryOptions: Option[] = $derived.by(() =>
    combineUnique(availableCategories).map((m) => ({ value: m, label: m })),
  );
  const slicerFilamentOptions: Option[] = $derived.by(() => {
    // value = preset code (what goes into spool.slicer_filament),
    // label = display name so the user can find it by name.
    const fromPresets = Array.from(new Map(filamentOptions.map((p) => [p.code, p.displayName])),
      ([value, label]) => ({ value, label }));
    const fromInventory = availableSlicerFilaments
      .filter((code) => !fromPresets.some((p) => p.value === code))
      .map((code) => ({ value: code, label: code }));
    return [...fromPresets, ...fromInventory].sort((a, b) => a.label.localeCompare(b.label));
  });
  const slicerFilamentNameOptions: Option[] = $derived.by(() => {
    return combineUnique(filamentOptions.map((p) => p.displayName), availableSlicerFilamentNames)
      .map((name) => ({ value: name, label: name }));
  });
  const locationOptions: Option[] = $derived.by(() =>
    availableLocations.map((l) => ({ value: String(l.id), label: l.name })),
  );
  const setField = (id: EditableField, value: string) => {
    values = { ...values, [id]: value };
  };
  const unsetField = (id: EditableField) => {
    const next = { ...values };
    delete next[id];
    values = next;
  };
  const buildPatch = (): Record<string, string | number> => {
    const patch: Record<string, string | number> = {};
    for (const f of FIELDS) {
      const raw = values[f.id];
      if (raw === undefined) continue;
      const trimmed = typeof raw === 'string' ? raw.trim() : raw;
      if (trimmed === '' || trimmed === null) continue;
      if (f.type === 'number') {
        const n = Number(trimmed);
        if (!Number.isFinite(n) || (f.min !== undefined && n < f.min) ||
            (f.max !== undefined && n > f.max)) continue;
        const steps = (n - (f.min ?? 0)) / (f.step ?? 1);
        if (Math.abs(steps - Math.round(steps)) <= Number.EPSILON * Math.max(1, Math.abs(steps))) {
          patch[f.id] = n;
        }
      } else if (f.id === 'location_id') {
        const n = Number(trimmed);
        if (Number.isFinite(n) && n > 0) patch[f.id] = n;
      } else if (f.id === 'rgba') {
        const hex = String(trimmed).replace(/^#/, '');
        const normalized = hex.length === 6 ? `${hex}FF` : hex;
        if (/^[0-9A-Fa-f]{8}$/.test(normalized)) patch[f.id] = normalized.toUpperCase();
      } else {
        patch[f.id] = String(trimmed);
      }
    }
    return patch;
  };
  const patch = $derived(buildPatch());
  const hasChanges = $derived(Object.keys(patch).length > 0);
  // Block Apply when any ticked-and-non-empty field has invalid input that
  // would be silently dropped from the patch — e.g. a malformed rgba hex.
  // Without this guard the user clicks Apply, the field is dropped, and the
  // success toast still fires for the OTHER fields.
  const hasDroppedTickedField = $derived(
    FIELDS.some((f) => {
      const raw = values[f.id];
      if (raw === undefined) return false;
      if (raw.trim() === '') return false;
      return patch[f.id] === undefined;
    }),
  );
  const optionsFor = (id: EditableField): Option[] => {
    if (id === 'material') return materialOptions;
    if (id === 'subtype') return subtypeOptions;
    if (id === 'brand') return brandOptions;
    if (id === 'category') return categoryOptions;
    if (id === 'slicer_filament') return slicerFilamentOptions;
    if (id === 'slicer_filament_name') return slicerFilamentNameOptions;
    if (id === 'location_id') return locationOptions;
    return [];
  };
</script>

{#if isOpen}{#snippet renderInput(f: FieldSpec)}{@const value = values[f.id] ?? ''}
    {#if f.type === 'searchable' || f.type === 'searchableClosed'}<SearchableSelect
        id="bulk-{f.id}"
        {value}
        onChange={(next) => {
          if (next === '') unsetField(f.id);
          else setField(f.id, next);
        }}
        options={optionsFor(f.id)}
        allowCustom={f.type === 'searchable'}
        disabled={isPending}
      />{:else if f.type === 'textarea'}<textarea
        id="bulk-{f.id}"
        disabled={isPending}
        {value}
        oninput={(e) => setField(f.id, e.currentTarget.value)}
        class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white placeholder-bambu-gray/50 focus:border-bambu-green focus:outline-none resize-none min-h-[60px]"
      ></textarea>{:else if f.type === 'color'}{@const hexCandidate = value.trim().replace(/^#/, '')}
      {@const normalized = hexCandidate.length === 6 ? `${hexCandidate}FF` : hexCandidate}
      {@const isInvalid = value.trim() !== '' && !/^[0-9A-Fa-f]{8}$/.test(normalized)}
      <div>
        <div class="flex items-center gap-2">
          <input
            type="color"
            aria-label={t(f.labelKey)}
            disabled={isPending}
            value={`#${(value || '808080').replace(/^#/, '').slice(0, 6)}`}
            oninput={(e) => setField(f.id, e.currentTarget.value.replace(/^#/, '').toUpperCase())}
            class="h-9 w-12 rounded cursor-pointer"
          />
          <input
            id="bulk-{f.id}"
            type="text"
            disabled={isPending}
            {value}
            oninput={(e) => setField(f.id, e.currentTarget.value.replace(/^#/, '').toUpperCase())}
            placeholder="RRGGBB or RRGGBBAA"
            class={`flex-1 px-3 py-2 bg-bambu-dark border rounded-lg text-white placeholder-bambu-gray/50 focus:outline-none ${isInvalid ? 'border-red-500 focus:border-red-500' : 'border-bambu-dark-tertiary focus:border-bambu-green'}`}
            pattern={f.pattern}
          />
        </div>
        {#if isInvalid}<p class="mt-1 text-xs text-red-600 dark:text-red-400">
            {t('inventory.bulk.invalidHex')}
          </p>{/if}
      </div>{:else}<input
        id="bulk-{f.id}"
        type={f.type === 'number' ? 'number' : 'text'}
        disabled={isPending}
        {value}
        oninput={(e) => setField(f.id, e.currentTarget.value)}
        aria-invalid={f.type === 'number' && value.trim() !== '' && patch[f.id] === undefined}
        min={f.min}
        max={f.max}
        step={f.step}
        class:ring-2={f.type === 'number' && value.trim() !== '' && patch[f.id] === undefined}
        class:ring-red-500={f.type === 'number' && value.trim() !== '' && patch[f.id] === undefined}
        class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white placeholder-bambu-gray/50 focus:border-bambu-green focus:outline-none"
      />{/if}{/snippet}
  <div
    class="fixed inset-0 bg-black/50 flex items-center justify-center p-4 z-50"
    use:dismissOutside={isPending ? undefined : onClose}
  >
    <div
      {@attach focusBulkEditor}
      bind:this={dialogRef}
      role="dialog"
      tabindex={-1}
      aria-modal="true"
      aria-labelledby="bulk-edit-spools-title"
      class="w-full max-w-3xl bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg max-h-[90vh] flex flex-col"
      onkeydown={(event) => {
        if (event.key === 'Escape') {
          event.preventDefault();
          if (!isPending) onClose();
          return;
        }
        if (event.key !== 'Tab') return;
        const dialog = dialogRef;
        if (!dialog) return;
        const focusable = Array.from(
          dialog.querySelectorAll<HTMLElement>(
            'button:not([disabled]), input:not([disabled]), textarea:not([disabled]), select:not([disabled]), [tabindex]:not([tabindex="-1"])',
          ),
        ).filter((element) => element.tabIndex >= 0 && element.getClientRects().length > 0);
        const first = focusable[0];
        const last = focusable[focusable.length - 1];
        if (!first || !last || isPending) {
          event.preventDefault();
          dialog.focus();
          return;
        }
        if (
          event.shiftKey &&
          (document.activeElement === dialog || document.activeElement === first || !dialog.contains(document.activeElement))
        ) {
          event.preventDefault();
          last.focus();
        } else if (
          !event.shiftKey &&
          (document.activeElement === last || !dialog.contains(document.activeElement))
        ) {
          event.preventDefault();
          first.focus();
        }
      }}
    >
      <div class="flex items-center justify-between p-5 border-b border-bambu-dark-tertiary">
        <div>
          <h2 id="bulk-edit-spools-title" class="text-lg font-semibold text-white">
            {t('inventory.bulk.editTitle')}
          </h2>
          <p class="text-sm text-bambu-gray mt-0.5">
            {t('inventory.bulk.editSubtitle', { count: selectedCount })}
          </p>
        </div>
        <button
          onclick={onClose}
          disabled={isPending}
          class="p-1 text-bambu-gray hover:text-white transition-colors"
          aria-label={t('common.close')}
        >
          <X class="w-5 h-5" />
        </button>
      </div>
      <p class="px-5 pt-4 text-xs text-bambu-gray">
        {t('inventory.bulk.editHint')}
      </p>
      <div class="flex-1 overflow-y-auto p-5 space-y-3">
        {#each FIELDS as f (f.id)}
          {@const enabled = values[f.id] !== undefined}
          <div
            class={`flex items-start gap-3 rounded-md p-2 transition-colors ${enabled ? 'bg-bambu-green/5 border border-bambu-green/30' : 'border border-transparent'}`}
          >
            <div class="pt-2">
              <input
                type="checkbox"
                class="h-4 w-4 cursor-pointer"
                disabled={isPending}
                checked={enabled}
                onchange={(e) => {
                  if (e.currentTarget.checked) setField(f.id, '');
                  else unsetField(f.id);
                }}
                aria-label={t('inventory.bulk.toggleField')}
              />
            </div>
            <div class="flex-1">
              <label for="bulk-{f.id}" class="block text-sm text-bambu-gray mb-1">
                {t(f.labelKey)}
              </label>
              {@render renderInput(f)}
            </div>
          </div>
        {/each}
      </div>
      <div class="flex items-center gap-3 p-5 border-t border-bambu-dark-tertiary">
        <span class="text-xs text-bambu-gray">
          {t('inventory.bulk.changeCount', { count: Object.keys(patch).length })}
        </span>
        <div class="ml-auto flex gap-2">
          <Button variant="secondary" onclick={onClose} disabled={isPending}>
            {t('common.cancel')}
          </Button>
          <Button
            onclick={() =>
              onApply(
                patch as Partial<
                  Omit<InventorySpool, 'id' | 'archived_at' | 'created_at' | 'updated_at' | 'k_profiles'>
                >,
              )}
            disabled={!hasChanges || isPending || hasDroppedTickedField}
          >
            {#if isPending}
              <Loader2 class="w-4 h-4 mr-2 animate-spin" />
              {t('inventory.bulk.applyPending')}
            {:else}{t('inventory.bulk.applyButton', { count: selectedCount })}{/if}
          </Button>
        </div>
      </div>
    </div>
  </div>{/if}
