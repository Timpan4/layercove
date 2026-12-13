<script lang="ts">
  import { type PresetColumnProps } from './orcaProfiles';
  import OrcaPresetCard from './OrcaPresetCard.svelte';
  let { icon, title, presets, emptyText, onSelect }: PresetColumnProps = $props();
</script>

<div>
  <div class="flex items-center gap-2 mb-3 px-1">
    {@render icon?.()}
    <h3 class="text-sm font-medium text-bambu-gray">{title}</h3>
    <span class="text-xs text-bambu-gray-dark">({presets.length})</span>
  </div>
  <div class="space-y-1 max-h-[calc(100vh-320px)] overflow-y-auto pr-1">
    {#if presets.length === 0}
      <p class="text-xs text-bambu-gray-dark px-3 py-2">{emptyText}</p>
    {:else}
      {#each presets as preset (preset.setting_id)}
        <OrcaPresetCard {preset} onClick={() => onSelect(preset)} />
      {/each}
    {/if}
  </div>
</div>
