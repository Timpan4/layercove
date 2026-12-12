<script lang="ts">
  import { backdrop, dismissOnEscape } from './dom';

  import { type Snippet } from 'svelte';

  let {
    label,
    icon,
    children,
  }: {
    label: string;
    icon: Snippet;
    children: Snippet;
  } = $props();
  let trigger = $state<HTMLButtonElement>();
  function dismiss() {
    isOpen = false;
    trigger?.focus();
  }
  let isOpen = $state.raw(false);
</script>

<div use:dismissOnEscape={isOpen ? dismiss : undefined} class="relative">
  <button
    bind:this={trigger}
    type="button"
    onclick={() => (isOpen = !isOpen)}
    class="h-8 w-8 rounded-lg border bg-bambu-dark border-bambu-dark-tertiary text-white hover:bg-bambu-dark-tertiary transition-colors flex items-center justify-center"
    aria-expanded={isOpen}
    aria-label={label}
    title={label}
  >
    {@render icon?.()}
  </button>

  {#if isOpen}
    <div class="fixed inset-0 z-10" use:backdrop={() => (isOpen = false)}></div>
    <div
      class="absolute right-0 top-full z-20 mt-1 min-w-40 rounded-lg border border-bambu-dark-tertiary bg-bambu-dark-secondary p-2 shadow-xl"
    >
      {@render children?.()}
    </div>
  {/if}
</div>
