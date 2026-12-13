<script lang="ts">
  import { Circle, RotateCcw, Palette } from '@lucide/svelte';
  import { t } from '../../i18n';
  import type { api } from '../../../api/client';
  import { getColorName } from '../../../utils/colors';
  import { canonicalFilamentType } from '../../../utils/amsHelpers';
  import type { FilamentReqsData } from './types';
  import type { Overrides } from './dispatch';
  import type { filamentLabels } from './filamentLabels.svelte';

  let { filaments, available, labels, overrides = $bindable(), force = $bindable() }: {
    filaments: FilamentReqsData['filaments'];
    available: Awaited<ReturnType<typeof api.getAvailableFilaments>>;
    labels: ReturnType<typeof filamentLabels>;
    overrides: Overrides;
    force: Record<number, boolean>;
  } = $props();

  function handleChange(id: number, value: string) {
    if (!value) delete overrides[id];
    else {
      const [type, color] = value.split('|');
      overrides[id] = { type, color };
    }
  }
</script>

<div class="mb-4">
  <div class="flex items-center gap-2 text-sm text-bambu-gray mb-2">
    <span>{$t('printModal.filamentOverride')}</span>
  </div>
  <p class="text-xs text-bambu-gray mb-2">{$t('printModal.filamentOverrideHint')}</p>
  <div class="bg-bambu-dark rounded-lg p-3 space-y-2">
    {#each filaments as req, index (req.slot_id)}
      {@const override = overrides[req.slot_id]}
      {@const compatible = available.filter(f => canonicalFilamentType(f.type) === canonicalFilamentType(req.type)
        && (req.nozzle_id == null || f.extruder_id == null || f.extruder_id === req.nozzle_id))}
      {@const { resolvedName, colorLabel } = labels(index) ?? { resolvedName: req.type, colorLabel: getColorName(req.color) }}
      <div class="space-y-1">
        <div
          class="grid items-center gap-2 text-xs"
          style="grid-template-columns:16px minmax(70px,1fr) auto minmax(0,2fr) 20px"
        >
          <span title={`${$t('printModal.originalFilament')}: ${resolvedName} - ${colorLabel}`}>
            <Circle class="w-3 h-3" fill={req.color} stroke={req.color} />
          </span>
          <span class="text-white truncate">
            {resolvedName} <span class="text-bambu-gray">({req.used_grams}g)</span>
          </span>
          <span class="text-bambu-gray">→</span>
          <select aria-label={`${resolvedName} · ${req.slot_id}`}
            value={override ? `${override.type}|${override.color}` : ''}
            onchange={(e) => handleChange(req.slot_id, e.currentTarget.value)}
            disabled={compatible.length === 0}
            class={`flex-1 px-2 py-1 rounded border text-xs bg-bambu-dark-secondary focus:outline-none focus:ring-1 focus:ring-bambu-green ${
              override
                ? 'border-blue-500/50 dark:border-blue-400/50 text-blue-700 dark:text-blue-400'
                : 'border-bambu-gray/30 text-bambu-gray'
            }`}
          >
            <option value="" class="bg-bambu-dark text-bambu-gray">
              {$t('printModal.originalFilament')}: {resolvedName} ({colorLabel})
            </option>
            {#each compatible as f}
              <option
                value={`${f.type}|${f.color}`}
                class="bg-bambu-dark text-white"
              >
                {f.tray_sub_brands || f.type} ({getColorName(f.color)})
              </option>
            {/each}
          </select>
          {#if override}
            <button
              type="button"
              onclick={() => handleChange(req.slot_id, '')}
              class="text-bambu-gray hover:text-white transition-colors"
              title={$t('printModal.resetToOriginal')}
            >
              <RotateCcw class="w-3 h-3" />
            </button>
          {:else}
            <span class="w-3"></span>
          {/if}
        </div>
        <label class="inline-flex items-center gap-1.5 text-xs text-bambu-gray cursor-pointer select-none pl-5">
          <input
            type="checkbox"
            bind:checked={force[req.slot_id]}
            class="accent-bambu-green w-3 h-3"
          />
          <Palette class="w-3 h-3" />
          {$t('printModal.forceColorMatch')}
        </label>
      </div>
    {/each}
  </div>
</div>
