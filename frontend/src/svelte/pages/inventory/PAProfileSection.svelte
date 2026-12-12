<script lang="ts">
  import { ChevronDown, ChevronRight, Sparkles } from '@lucide/svelte';
  import { type CalibrationProfile, type PAProfileSectionProps } from '../../../components/spool-form/types';
  import { isMatchingCalibration } from '../../../components/spool-form/utils';
  import { t as translations } from '../../i18n';

  let {
    formData,
    printersWithCalibrations,
    selectedProfiles,
    setSelectedProfiles,
    expandedPrinters,
    setExpandedPrinters,
  }: PAProfileSectionProps = $props();
  const t = $derived($translations);
  const togglePrinterExpanded = (printerId: string) => {
    setExpandedPrinters((prev) => {
      const next = new Set(prev);
      if (next.has(printerId)) next.delete(printerId);
      else next.add(printerId);
      return next;
    });
  };
  const toggleProfileSelected = (printerId: string, caliIdx: number, extruderId?: number | null) => {
    const key = `${printerId}:${caliIdx}:${extruderId ?? 'null'}`;
    const printerNozzleKey = `${printerId}:${extruderId ?? 'null'}`;

    setSelectedProfiles((prev) => {
      const next = new Set(prev);
      if (next.has(key)) {
        next.delete(key);
      } else {
        // Remove existing profile for same printer/nozzle
        for (const existingKey of Array.from(next)) {
          const parts = existingKey.split(':');
          const existingPrinterNozzle = `${parts[0]}:${parts[2]}`;
          if (existingPrinterNozzle === printerNozzleKey) {
            next.delete(existingKey);
          }
        }
        next.add(key);
      }
      return next;
    });
  };
  // Auto-select best matching profiles
  const autoSelectProfiles = () => {
    const newSelection = new Set<string>();

    for (const { printer, calibrations } of printersWithCalibrations) {
      if (!printer.connected) continue;

      const matchingCals = calibrations.filter((cal) => isMatchingCalibration(cal, formData));

      // Group by extruder
      const byExtruder = new Map<string, CalibrationProfile[]>();
      for (const cal of matchingCals) {
        const extKey = `${cal.extruder_id ?? 'null'}`;
        if (!byExtruder.has(extKey)) byExtruder.set(extKey, []);
        byExtruder.get(extKey)!.push(cal);
      }

      // Select best (highest K) for each extruder
      for (const [extKey, cals] of byExtruder) {
        if (cals.length > 0) {
          const sorted = [...cals].sort((a, b) => b.k_value - a.k_value);
          const best = sorted[0];
          newSelection.add(`${printer.id}:${best.cali_idx}:${extKey}`);
        }
      }
    }

    setSelectedProfiles(newSelection);
  };
  // Count total matching profiles
  const totalMatching = $derived(
    printersWithCalibrations.reduce((sum, { printer, calibrations }) => {
      if (!printer.connected) return sum;
      return sum + calibrations.filter((cal) => isMatchingCalibration(cal, formData)).length;
    }, 0),
  );
</script>

{#if !formData.material}<div class="p-6 bg-bambu-dark rounded-lg text-center">
    <p class="text-bambu-gray">
      {t('inventory.selectMaterialFirst')}
    </p>
  </div>{:else if printersWithCalibrations.length === 0}<div class="p-6 bg-bambu-dark rounded-lg text-center">
    <p class="text-bambu-gray">
      {t('inventory.noPrintersConfigured')}
    </p>
  </div>{:else}{#snippet renderProfile(
    printer: { id: number },
    cal: CalibrationProfile,
  )}{@const key = `${printer.id}:${cal.cali_idx}:${cal.extruder_id ?? 'null'}`}
    {@const isSelected = selectedProfiles.has(key)}
    <label
      class={`flex items-center gap-3 p-3 rounded-lg cursor-pointer transition-all border ${
        isSelected
          ? 'bg-bambu-green/10 border-bambu-green/30'
          : 'bg-bambu-dark border-transparent hover:bg-bambu-dark/80'
      }`}
    >
      <input
        type="checkbox"
        checked={isSelected}
        onchange={() => toggleProfileSelected(String(printer.id), cal.cali_idx, cal.extruder_id)}
        class="w-4 h-4 rounded border-bambu-dark-tertiary text-bambu-green focus:ring-bambu-green"
      />
      <div class="flex-1 min-w-0">
        <span class={`text-sm font-medium ${isSelected ? 'text-bambu-green' : 'text-white'}`}>
          {cal.name || cal.filament_id}
        </span>
      </div>
      <div class="flex items-center gap-2 shrink-0">
        <span class="text-xs font-mono px-2 py-0.5 rounded bg-bambu-dark text-bambu-gray">
          K={cal.k_value.toFixed(3)}
        </span>
      </div>
    </label>{/snippet}
  <div class="space-y-4">
    <div class="flex items-center justify-between">
      <p class="text-xs text-bambu-gray">
        {t('inventory.matchingFilter')}: {formData.brand || t('inventory.anyBrand')} / {formData.material} / {formData.subtype ||
          t('inventory.anyVariant')}
      </p>
      {#if totalMatching > 0}<button
          type="button"
          onclick={autoSelectProfiles}
          class="flex items-center gap-1.5 px-2 py-1 text-xs bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-bambu-gray hover:text-white hover:border-bambu-green transition-colors"
        >
          <Sparkles class="w-3.5 h-3.5" />
          {t('inventory.autoSelect')} ({totalMatching})
        </button>{/if}
    </div>

    <div class="space-y-3">
      {#each printersWithCalibrations as { printer, calibrations }}
        {@const isExpanded = expandedPrinters.has(String(printer.id))}
        {@const matchingCals = calibrations.filter((cal) => isMatchingCalibration(cal, formData))}
        {@const matchingCount = matchingCals.length}
        {@const isMultiNozzle = matchingCals.some(
          (cal) => cal.extruder_id !== undefined && cal.extruder_id !== null && cal.extruder_id > 0,
        )}
        {@const leftNozzleCals = matchingCals.filter((cal) => cal.extruder_id === 1)}
        {@const rightNozzleCals = matchingCals.filter(
          (cal) => cal.extruder_id === 0 || cal.extruder_id === undefined || cal.extruder_id === null,
        )}
        <div class="border border-bambu-dark-tertiary rounded-lg overflow-hidden">
          <button
            type="button"
            onclick={() => togglePrinterExpanded(String(printer.id))}
            class="w-full px-4 py-3 flex items-center justify-between bg-bambu-dark-secondary hover:bg-bambu-dark-tertiary transition-colors"
          >
            <div class="flex items-center gap-3">
              {#if isExpanded}<ChevronDown class="w-4 h-4 text-bambu-gray" />{:else}<ChevronRight
                  class="w-4 h-4 text-bambu-gray"
                />{/if}
              <span class="font-medium text-white">
                {printer.name}
              </span>
              {#if matchingCount > 0}<span
                  class="text-xs px-2 py-0.5 rounded-full bg-bambu-green/20 text-bambu-green"
                >
                  {matchingCount}
                  {matchingCount !== 1 ? t('inventory.matches') : t('inventory.match')}
                </span>{:else}<span
                  class="text-xs px-2 py-0.5 rounded-full bg-bambu-dark-tertiary text-bambu-gray"
                >
                  {t('inventory.noMatches')}
                </span>{/if}
            </div>
            <span
              class={`text-xs px-2 py-1 rounded-full ${
                printer.connected ? 'bg-green-500/20 text-green-500' : 'bg-bambu-gray/20 text-bambu-gray'
              }`}
            >
              {printer.connected ? t('inventory.connected') : t('inventory.offline')}
            </span>
          </button>

          {#if isExpanded}<div class="px-4 py-3 space-y-3 bg-bambu-dark border-t border-bambu-dark-tertiary">
              {#if !printer.connected}<p class="text-sm text-bambu-gray italic py-2">
                  {t('inventory.printerOffline')}
                </p>{:else if matchingCount === 0}<p class="text-sm text-bambu-gray italic py-2">
                  {t('inventory.noKProfilesMatch')}
                </p>{:else if isMultiNozzle}
                {#if leftNozzleCals.length > 0}<div class="space-y-2">
                    <p class="text-xs font-medium text-bambu-gray uppercase tracking-wide">
                      {t('inventory.leftNozzle')}
                    </p>
                    <div class="space-y-2">
                      {#each leftNozzleCals as cal}
                        {@render renderProfile(printer, cal)}
                      {/each}
                    </div>
                  </div>{/if}
                {#if rightNozzleCals.length > 0}<div class="space-y-2">
                    <p class="text-xs font-medium text-bambu-gray uppercase tracking-wide">
                      {t('inventory.rightNozzle')}
                    </p>
                    <div class="space-y-2">
                      {#each rightNozzleCals as cal}
                        {@render renderProfile(printer, cal)}
                      {/each}
                    </div>
                  </div>{/if}
              {:else}<div class="space-y-2">
                  {#each matchingCals as cal}
                    {@render renderProfile(printer, cal)}
                  {/each}
                </div>{/if}
            </div>{/if}
        </div>
      {/each}
    </div>

    {#if selectedProfiles.size > 0}<div class="p-3 bg-bambu-green/10 border border-bambu-green/30 rounded-lg">
        <p class="text-sm text-white">
          <span class="font-semibold">{selectedProfiles.size}</span>
          {t('inventory.profilesSelected')}
        </p>
      </div>{/if}
  </div>{/if}
