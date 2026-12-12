<script lang="ts">
  import { NOZZLE_TEMPERATURE_OPTIONS } from './PrintersPageData';

  let {
    label,
    current,
    target,
    isActive,
    isPending,
    onSubmit,
    options = NOZZLE_TEMPERATURE_OPTIONS,
  }: {
    label: string;
    current?: number;
    target?: number;
    isActive: boolean;
    isPending?: boolean;
    onSubmit: (value: number) => void;
    options?: Array<{
      label: string;
      value: number;
    }>;
  } = $props();
  let customValue = $state.raw('');
  const submitCustom = () => {
    const value = Number(customValue);
    if (!Number.isFinite(value)) return;
    onSubmit(Math.min(320, Math.max(0, Math.round(value))));
  };
</script>

<div
  class={`rounded-lg border p-2 ${isActive ? 'border-amber-500/60 dark:border-amber-400/60 bg-amber-50 dark:bg-amber-400/10' : 'border-bambu-dark-tertiary bg-bambu-dark'}`}
>
  <div class="mb-1.5 flex items-center justify-between gap-2">
    <span class={`text-xs font-medium ${isActive ? 'text-amber-700 dark:text-amber-300' : 'text-white'}`}>
      {label}
    </span>
    <span class="text-[10px] text-bambu-gray">
      {Math.round(current ?? 0)}°C
      {target !== undefined ? ` / ${Math.round(target)}°` : ''}
    </span>
  </div>
  <div class="grid grid-cols-2 gap-1">
    {#each options as option}
      <button
        type="button"
        disabled={isPending}
        onclick={() => onSubmit(option.value)}
        class="h-7 rounded-md border border-bambu-dark-tertiary bg-bambu-dark-secondary px-1.5 text-[11px] font-medium text-white transition-colors hover:bg-bambu-dark-tertiary disabled:cursor-not-allowed disabled:opacity-50"
      >
        {option.label}
      </button>
    {/each}
  </div>
  <form
    class="mt-1.5 flex gap-1"
    onsubmit={(e) => {
      e.preventDefault();
      submitCustom();
    }}
  >
    <input
      type="number"
      min={0}
      max={320}
      step={1}
      value={customValue}
      oninput={(e) => (customValue = e.currentTarget.value)}
      placeholder="Custom"
      class="h-7 min-w-0 flex-1 rounded-md border border-bambu-dark-tertiary bg-bambu-dark-secondary px-1.5 text-[11px] text-white placeholder:text-bambu-gray/60 focus:border-bambu-green focus:outline-none"
    />
    <button
      type="submit"
      disabled={isPending || customValue.trim() === ''}
      class="h-7 rounded-md border border-bambu-dark-tertiary bg-bambu-dark-secondary px-2 text-[11px] font-medium text-white transition-colors hover:bg-bambu-dark-tertiary disabled:cursor-not-allowed disabled:opacity-50"
    >
      Set
    </button>
  </form>
</div>
