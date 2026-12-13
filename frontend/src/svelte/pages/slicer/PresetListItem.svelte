<script lang="ts">
  import { Copy } from '@lucide/svelte';
  import { type SlicerSetting } from '../../../api/client';
  import { type TFunction, extractMetadata, isUserPreset } from './profiles';
  let {
    setting,
    onClick,
    onDuplicate,
    compareMode,
    isCompareSelected,
    compareIndex,
    compareDisabled,
    t,
  }: {
    setting: SlicerSetting;
    onClick: () => void;
    onDuplicate: () => void;
    compareMode?: boolean;
    isCompareSelected?: boolean;
    compareIndex?: number;
    compareDisabled?: boolean;
    t: TFunction;
  } = $props();
  const metadata = $derived(extractMetadata(setting.name));
  const isEditable = $derived(isUserPreset(setting.setting_id));
</script>

<div class="flex items-center gap-2 group">
  <button
    onclick={onClick}
    disabled={compareDisabled}
    class={`flex-1 text-left px-3 py-2 rounded transition-colors ${
      isCompareSelected
        ? 'bg-blue-500/20 border border-blue-500/50'
        : compareDisabled
          ? 'bg-bambu-dark/50 opacity-40 cursor-not-allowed'
          : 'bg-bambu-dark hover:bg-bambu-dark-tertiary'
    } ${compareMode && !compareDisabled ? 'cursor-pointer' : ''}`}
  >
    <div class="flex items-center gap-2">
      {#if isCompareSelected && compareIndex !== undefined}
        <span
          class="flex-shrink-0 w-5 h-5 rounded-full bg-blue-500 text-white text-xs flex items-center justify-center font-medium"
        >
          {compareIndex + 1}
        </span>
      {/if}
      {#if !isCompareSelected && isEditable}
        <span
          class="flex-shrink-0 w-1.5 h-1.5 rounded-full bg-bambu-green"
          title={t('profiles.presets.myPreset')}
        ></span>
      {/if} <span class="text-white text-sm truncate flex-1" title={setting.name}> {setting.name} </span>
      {#if metadata.filamentType && setting.type === 'filament'}
        <span class="text-xs text-bambu-gray whitespace-nowrap"> {metadata.filamentType} </span>
      {/if}
      {#if metadata.layerHeight && setting.type === 'process'}
        <span class="text-xs text-bambu-gray whitespace-nowrap"> {metadata.layerHeight} </span>
      {/if}
      {#if metadata.printer}
        <span class="text-xs text-bambu-gray whitespace-nowrap"> {metadata.printer} </span>
      {/if}
    </div>
  </button>
  <button
    onclick={(e) => {
      e.stopPropagation();
      onDuplicate();
    }}
    class="opacity-0 group-hover:opacity-100 text-bambu-gray hover:text-white transition-all p-1"
    title={t('profiles.presets.duplicate')}
  >
    <Copy class="w-4 h-4" />
  </button>
</div>
