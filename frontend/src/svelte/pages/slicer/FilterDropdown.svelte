<script lang="ts">
  import { ChevronDown } from '@lucide/svelte';
  let {
    label,
    value,
    options,
    onChange,
  }: {
    label: string;
    value: string;
    options: { value: string; label: string; count?: number }[];
    onChange: (value: string) => void;
  } = $props();
  let isOpen = $state(false);
  const selectedOption = $derived(options.find((o) => o.value === value));
</script>

<svelte:window
  onkeydown={(e) => {
    if (e.key === 'Escape') isOpen = false;
  }}
/>
<div class="relative">
  <button
    onclick={() => (isOpen = !isOpen)}
    class="flex items-center gap-2 px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-sm text-white hover:border-bambu-gray-dark transition-colors"
  >
    <span class="text-bambu-gray">{label}:</span> <span>{selectedOption?.label || 'All'}</span>
    <ChevronDown class={`w-4 h-4 text-bambu-gray transition-transform ${isOpen ? 'rotate-180' : ''}`} />
  </button>
  {#if isOpen}
    <button
      type="button"
      aria-label={label}
      tabindex="-1"
      class="fixed inset-0 z-10"
      onclick={() => (isOpen = false)}
    ></button>
    <div
      class="absolute top-full left-0 mt-1 min-w-[160px] bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg shadow-xl z-20 py-1 max-h-60 overflow-y-auto"
    >
      {#each options as option (option.value)}
        <button
          onclick={() => {
            onChange(option.value);
            isOpen = false;
          }}
          class={`w-full px-3 py-2 text-left text-sm flex items-center justify-between hover:bg-bambu-dark-tertiary transition-colors ${
            value === option.value ? 'text-bambu-green' : 'text-white'
          }`}
        >
          <span>{option.label}</span>
          {#if option.count !== undefined}
            <span class="text-bambu-gray text-xs">{option.count}</span>
          {/if}
        </button>
      {/each}
    </div>
  {/if}
</div>
