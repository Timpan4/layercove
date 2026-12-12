<script lang="ts">
  import { t } from '../../i18n';
  import { Layers, Check, AlertTriangle, Square, SquareCheck } from '@lucide/svelte';
  import { formatDuration } from '../../../utils/date';
  import { withMediaToken } from '../../../api/client';
  import { getBedTypeInfo } from '../../../utils/bedType';
  import type { PlateInfo } from './types';

  let { plates, chosen, editing, select }: {
    plates: PlateInfo[];
    chosen: number[];
    editing: boolean;
    select: (ids: number[]) => void;
  } = $props();

  const allSelected = $derived(chosen.length === plates.length);
  function toggle(id: number) {
    select(editing ? [id] : chosen.includes(id) ? chosen.filter(value => value !== id) : [...chosen, id]);
  }
</script>

<div class="mb-4">
  <div class="flex items-center gap-2 mb-2">
    <Layers class="w-4 h-4 text-bambu-gray" />
    <span class="text-sm text-bambu-gray">Select Plate{!editing ? 's' : ''} to Print</span>

    {#if chosen.length === 0}
      <span class="text-xs text-orange-700 dark:text-orange-400 flex items-center gap-1">
        <AlertTriangle class="w-3 h-3" />
        Selection required
      </span>
    {/if}

    {#if !editing}
      <button
        type="button"
        onclick={() => select(allSelected ? [] : plates.map(plate => plate.index))}
        class={`ml-auto text-xs px-2 py-0.5 rounded-full border transition-colors ${
          allSelected
            ? 'border-bambu-green bg-bambu-green/10 text-bambu-green'
            : 'border-bambu-dark-tertiary text-bambu-gray hover:border-bambu-gray'
        }`}
      >
        {allSelected
          ? $t('queue.deselectAll')
          : $t('queue.selectAllPlates', { count: plates.length })}
      </button>
    {/if}
  </div>
  <div class="grid grid-cols-2 gap-2">
    {#each plates as plate (plate.index)}
      {@const isSelected = chosen.includes(plate.index)}
      {@const bed = getBedTypeInfo(plate.bed_type)}
      <button aria-pressed={isSelected}
        type="button"
        onclick={() => toggle(plate.index)}
        class={`flex items-center gap-2 p-2 rounded-lg border transition-colors text-left ${
          isSelected
            ? 'border-bambu-green bg-bambu-green/10'
            : 'border-bambu-dark-tertiary bg-bambu-dark hover:border-bambu-gray'
        }`}
      >
        {#if !editing}
          {#if isSelected}<SquareCheck class="w-4 h-4 text-bambu-green flex-shrink-0" />{:else}<Square class="w-4 h-4 text-bambu-gray flex-shrink-0" />{/if}
        {/if}
        {#if plate.has_thumbnail && plate.thumbnail_url != null}
          <img
            src={withMediaToken(plate.thumbnail_url)}
            alt={`Plate ${plate.index}`}
            class="w-10 h-10 rounded object-cover bg-bambu-dark-tertiary"
          />
        {:else}
          <div class="w-10 h-10 rounded bg-bambu-dark-tertiary flex items-center justify-center">
            <Layers class="w-5 h-5 text-bambu-gray" />
          </div>
        {/if}
        <div class="min-w-0 flex-1">
          <p class="text-sm text-white font-medium truncate">
            {plate.name || `Plate ${plate.index}`}
          </p>
          <p class="text-xs text-bambu-gray truncate">
            {plate.objects.length > 0
              ? plate.objects.slice(0, 3).join(', ') +
                (plate.objects.length > 3 ? '...' : '')
              : `${plate.filaments.length} filament${plate.filaments.length !== 1 ? 's' : ''}`}
            {plate.print_time_seconds != null ? ` • ${formatDuration(plate.print_time_seconds)}` : ''}
          </p>
          {#if bed}
            <p class="text-xs text-bambu-gray flex items-center gap-1 mt-0.5 truncate" title={bed.label}>
              <img src={bed.icon} alt="" class="w-3.5 h-3.5 object-contain flex-shrink-0" />
              <span class="truncate">{bed.label}</span>
            </p>
          {/if}
        </div>

        {#if editing && isSelected}
          <Check class="w-4 h-4 text-bambu-green flex-shrink-0" />
        {/if}
      </button>
    {/each}
  </div>
</div>
