<script lang="ts">
  import { untrack } from 'svelte';
  import { Settings, ChevronDown, ChevronUp, Flame } from '@lucide/svelte';
  import { t } from '../../i18n';
  import type { PrintOptions, PreheatOverride } from './types';

  let { options = $bindable(), defaultExpanded, dualNozzle }: {
    options: PrintOptions;
    defaultExpanded: boolean;
    dualNozzle: boolean;
  } = $props();
  let expanded = $state(untrack(() => defaultExpanded));
  const preheat: PreheatOverride[] = ['inherit', 'on', 'off'];
  const toggles = $derived([
    { key: 'bed_levelling', label: $t('settings.defaultBedLevelling'), desc: $t('settings.defaultBedLevellingDesc') },
    { key: 'flow_cali', label: $t('settings.defaultFlowCali'), desc: $t('settings.defaultFlowCaliDesc') },
    { key: 'vibration_cali', label: $t('settings.defaultVibrationCali'), desc: $t('settings.defaultVibrationCaliDesc') },
    { key: 'layer_inspect', label: $t('settings.defaultLayerInspect'), desc: $t('settings.defaultLayerInspectDesc') },
    { key: 'timelapse', label: $t('settings.defaultTimelapse'), desc: $t('settings.defaultTimelapseDesc') },
    { key: 'nozzle_offset_cali', label: $t('settings.defaultNozzleOffsetCali'), desc: $t('settings.defaultNozzleOffsetCaliDesc') },
  ] as const);

  function setPreheat(value: PreheatOverride) {
    options.preheat_override = value;
    if (value === 'off') options.preheat_chamber_target_override = null;
  }
</script>

<div class="mb-4">
  <button type="button" aria-expanded={expanded} onclick={() => expanded = !expanded}
    class="flex items-center gap-2 text-sm text-bambu-gray hover:text-white transition-colors w-full">
    <Settings class="w-4 h-4" />
    <span>{$t('queue.bulkEdit.printOptions')}</span>
    {#if expanded}<ChevronUp class="w-4 h-4 ml-auto" />{:else}<ChevronDown class="w-4 h-4 ml-auto" />{/if}
  </button>
  {#if expanded}
    <div class="mt-2 bg-bambu-dark rounded-lg p-3 space-y-2">
      {#each toggles as { key, label, desc } (key)}
        {#if key !== 'nozzle_offset_cali' || dualNozzle}
          <label class="flex items-center justify-between cursor-pointer group">
            <span>
              <span class="text-sm text-white">{label}</span>
              <span class="block text-xs text-bambu-gray">{desc}</span>
            </span>
            <input type="checkbox" class="peer sr-only" bind:checked={options[key]} />
            <span class="relative w-10 h-5 shrink-0 rounded-full transition-colors peer-focus-visible:ring-2 {options[key] ? 'bg-bambu-green' : 'bg-bambu-dark-tertiary'}">
              <span class="absolute top-0.5 w-4 h-4 rounded-full bg-white transition-transform {options[key] ? 'translate-x-5' : 'translate-x-0.5'}"></span>
            </span>
          </label>
        {/if}
      {/each}
      <div class="pt-2 mt-1 border-t border-bambu-dark-tertiary/60">
        <div class="flex items-center gap-2 mb-1.5">
          <Flame class="w-3.5 h-3.5 text-amber-600 dark:text-amber-400" />
          <span class="text-sm text-white">{$t('settings.preheatTitle', 'Preheat & Heat Soak')}</span>
        </div>
        <p class="text-xs text-bambu-gray mb-2">
          {$t('settings.preheatPerItemDesc', 'Heat the bed and chamber before this print starts. Defaults to the global Settings → Workflow toggle.')}
        </p>
        <div class="flex gap-1.5 mb-2">
          {#each preheat as opt}
            <button
              type="button"
              onclick={() => setPreheat(opt)}
              class={`flex-1 px-2 py-1.5 text-xs rounded transition-colors ${
                options.preheat_override === opt
                  ? 'bg-bambu-green text-white'
                  : 'bg-bambu-dark-tertiary text-bambu-gray hover:text-white'
              }`}
            >
              {$t(`settings.preheatOverride_${opt}`, opt === 'inherit' ? 'Inherit' : opt === 'on' ? 'On' : 'Off')}
            </button>
          {/each}
        </div>
        {#if options.preheat_override !== 'off'}
          <div class="flex items-center gap-2">
            <label for="chamberTarget" class="text-xs text-bambu-gray flex-1">
              {$t('settings.preheatTargetOverride', 'Chamber target override (°C, blank = filament default)')}
            </label>
            <input
              id="chamberTarget" type="number"
              min={0}
              max={60}
              step={1}
              value={options.preheat_chamber_target_override ?? ''}
              oninput={e => options.preheat_chamber_target_override = e.currentTarget.value === '' ? null : e.currentTarget.valueAsNumber}
              placeholder="—"
              class="w-16 px-2 py-1 bg-bambu-dark-tertiary border border-bambu-dark-tertiary rounded text-white text-xs text-right focus:outline-none focus:border-bambu-green"
            />
          </div>
        {/if}
      </div>
    </div>
  {/if}
</div>
