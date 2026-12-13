<script lang="ts">
  import { type OrcaProfileMeta } from '../../../api/client';
  import { type PresetMeta } from './orcaProfiles';
  let {
    preset,
    onClick,
  }: {
    preset: OrcaProfileMeta & { meta: PresetMeta };
    onClick: () => void;
  } = $props();
</script>

<button
  onclick={onClick}
  class="w-full text-left px-3 py-2 rounded bg-bambu-dark hover:bg-bambu-dark-tertiary transition-colors"
>
  <div class="flex items-center gap-2">
    <span class="text-white text-sm truncate flex-1" title={preset.name}> {preset.name} </span>
    {#if preset.meta.filamentType && preset.type === 'filament'}
      <span class="text-xs text-bambu-gray whitespace-nowrap">{preset.meta.filamentType}</span>
    {/if}
    {#if preset.meta.layerHeight && preset.type === 'process'}
      <span class="text-xs text-bambu-gray whitespace-nowrap">{preset.meta.layerHeight}</span>
    {/if}
    {#if preset.meta.printer}
      <span class="text-xs text-bambu-gray whitespace-nowrap">{preset.meta.printer}</span>
    {/if}
  </div>
</button>
