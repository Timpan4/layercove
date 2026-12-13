<script lang="ts">
  import { MoreHorizontal } from '@lucide/svelte';
  import type { Snippet } from 'svelte';
  let { label, children }: { label: string; children: Snippet } = $props();
  let open = $state(false);
  let wrapperRef = $state<HTMLDivElement | null>(null);
  let triggerRef = $state<HTMLButtonElement | null>(null);
  let menuRef = $state<HTMLDivElement | null>(null);
  const menuId = $props.id();
  function enabledMenuItems(menu: HTMLElement | null): HTMLElement[] {
    return Array.from(menu?.querySelectorAll<HTMLElement>('[role="menuitem"]:not(:disabled)') ?? []);
  }
  $effect(() => {
    if (!open) return;
    enabledMenuItems(menuRef)[0]?.focus();

    const handlePointerDown = (event: PointerEvent) => {
      if (!wrapperRef?.contains(event.target as Node)) open = false;
    };
    document.addEventListener('pointerdown', handlePointerDown);
    return () => document.removeEventListener('pointerdown', handlePointerDown);
  });

  const handleKeyDown = (event: KeyboardEvent) => {
    const items = enabledMenuItems(menuRef);
    const current = items.indexOf(document.activeElement as HTMLElement);
    if (event.key === 'ArrowDown') {
      event.preventDefault();
      items[(current + 1) % items.length]?.focus();
    } else if (event.key === 'ArrowUp') {
      event.preventDefault();
      items[(current - 1 + items.length) % items.length]?.focus();
    } else if (event.key === 'Escape') {
      event.preventDefault();
      open = false;
      triggerRef?.focus();
    } else if (event.key === 'Tab') {
      open = false;
    }
  };
</script>

<div bind:this={wrapperRef} class="relative">
  <button
    bind:this={triggerRef}
    type="button"
    aria-haspopup="menu"
    aria-expanded={open}
    aria-controls={open ? menuId : undefined}
    onclick={() => (open = !open)}
    class="inline-flex items-center justify-center gap-2 px-4 py-2 min-h-[44px] md:min-h-0 text-sm font-medium rounded-lg bg-bambu-dark-tertiary hover:bg-bambu-gray-dark text-white transition-colors focus:outline-none focus:ring-2 focus:ring-bambu-gray focus:ring-offset-2 focus:ring-offset-bambu-dark"
  >
    <MoreHorizontal class="w-4 h-4" />
    {label}
  </button>
  {#if open}<div
      bind:this={menuRef}
      id={menuId}
      role="menu"
      tabindex="-1"
      aria-label={label}
      onkeydown={handleKeyDown}
      onclick={() => {
        open = false;
        triggerRef?.focus();
      }}
      class="absolute right-0 z-30 mt-1 flex w-52 flex-col gap-0.5 rounded-lg border border-bambu-dark-tertiary bg-bambu-dark-secondary p-1 shadow-lg"
    >
      {@render children()}
    </div>{/if}
</div>
