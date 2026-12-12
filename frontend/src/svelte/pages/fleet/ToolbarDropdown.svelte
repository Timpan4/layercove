<script lang="ts" generics="T extends string">
  import { backdrop, dismissOnEscape } from './dom';

  import { ChevronDown } from '@lucide/svelte';
  import { type ToolbarDropdownOption } from './PrintersPageData';

  let {
    id,
    value,
    options,
    onChange,
    fullWidth = false,
  }: {
    id?: string;
    value: T;
    options: ToolbarDropdownOption<T>[];
    onChange: (value: T) => void;
    fullWidth?: boolean;
  } = $props();
  let trigger = $state<HTMLButtonElement>();
  function dismiss() {
    isOpen = false;
    trigger?.focus();
  }
  let isOpen = $state.raw(false);
  const selectedOption = $derived(options.find((option) => option.value === value) ?? options[0]);
</script>

<div use:dismissOnEscape={isOpen ? dismiss : undefined} class={`relative ${fullWidth ? 'w-full min-w-0' : ''}`}>
  <button
    bind:this={trigger}
    {id}
    aria-expanded={isOpen}
    type="button"
    onclick={() => (isOpen = !isOpen)}
    class={`h-8 px-2 rounded-lg border bg-bambu-dark border-bambu-dark-tertiary text-white text-sm font-medium transition-colors hover:bg-bambu-dark-tertiary focus:outline-none focus:border-bambu-green flex items-center justify-between gap-2 ${fullWidth ? 'w-full' : 'min-w-28'}`}
  >
    <span class="truncate">{selectedOption?.label}</span>
    <ChevronDown class={`w-4 h-4 text-bambu-gray transition-transform ${isOpen ? 'rotate-180' : ''}`} />
  </button>

  {#if isOpen}
    <div class="fixed inset-0 z-10" use:backdrop={() => (isOpen = false)}></div>
    <div
      class="absolute left-0 top-full z-20 mt-1 min-w-full rounded-lg border border-bambu-dark-tertiary bg-bambu-dark-secondary py-1 shadow-xl"
    >
      {#each options as option (option.value)}
        <button
          type="button"
          onclick={() => {
            onChange(option.value);
            dismiss();
          }}
          class={`w-full px-3 py-2 text-left text-sm transition-colors hover:bg-bambu-dark-tertiary ${option.value === value ? 'text-bambu-green' : 'text-white'}`}
        >
          {option.label}
        </button>
      {/each}
    </div>
  {/if}
</div>
