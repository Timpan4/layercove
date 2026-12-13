<script lang="ts">
  import { AlertCircle, AlertTriangle, Check, LoaderCircle, Printer as PrinterIcon, Users, WandSparkles } from '@lucide/svelte';
  import type { Printer } from '../../../api/client';
  import type { AssignmentMode } from './types';
  import type { PrinterData } from './printers.svelte';
  import type { ManualMappings, PrinterMapping } from './mapping';
  import FilamentMapping from './FilamentMapping.svelte';

  let { printers, selected, editing, fleet, slicedForModel, loading, assignmentMode = $bindable(),
    targetModel, targetLocation = $bindable(), selectModel, selectPrinters, mappings,
    custom = $bindable(), manual = $bindable(), defaultExpanded }: {
    printers: Printer[];
    selected: number[];
    editing: boolean;
    fleet: PrinterData;
    slicedForModel: string | null;
    loading: boolean;
    assignmentMode: AssignmentMode;
    targetModel: string | null;
    targetLocation: string | null;
    selectModel: (model: string | null) => void;
    selectPrinters: (ids: number[]) => void;
    mappings: Map<number, PrinterMapping>;
    custom: Record<number, boolean>;
    manual: Record<number, ManualMappings>;
    defaultExpanded: boolean;
  } = $props();

  let showAll = $state(false);
  const matching = $derived(printers.filter(p => p.model === slicedForModel));
  const visible = $derived(!showAll && slicedForModel && matching.length ? matching : printers);
  const hidden = $derived(printers.length - visible.length);
  const models = $derived([...new Set(printers.flatMap(p => p.model ? [p.model] : []))].sort());
  const locations = $derived([...new Set(printers.flatMap(p => p.model === targetModel && p.location ? [p.location] : []))].sort());
  const byModel = $derived(assignmentMode === 'model');
  const modelAvailable = $derived(slicedForModel && models.includes(slicedForModel));
  const selectClass = 'mt-1 w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none text-sm';
  const active = 'border-bambu-green bg-bambu-green/10 text-white';
  const inactive = 'border-bambu-dark-tertiary bg-bambu-dark text-bambu-gray hover:border-bambu-gray';

  function toggle(id: number) {
    selectPrinters(selected.includes(id) ? selected.filter(value => value !== id) : [...selected, id]);
  }
  function changeMode(mode: AssignmentMode) {
    assignmentMode = mode;
    if (mode === 'model') {
      selectPrinters([]);
      selectModel(modelAvailable ? slicedForModel : models[0]);
    } else selectModel(null);
  }
  function setCustom(id: number, enabled: boolean) {
    custom[id] = enabled;
    delete manual[id];
  }
  const getPrinterStateLabel = (printerId: number): string | null => {
    const status = fleet.statuses.get(printerId);
    if (!status) return null;
    if (!status.connected) return 'Offline';
    const state = status.state;
    if (!state) return null;
    if (state === 'RUNNING') return status.stg_cur_name || 'Printing';
    if (state === 'PREPARE') return 'Preparing';
    if (state === 'PAUSE') return 'Paused';
    if (state === 'IDLE') return 'Idle';
    if (state === 'FINISH') return 'Finished';
    if (state === 'FAILED') return 'Failed';
    return state;
  };

  // Filter by sliced model (only in printer mode, when slicedForModel is set)
</script>

{#if loading}
  <div class="flex justify-center py-8"><LoaderCircle class="w-6 h-6 text-bambu-green animate-spin" /></div>
{:else if !visible.length}
  <div class="flex items-center gap-2 text-red-700 dark:text-red-400 text-sm mb-4">
    <AlertCircle class="w-4 h-4" /> No {editing ? '' : 'active '}printers available
  </div>
{:else}
  <div class="space-y-2 mb-6">
    {#if models.length}
      <div class="flex gap-2 mb-4">
        <button type="button" aria-pressed={!byModel} onclick={() => changeMode('printer')}
          class="flex-1 flex items-center justify-center gap-2 px-3 py-2 rounded-lg border transition-colors {!byModel ? active : inactive}">
          <PrinterIcon class="w-4 h-4" /><span class="text-sm">Specific Printer</span>
        </button>
        <button type="button" aria-pressed={byModel} onclick={() => changeMode('model')}
          class="flex-1 flex items-center justify-center gap-2 px-3 py-2 rounded-lg border transition-colors {byModel ? active : inactive}">
          <Users class="w-4 h-4" /><span class="text-sm">Any {modelAvailable ? slicedForModel : 'Model'}</span>
        </button>
      </div>
    {/if}
    {#if byModel}
      <div class="space-y-3 mb-4">
        {#if !modelAvailable || targetModel !== slicedForModel}
          <label class="block text-xs text-bambu-gray">Target Model
            <select class={selectClass} value={targetModel ?? ''} onchange={event => selectModel(event.currentTarget.value || null)}>
              <option value="">Select a model...</option>
              {#each models as model}<option value={model}>{model}</option>{/each}
            </select>
          </label>
        {/if}
        {#if targetModel && locations.length}
          <label class="block text-xs text-bambu-gray">Location Filter (optional)
            <select class={selectClass} value={targetLocation ?? ''} onchange={event => targetLocation = event.currentTarget.value || null}>
              <option value="">Any location</option>
              {#each locations as location}<option value={location}>{location}</option>{/each}
            </select>
          </label>
        {/if}
        {#if targetModel}
          <p class="text-xs text-bambu-gray">Scheduler will assign to first available idle {targetModel} printer{targetLocation ? ` in ${targetLocation}` : ''}</p>
        {:else}
          <p class="text-xs text-orange-700 dark:text-orange-400 mt-1 flex items-center gap-1">
            <AlertCircle class="w-3 h-3" />Select a target printer model
          </p>
        {/if}
      </div>
    {:else}
      {#if visible.length > 1}
        <div class="flex items-center justify-between text-xs text-bambu-gray mb-2">
          <span>{!selected.length ? 'Select printers' : `${selected.length} printer${selected.length === 1 ? '' : 's'} selected`}</span>
          <div class="flex gap-2">
            {#if visible.some(p => !selected.includes(p.id))}
              <button type="button" onclick={() => selectPrinters(visible.map(p => p.id))}
                class="text-bambu-green hover:text-bambu-green/80 transition-colors">Select all</button>
            {/if}
            {#if selected.length}
              <button type="button" onclick={() => selectPrinters([])} class="text-bambu-gray hover:text-white transition-colors">Clear</button>
            {/if}
          </div>
        </div>
      {/if}

      {#each visible as printer (printer.id)}
        {@const id = printer.id}
        {@const checked = selected.includes(id)}
        {@const state = fleet.statuses.get(id)}
        {@const label = getPrinterStateLabel(id)}
        {@const busy = !state?.connected || !['IDLE', 'FINISH', 'FAILED'].includes(state.state ?? '')}
        {@const result = mappings.get(id)}
        <div>
          <button type="button" aria-pressed={checked} onclick={() => toggle(id)}
            class="w-full flex items-center gap-3 p-3 rounded-lg border transition-colors {checked
              ? 'border-bambu-green bg-bambu-green/10' : 'border-bambu-dark-tertiary bg-bambu-dark hover:border-bambu-gray'} {printer.is_active ? '' : 'opacity-60'}">
            <span class="p-2 rounded-lg {checked ? 'bg-bambu-green/20' : 'bg-bambu-dark-tertiary'}">
              <PrinterIcon class="w-5 h-5 {checked ? 'text-bambu-green' : 'text-bambu-gray'}" />
            </span>
            <span class="text-left flex-1">
              <span class="block font-medium text-white">
                {printer.name}{#if !printer.is_active}<span class="text-bambu-gray text-xs ml-2">(inactive)</span>{/if}
              </span>
              <span class="text-xs text-bambu-gray">{printer.model || 'Unknown model'} • {printer.ip_address}</span>
            </span>
            {#if label}
              <span class="text-xs px-2 py-0.5 rounded-full {busy
                ? 'bg-yellow-100 dark:bg-yellow-500/20 text-yellow-700 dark:text-yellow-400' : 'bg-bambu-green/20 text-bambu-green'}">{label}</span>
            {/if}
            <span class="w-5 h-5 rounded border-2 flex items-center justify-center transition-colors {checked
              ? 'bg-bambu-green border-bambu-green' : 'border-bambu-gray/50'}">
              {#if checked}<Check class="w-3 h-3 text-white" />{/if}
            </span>
          </button>
          {#if checked && selected.length > 1 && result?.rows.length && printer.capabilities?.ams !== false}
            {@const expanded = custom[id] ?? defaultExpanded}
            {@const count = result.rows.filter(row => row.status === 'match').length}
            {@const missing = result.rows.some(row => row.status === 'mismatch')}
            <div class="ml-4 mt-2 mb-3">
              <div class="flex items-center gap-2">
                <label class="flex items-center gap-2 cursor-pointer">
                  <input type="checkbox" checked={expanded} onchange={event => setCustom(id, event.currentTarget.checked)}
                    class="w-3.5 h-3.5 rounded border-bambu-gray/30 bg-bambu-dark-secondary text-bambu-green focus:ring-bambu-green focus:ring-offset-0" />
                  <span class="text-xs text-bambu-gray">Custom mapping</span>
                </label>
                <span class="text-xs ml-2 {count === result.rows.length ? 'text-bambu-green'
                  : missing ? 'text-orange-700 dark:text-orange-400' : 'text-yellow-700 dark:text-yellow-400'}">
                  ({count}/{result.rows.length} matched)
                </span>
                {#if expanded}
                  <button type="button" onclick={() => setCustom(id, true)}
                    class="ml-auto flex items-center gap-1 px-2 py-0.5 text-xs rounded border border-bambu-gray/30 hover:border-bambu-gray hover:bg-bambu-dark-tertiary transition-colors text-bambu-gray hover:text-white">
                    <WandSparkles class="w-3 h-3" />Auto
                  </button>
                {/if}
              </div>
              {#if expanded}
                <FilamentMapping inline printerId={id} mapping={result} {fleet} bind:manual />
              {/if}
            </div>
          {/if}
        </div>
      {/each}
      {#if hidden > 0}
        <button type="button" onclick={() => showAll = true} class="text-xs text-bambu-gray hover:text-white transition-colors mt-2 flex items-center gap-1">
          <AlertTriangle class="w-3 h-3 text-yellow-600 dark:text-yellow-400" />
          {hidden} other printer{hidden > 1 ? 's' : ''} hidden (different model)
          <span class="underline">show all</span>
        </button>
      {:else if showAll && slicedForModel && matching.length}
        <button type="button" onclick={() => showAll = false} class="text-xs text-bambu-gray hover:text-white transition-colors mt-2">
          <span class="underline">Show only {slicedForModel} printers</span>
        </button>
      {/if}
      {#if !selected.length}
        <p class="text-xs text-orange-700 dark:text-orange-400 mt-1 flex items-center gap-1">
          <AlertCircle class="w-3 h-3" />Select at least one printer
        </p>
      {/if}
    {/if}
  </div>
{/if}
