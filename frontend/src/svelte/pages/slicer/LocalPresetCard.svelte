<script lang="ts">
  import { Trash2, ChevronDown, ChevronUp } from '@lucide/svelte';
  import { type LocalPreset } from '../../../api/client';
  import { t } from '../../i18n';
  import { hasPermission } from '../../auth.svelte';
  import { FILAMENT_TYPE_COLORS, parseMaterialFromName, parseVendorFromName } from './localProfiles';
  import Card from './Card.svelte';
  import CardContent from './CardContent.svelte';
  let {
    preset,
    onDelete,
    onExpand,
    isExpanded,
  }: {
    preset: LocalPreset;
    onDelete: (id: number) => void;
    onExpand: (id: number | null) => void;
    isExpanded: boolean;
  } = $props();
  // Resolve material type: DB field → parse from name
  const material = $derived(preset.filament_type || parseMaterialFromName(preset.name));
  // Resolve vendor: DB field → parse from name
  const vendor = $derived(preset.filament_vendor || parseVendorFromName(preset.name));
  // Parse colour for swatch — try explicit colour, then fall back to material type
  const { colourHex, hasExplicitColour } = $derived.by(() => {
    let colourHex: string | null = null;
    let hasExplicitColour = false;
    if (preset.default_filament_colour) {
      try {
        const parsed = JSON.parse(preset.default_filament_colour);
        const raw = Array.isArray(parsed) ? parsed[0] : parsed;
        if (typeof raw === 'string' && /^#?[0-9a-fA-F]{6,8}$/.test(raw.replace('#', ''))) {
          colourHex = raw.replace('#', '').slice(0, 6);
          hasExplicitColour = true;
        }
      } catch {
        const raw = preset.default_filament_colour;
        if (/^#?[0-9a-fA-F]{6,8}$/.test(raw.replace('#', ''))) {
          colourHex = raw.replace('#', '').slice(0, 6);
          hasExplicitColour = true;
        }
      }
    }
    if (!colourHex && material) {
      colourHex = FILAMENT_TYPE_COLORS[material.toUpperCase()] || null;
    }
    return { colourHex, hasExplicitColour };
  });
</script>

<Card
  className="bg-bambu-dark border-bambu-dark-tertiary hover:border-bambu-dark-tertiary/80 transition-colors"
>
  <CardContent className="p-3">
    <div class="flex items-start justify-between gap-2">
      <div class="flex-1 min-w-0">
        <div class="flex items-center gap-2 mb-1">
          {#if preset.preset_type === 'filament'}
            <div
              class={`w-4 h-4 rounded-full border border-black/20 flex-shrink-0 ${
                !hasExplicitColour && !colourHex ? 'opacity-25' : !hasExplicitColour ? 'opacity-50' : ''
              }`}
              style:background-color={colourHex ? '#' + colourHex : '#666'}
            ></div>
          {/if} <span class="text-sm font-medium text-white truncate">{preset.name}</span>
        </div>
        <div class="flex items-center gap-2 flex-wrap">
          {#if material}
            <span class="text-xs px-1.5 py-0.5 rounded bg-bambu-green/20 text-bambu-green"> {material} </span>
          {/if}
          {#if vendor}
            <span class="text-xs text-bambu-gray">{vendor}</span>
          {/if}
          <span
            class="text-xs px-1.5 py-0.5 rounded bg-blue-100 dark:bg-blue-500/20 text-blue-700 dark:text-blue-400"
          >
            {$t('profiles.localProfiles.badge')}
          </span>
        </div>
      </div>
      <div class="flex items-center gap-1 flex-shrink-0">
        {#if hasPermission('settings:update')}
          <button
            onclick={() => onDelete(preset.id)}
            class="p-1 text-bambu-gray hover:text-red-600 dark:hover:text-red-400 transition-colors"
            title={$t('profiles.localProfiles.delete')}
          >
            <Trash2 class="w-3.5 h-3.5" />
          </button>
        {/if}
        <button
          onclick={() => onExpand(isExpanded ? null : preset.id)}
          class="p-1 text-bambu-gray hover:text-white transition-colors"
        >
          {#if isExpanded}
            <ChevronUp class="w-3.5 h-3.5" />
          {:else}
            <ChevronDown class="w-3.5 h-3.5" />
          {/if}
        </button>
      </div>
    </div>
    {#if isExpanded}
      <div class="mt-3 pt-3 border-t border-bambu-dark-tertiary text-xs space-y-1.5">
        {#if material}
          <div class="flex justify-between">
            <span class="text-bambu-gray">{$t('profiles.localProfiles.filamentType')}</span>
            <span class="text-white">{material}</span>
          </div>
        {/if}
        {#if vendor}
          <div class="flex justify-between">
            <span class="text-bambu-gray">{$t('profiles.localProfiles.vendor')}</span>
            <span class="text-white">{vendor}</span>
          </div>
        {/if}
        {#if preset.nozzle_temp_min != null && preset.nozzle_temp_max != null}
          <div class="flex justify-between">
            <span class="text-bambu-gray">{$t('profiles.localProfiles.nozzleTemp')}</span>
            <span class="text-white">{preset.nozzle_temp_min}–{preset.nozzle_temp_max}°C</span>
          </div>
        {/if}
        {#if preset.filament_cost}
          <div class="flex justify-between">
            <span class="text-bambu-gray">{$t('profiles.localProfiles.cost')}</span>
            <span class="text-white">{preset.filament_cost}</span>
          </div>
        {/if}
        {#if preset.filament_density}
          <div class="flex justify-between">
            <span class="text-bambu-gray">{$t('profiles.localProfiles.density')}</span>
            <span class="text-white">{preset.filament_density} g/cm³</span>
          </div>
        {/if}
        {#if preset.pressure_advance}
          <div class="flex justify-between">
            <span class="text-bambu-gray">{$t('profiles.localProfiles.pressureAdvance')}</span>
            <span class="text-white">{preset.pressure_advance}</span>
          </div>
        {/if}
        {#if preset.compatible_printers}
          <div class="flex justify-between">
            <span class="text-bambu-gray">{$t('profiles.localProfiles.compatiblePrinters')}</span>
            <span class="text-white truncate ml-2">
              {(() => {
                try {
                  return JSON.parse(preset.compatible_printers).join(', ');
                } catch {
                  return preset.compatible_printers;
                }
              })()}
            </span>
          </div>
        {/if}
        {#if preset.inherits && preset.inherits !== preset.name}
          <div class="flex justify-between">
            <span class="text-bambu-gray">{$t('profiles.localProfiles.inheritsFrom')}</span>
            <span class="text-white truncate ml-2">{preset.inherits}</span>
          </div>
        {/if}
        <div class="flex justify-between">
          <span class="text-bambu-gray">{$t('profiles.localProfiles.source')}</span>
          <span class="text-white capitalize">{preset.source}</span>
        </div>
      </div>
    {/if}
  </CardContent>
</Card>
