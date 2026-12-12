<script lang="ts">
  import {
    DEFAULT_PREHEAT_FILAMENT_TARGETS,
    PREHEAT_FILAMENT_ORDER,
    parsePreheatFilamentTargets,
    serializePreheatFilamentTargets,
  } from '../../../utils/preheatFilamentTargets';
  import { t } from '../../i18n';

  interface Props {
    // JSON-encoded map; empty string means "use bundled defaults".
    value: string;
    onChange: (next: string) => void;
    disabled?: boolean;
  }

  let { value, onChange, disabled = false }: Props = $props();

  const map = $derived(parsePreheatFilamentTargets(value));

  const updateOne = (key: string, next: number) => {
    const clamped = Math.max(0, Math.min(60, Math.round(next)));
    const updated = { ...map, [key]: clamped };
    onChange(serializePreheatFilamentTargets(updated));
  };
</script>

<div class="grid grid-cols-1 sm:grid-cols-2 gap-x-3 gap-y-1.5">
  {#each PREHEAT_FILAMENT_ORDER as key}
    {@const current = map[key] ?? DEFAULT_PREHEAT_FILAMENT_TARGETS[key] ?? 0}
    {@const label =
      key === 'default' ? $t('settings.preheatFilamentTargetsDefaultRow', 'Other / unmapped') : key}
    <div class="flex items-center justify-between gap-2">
      <label
        for={`preheat-target-${key}`}
        class={`text-xs ${key === 'default' ? 'text-bambu-gray italic' : 'text-bambu-gray'}`}
      >
        {label}
        <span class="sr-only"> °C</span>
      </label>
      <div class="flex items-center gap-1">
        <input
          id={`preheat-target-${key}`}
          type="number"
          min={0}
          max={60}
          step={1}
          value={current}
          oninput={(e) => {
            if (e.currentTarget.value !== '') updateOne(key, e.currentTarget.valueAsNumber);
          }}
          onblur={(e) => {
            if (e.currentTarget.value === '') e.currentTarget.value = String(current);
          }}
          {disabled}
          class="w-16 px-2 py-1 bg-bambu-dark border border-bambu-dark-tertiary rounded text-white text-xs text-right focus:outline-none focus:border-bambu-green disabled:opacity-50"
        />
        <span aria-hidden="true" class="text-xs text-bambu-gray">°C</span>
      </div>
    </div>
  {/each}
</div>
