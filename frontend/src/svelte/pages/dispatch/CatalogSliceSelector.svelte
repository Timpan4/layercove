<script lang="ts">
  import type { TFunction } from 'i18next';
  import FilamentProfileEditor from './FilamentProfileEditor.svelte';
  import { t } from '../../i18n';
  import type { CatalogSliceSelectorProps } from './types';
  import type { SlicerCatalogClassification, SlicerCatalogGroups } from '../../../api/client';
  import type { CatalogSliceSelectionState } from './catalogSliceSelection.svelte';
  import { catalogFilamentMaterial, groupFilamentCandidates, type CatalogMaterialWarning, type FilamentGroupKey } from '../../../utils/catalogSliceSelection';
  import { canonicalFilamentType } from '../../../utils/amsHelpers';
  import { displayedSlicerReadiness, slicerReadinessReasons } from '../../../utils/slicerReadiness';

  const fieldClass = 'min-h-9 w-full rounded border border-bambu-dark-tertiary bg-bambu-dark px-2 text-sm text-white';
  const groupOrder: Array<keyof SlicerCatalogGroups> = [
    'selected_printer',
    'other_installed_printers',
    'unclassified',
    'incompatible',
  ];
  const groupLabels: Record<keyof SlicerCatalogGroups, string> = {
    selected_printer: 'Selected printer',
    other_installed_printers: 'Other installed printers',
    unclassified: 'Unclassified',
    incompatible: 'Incompatible',
  };
  const sourceTierKey = {
    local: 'slice.tier.local',
    orca_cloud: 'slice.tier.orcaCloud',
    cloud: 'slice.tier.cloud',
    standard: 'slice.tier.standard',
  } as const;

  /** The question the checkbox asks for one slot: a known mismatch, or whichever side left its material unstated. */
  function materialConfirmation(t: TFunction, warning: CatalogMaterialWarning): string {
    if (warning.reason === 'material_mismatch') {
      return t('slicerReadiness.materialMismatchConfirm', { slot: warning.slot, source: warning.source, profile: warning.profile });
    }
    if (!warning.profile) return t('slicerReadiness.materialProfileUnknownConfirm', { slot: warning.slot });
    return t('slicerReadiness.materialSourceUnknownConfirm', { slot: warning.slot, profile: warning.profile });
  }

  /** One sentence: the next action, or the ready combination. */
  function readinessSentence(
    t: TFunction,
    selection: CatalogSliceSelectionState,
    displayedReadiness: string,
    pendingSlot: number,
  ): string {
    const reasons = selection.selectionReadiness.reason_codes;
    const printer = selection.activePrinters.find((item) => item.id === selection.printerId);
    if (displayedReadiness === 'unknown') return t('slicerReadiness.unknown');
    if (reasons.includes('catalog_unavailable')) return slicerReadinessReasons(t, ['catalog_unavailable'])[0];
    if (!printer) return t('slicerReadiness.choosePrinter');
    if (!selection.selectedBinding) {
      return selection.activeBindings.length === 0
        ? t('slicerReadiness.setupBinding', { printer: printer.name })
        : t('slicerReadiness.binding');
    }
    if (selection.selectionReadiness.state === 'ready') {
      const filaments = selection.filamentChoices
        .filter((_, i) => filamentSlots[i]?.used_in_plate !== false)
        .map((choice) => selection.allClassifications.find((item) => item.profile_id === choice?.id)?.display_name)
        .filter(Boolean);
      return t('slicerReadiness.ready', { printer: printer.name, filament: [...new Set(filaments)].join(', ') });
    }
    if (selection.selectionReadiness.state === 'acknowledgement_required') return t('slicerReadiness.confirmWarning');
    const [reason] = reasons;
    if (reason === 'filament_selection_required') return t('slicerReadiness.pickFilamentSlot', { slot: pendingSlot });
    return reason ? slicerReadinessReasons(t, [reason])[0] : t('slicerReadiness.unknown');
  }

  function profileNameMatch(name: string, search: string) {
    return search ? new RegExp(search.replace(/[.*+?^${}()|[\]\\]/g, '\\$&'), 'iu').exec(name) : null;
  }

  type FilamentCompatibility = 'compatible' | 'confirm' | 'other_printer' | 'incompatible';

  function filamentCompatibility(profile: SlicerCatalogClassification): FilamentCompatibility {
    const { group, selectable, acknowledgement_required: acknowledgementRequired } = profile.classification;
    if (group === 'other_installed_printers') return 'other_printer';
    if (group === 'incompatible' || !selectable) return 'incompatible';
    return acknowledgementRequired || group === 'unclassified' ? 'confirm' : 'compatible';
  }

  function filamentGroupLabel(t: TFunction, key: FilamentGroupKey): string {
    switch (key) {
      case 'loaded': return t('slicerReadiness.loadedInPrinter');
      case 'other': return t('slicerReadiness.materialOther');
      case 'unknown': return t('slicerReadiness.unknownMaterial');
      default: return key;
    }
  }

  function filamentReason(t: TFunction, profile: SlicerCatalogClassification): string {
    const details = profile.classification.reason_details.join(', ');
    if (profile.classification.group !== 'unclassified') return details;
    return [t('slicerReadiness.manualConfirmation'), details].filter(Boolean).join(' · ');
  }

  let { selection, filamentSlots, disabled = false }: CatalogSliceSelectorProps = $props();
  const id = $props.id();
  let search = $state('');
  let showAll = $state(false);
  let editingSlot = $state<number | null>(null);
  const term = $derived(search.trim());
  const selectedPrinter = $derived(selection.activePrinters.find(p => p.id === selection.printerId));
  const otherReasons = $derived(selection.acknowledgementReasons.filter(
    reason => reason !== 'material_mismatch' && reason !== 'material_unverified'
  ));
  const displayedReadiness = $derived(displayedSlicerReadiness(selection.selectionReadiness.state, selection.selectionReadiness.reason_codes));
  const readinessTone = $derived(displayedReadiness === 'blocked' ? 'border-red-500/40 text-red-300'
    : displayedReadiness === 'ready' ? 'border-green-500/30 text-green-300' : 'border-amber-400/40 text-amber-300');
  const filtered = $derived(selection.allClassifications.filter(profile => !term || profileNameMatch(profile.display_name, term)));
  const processGroups = $derived(groupOrder.map(group => ({
    group, profiles: filtered.filter(p => p.profile_type === 'process' && p.classification.group === group),
  })).filter(item => item.profiles.length));
  const selectedProcess = $derived(selection.allClassifications.find(p => p.profile_id === selection.processChoice?.id));
  const profiles = $derived(new Map(selection.catalogProfiles?.map(item => [item.profile_id, item])));
  const candidates = $derived(filtered.filter(p => p.profile_type === 'filament').map(profile => {
    const item = profiles.get(profile.profile_id);
    return { profile, material: catalogFilamentMaterial(item?.revision_id === profile.revision_id ? item : undefined) };
  }));
  const compatible = $derived(candidates.filter(({ profile }) => filamentCompatibility(profile) === 'compatible'));
  const slots = $derived(filamentSlots.map((slot, index) => ({ slot, index })));
  const unusedSlots = $derived(slots.filter(({ slot, index }) =>
    slot.used_in_plate === false && (selection.sharedMaterial === canonicalFilamentType(slot.type)
      || (selection.filamentChoices[index] && !selection.materialWarnings.some(warning => warning.slot === index + 1)))));
  const visibleSlots = $derived(slots.filter(item => !unusedSlots.includes(item)));
  const firstPendingSlot = $derived((visibleSlots.find(({ index }) => !selection.filamentChoices[index])?.index ?? 0) + 1);

  const compatibilityLabel = $derived({
    compatible: $t('slicerReadiness.rowCompatible'),
    confirm: $t('slicerReadiness.rowNeedsConfirmation'),
    other_printer: $t('slicerReadiness.rowOtherPrinter'),
    incompatible: $t('slicerReadiness.rowIncompatible'),
  });
  const compatibilityTone = {
    compatible: 'text-green-300',
    confirm: 'text-amber-300',
    other_printer: 'text-bambu-gray',
    incompatible: 'text-red-300',
  };
</script>

{#snippet matchedName(name: string)}
  {@const match = profileNameMatch(name, term)}
  {#if match}
    {name.slice(0, match.index)}<mark class="rounded-sm bg-bambu-green/20 text-inherit">{match[0]}</mark>{name.slice(match.index + match[0].length)}
  {:else}
    {name}
  {/if}
{/snippet}

{#snippet processList(group: keyof SlicerCatalogGroups, items: SlicerCatalogClassification[])}
  <div class="space-y-1 py-1">
    {#each items as profile (profile.profile_id)}
      {@const locked = disabled || group === 'other_installed_printers' || group === 'incompatible' || !profile.classification.selectable}
      <label class="flex items-start gap-2 rounded px-1 py-1 text-xs {locked ? 'text-bambu-gray/60' : 'text-white'}">
        <input type="radio" name="{id}-process" checked={selectedProcess?.profile_id === profile.profile_id}
          disabled={locked} onchange={() => selection.chooseProcess(profile)} />
        <span class="min-w-0 flex-1 break-words">
          <span class="block">{@render matchedName(profile.display_name)} · {$t(sourceTierKey[profile.source])}</span>
          {#if profile.classification.reason_details.length && (locked || profile.classification.acknowledgement_required)}
            <span class={group === 'unclassified' ? 'text-amber-300' : 'text-bambu-gray'}>
              {group === 'unclassified' ? 'Manual confirmation required · ' : ''}
              {profile.classification.reason_details.join(', ')}
            </span>
          {/if}
        </span>
      </label>
    {/each}
  </div>
{/snippet}

<div class="space-y-3" role="group" aria-label="Installed printer slicer selection">
  <label class="block text-xs text-bambu-gray">
    Physical printer
    <select aria-label="Physical printer" class="{fieldClass} mt-1" value={selection.printerId ?? ''} {disabled}
      onchange={(event) => selection.setPrinterId(Number(event.currentTarget.value) || null)}>
      <option value="">Choose physical printer</option>
      {#each selection.activePrinters as printer (printer.id)}
        {@const bindings = selection.printerBindings.filter(b => b.is_active && b.printer_id === printer.id)}
        {@const detail = bindings.length === 1
          ? `${bindings[0].profile_name} · ${bindings[0].expected_nozzle_diameter} mm · tool ${bindings[0].tool_index}`
          : bindings.length > 1 ? `${bindings.length} presets` : null}
        <option value={printer.id}>
          {printer.name}{printer.model && printer.model !== printer.name ? ` · ${printer.model}` : ''}{detail ? ` · ${detail}` : ''}
        </option>
      {/each}
    </select>
  </label>
  {#if selection.printerId !== null && !(selection.activeBindings.length === 1 && selection.activeBindings[0].confirmed_at)}
    <label class="block text-xs text-bambu-gray">
      Exact printer profile, nozzle, and tool
      <select aria-label="Exact slicer binding" class="{fieldClass} mt-1" value={selection.bindingId ?? ''}
        disabled={disabled || selection.loading}
        onchange={event => selection.setBindingId(Number(event.currentTarget.value) || null)}>
        <option value="">Choose exact binding</option>
        {#each selection.activeBindings as binding (binding.id)}
          <option value={binding.id}>{binding.profile_name} · {binding.expected_nozzle_diameter} mm · tool {binding.tool_index}</option>
        {/each}
      </select>
    </label>
  {/if}
  {#if !selection.loading}
    <p role="status" class="rounded border px-2 py-1.5 text-xs {readinessTone}">
      <span>{readinessSentence($t, selection, displayedReadiness, firstPendingSlot)}</span>
      {#if selectedPrinter && !selection.activeBindings.length && !selection.error}
        <a class="rounded-sm font-medium underline underline-offset-2 focus-visible:ring-2 focus-visible:ring-bambu-green" href={`/#slicer-binding-${selectedPrinter.id}`}>
          Set up {selectedPrinter.name} binding
        </a>
      {/if}
    </p>
  {/if}

  {#if selection.needsAcknowledgement}
    <label class="flex items-start gap-2 rounded border border-amber-400/40 bg-amber-400/5 p-2 text-xs text-amber-900 dark:text-amber-200">
      <input type="checkbox" checked={selection.acknowledged} {disabled}
        onchange={event => selection.setAcknowledged(event.currentTarget.checked)} />
      <span>
        {#each selection.materialWarnings as warning}
          <span class="block">{materialConfirmation($t, warning)}</span>
        {/each}
        {#if otherReasons.length}
          <span class="block">{$t('slicerReadiness.confirmTargetNozzle')}</span>
          <span class="block">{slicerReadinessReasons($t, otherReasons).join(' ')}</span>
        {/if}
      </span>
    </label>
  {/if}
  {#if selection.bindingId !== null}
    <label class="block text-xs text-bambu-gray">
      Search profiles
      <input aria-label="Search catalog profiles" class="{fieldClass} mt-1" type="search" bind:value={search} />
    </label>
    <fieldset data-profile="process" tabindex="-1" class="rounded border border-bambu-dark-tertiary p-2">
      <legend class="px-1 text-xs font-medium text-white">Process profile</legend>
      <p class="mb-1 break-words text-xs text-white" aria-live="polite">Selected: {selectedProcess?.display_name ?? 'None'}</p>
      <div class="space-y-2">
        {#each processGroups as { group, profiles: items } (group)}
          {#if group === 'selected_printer'}
            <p class="text-xs font-medium text-bambu-gray-light">{groupLabels[group]} ({items.length})</p>
            {@render processList(group, items)}
          {:else}
            <details class="rounded border border-white/10 px-2 py-1">
              <summary class="cursor-pointer text-xs text-bambu-gray-light">{groupLabels[group]} ({items.length})</summary>
              {@render processList(group, items)}
            </details>
          {/if}
        {:else}
          <p class="text-xs text-bambu-gray">No profiles</p>
        {/each}
      </div>
    </fieldset>

    {#each visibleSlots as { slot, index } (index)}
      {@const materialId = `${id}-material-${index}`}
      {@const selected = selection.selectedFilamentProfiles[index]}
      {@const choice = selection.filamentChoices[index]}
      {@const count = selection.equivalentFilamentSlotCounts[index]}
      {@const materialType = canonicalFilamentType(slot.type)}
      {@const canFilter = !term && materialType && compatible.length > 0 && compatible.length < candidates.length}
      {@const sections = groupFilamentCandidates(canFilter && !showAll ? compatible : candidates, materialType, selection.loadedFilamentMaterials)}
      <div>
        <fieldset data-profile="filament" tabindex="-1" aria-describedby={slot.type ? materialId : undefined}
          class="rounded border border-bambu-dark-tertiary p-2">
          <legend class="px-1 text-xs font-medium text-white">
            {filamentSlots.length === 1 ? 'Filament profile' : `Filament ${index + 1}`}
          </legend>
          {#if slot.type}<p id={materialId} class="text-xs text-bambu-gray">File material: {slot.type}</p>{/if}
          <p class="mb-1 break-words text-xs text-white" aria-live="polite">Selected: {selected?.display_name ?? 'None'}</p>
          {#if !canonicalFilamentType(slot.type) && !choice}
            <p class="mb-1 break-words text-xs text-amber-300">{$t('slicerReadiness.chooseFilamentSource')}</p>
          {/if}
          <div class="space-y-2">
            {#each sections as { key, items } (key)}
              {@const label = `${filamentGroupLabel($t, key)} (${items.length})`}
              <div role="group" aria-label={label} class="space-y-1 py-1">
                <p class="text-xs font-medium text-bambu-gray-light">{label}</p>
                {#each items as { profile, material } (profile.profile_id)}
                  {@const reasonId = `${id}-${index}-${profile.profile_id}`}
                  {@const reason = filamentReason($t, profile)}
                  {@const compatibility = filamentCompatibility(profile)}
                  {@const locked = disabled || compatibility === 'other_printer' || compatibility === 'incompatible'}
                  <label title={reason || undefined} class="flex items-start gap-2 rounded px-1 py-1 text-xs {locked ? 'text-bambu-gray/60' : 'text-white'}">
                    <input type="radio" name="{id}-filament-{index}" checked={choice?.id === profile.profile_id}
                      disabled={locked} aria-describedby={reason ? reasonId : undefined}
                      onchange={() => selection.chooseFilament(index, profile)} />
                    <span class="min-w-0 flex-1 break-words">
                      <span class="block">{@render matchedName(profile.display_name)}</span>
                      <span class="mt-0.5 flex flex-wrap items-center gap-x-2 gap-y-0.5 text-[11px]">
                        <span class="rounded border border-white/15 px-1 font-medium uppercase text-white">{material || $t('slicerReadiness.unknownMaterial')}</span>
                        <span class="text-bambu-gray">{$t(sourceTierKey[profile.source])}</span>
                        <span class={compatibilityTone[compatibility]}>{compatibilityLabel[compatibility]}</span>
                      </span>
                    </span>
                    {#if reason}<span id={reasonId} hidden>{reason}</span>{/if}
                  </label>
                {/each}
              </div>
            {:else}
              <p class="text-xs text-bambu-gray">No profiles</p>
            {/each}
          </div>
          {#if canFilter}
            <button type="button" class="mt-1 text-xs text-bambu-green underline"
              aria-expanded={showAll} onclick={() => showAll = !showAll}>
              {showAll ? 'Show compatible profiles only' : `Show all filament profiles (${candidates.length})`}
            </button>
          {/if}
        </fieldset>
        {#if selected}
          {#if count > 0}
            <button type="button" {disabled} class="mt-1 text-xs text-bambu-green underline disabled:opacity-40"
              onclick={() => selection.applyFilamentToEquivalentSlots(index)}>
              Apply {selected.display_name} to {count} other {slot.type} {count === 1 ? 'slot' : 'slots'}
            </button>
          {/if}
          <button type="button" disabled={disabled || slot.used_in_plate === false}
            class="mt-1 text-xs text-bambu-green underline disabled:opacity-40" onclick={() => editingSlot = index}>
            Edit filament {index + 1} settings
          </button>
          {#if editingSlot === index}
            {#key `${selection.bindingId}-${selected.revision_id}`}
              <FilamentProfileEditor profile={selected} onSaved={profileId => selection.selectSavedFilament(index, profileId)}
                onClose={() => editingSlot = null} />
            {/key}
          {/if}
        {/if}
      </div>
    {/each}
    {#if unusedSlots.length}
      <p class="text-xs text-bambu-gray">Unused slots on this plate: {unusedSlots.map(({ slot, index }) => slot.slot_id ?? index + 1).join(', ')}</p>
    {/if}
  {/if}
  {#if selection.error}
    <p role="alert" class="text-xs text-red-400">{selection.error.message}</p>
  {/if}
  {#if selection.preferenceError}
    <p role="alert" class="text-xs text-amber-300">Could not save your profile preference. {selection.preferenceError.message}</p>
  {/if}
</div>
