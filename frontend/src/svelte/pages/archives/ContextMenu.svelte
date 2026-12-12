<script lang="ts" module>
  import type { Pencil } from '@lucide/svelte';

  export interface ContextMenuItem {
    label: string;
    icon?: typeof Pencil;
    color?: string;
    onClick: () => void;
    disabled?: boolean;
    danger?: boolean;
    title?: string;
    divider?: boolean;
    submenu?: ContextMenuItem[];
    submenuSearchPlaceholder?: string;
  }
</script>

<script lang="ts">
  import { ChevronRight, ChevronLeft, Search } from '@lucide/svelte';
  import { onMount, tick } from 'svelte';
  import { t } from '../../i18n';

  let {
    items,
    x,
    y,
    onClose,
  }: {
    items: ContextMenuItem[];
    x: number;
    y: number;
    onClose: () => void;
  } = $props();

  let panel = $state<HTMLDivElement>();
  let left = $state(0);
  let top = $state(0);
  let submenu = $state.raw<ContextMenuItem>();
  let search = $state('');
  const visible = $derived(
    submenu?.submenu?.filter((item) => item.label.toLowerCase().includes(search.trim().toLowerCase())) ??
      items,
  );

  function position() {
    if (!panel) return;
    left = Math.max(8, Math.min(x, innerWidth - panel.offsetWidth - 8));
    top = Math.max(8, Math.min(y, innerHeight - panel.offsetHeight - 8));
  }

  onMount(() => {
    if (!panel) return;
    position();
    const observer = new ResizeObserver(position);
    observer.observe(panel);
    panel.querySelector<HTMLButtonElement>('button:enabled')?.focus({ preventScroll: true });
    return () => observer.disconnect();
  });

  async function changeMenu(next?: ContextMenuItem) {
    submenu = next;
    search = '';
    await tick();
    const first =
      panel?.querySelector<HTMLElement>('input') ?? panel?.querySelector<HTMLElement>('button:enabled');
    first?.focus();
  }

  function activate(item: ContextMenuItem) {
    if (item.disabled) return;
    if (item.submenu) {
      void changeMenu(item);
      return;
    }
    onClose();
    item.onClick();
  }

  function keydown(event: KeyboardEvent) {
    if (!panel) return;
    if (event.key === 'Escape' || (event.key === 'ArrowLeft' && submenu)) {
      event.preventDefault();
      event.stopPropagation();
      if (submenu) void changeMenu();
      else onClose();
    } else if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
      event.preventDefault();
      const controls = [...panel.querySelectorAll<HTMLButtonElement>('button:enabled')];
      const index = controls.findIndex((control) => control === document.activeElement);
      controls[(index + (event.key === 'ArrowDown' ? 1 : -1) + controls.length) % controls.length]?.focus();
    }
  }
</script>

<svelte:window
  onresize={position}
  onpointerdown={(event) => {
    if (event.target instanceof Node && !panel?.contains(event.target)) onClose();
  }}
/>

<div
  bind:this={panel}
  data-archive-context
  role="presentation"
  onkeydown={keydown}
  class="fixed z-50 w-64 max-w-[calc(100vw-16px)] max-h-[calc(100dvh-16px)] overflow-y-auto rounded-lg bg-bambu-dark-secondary border border-bambu-dark-tertiary shadow-xl py-1"
  style:left={left + 'px'}
  style:top={top + 'px'}
>
  {#if submenu}
    <button class="flex items-center px-3 py-2 gap-2 text-white" onclick={() => changeMenu()}>
      <ChevronLeft class="w-4 h-4" />
      {submenu.label}
    </button>
    {#if submenu.submenuSearchPlaceholder}
      <div class="flex items-center gap-2 px-3 py-2">
        <Search class="w-4 h-4 text-bambu-gray" />
        <input
          bind:value={search}
          placeholder={submenu.submenuSearchPlaceholder}
          class="bg-bambu-dark text-sm text-white rounded px-2 py-1 min-w-0"
          onkeydown={(event) => {
            if (event.key === 'Enter') {
              const first = visible.find((item) => !item.disabled);
              if (first) activate(first);
            }
          }}
        />
      </div>
    {/if}
  {/if}
  {#each visible as item}
    {#if item.divider}
      <div class="h-px bg-bambu-dark-tertiary my-1"></div>
    {:else}
      <button
        onclick={() => activate(item)}
        disabled={item.disabled}
        title={item.title}
        class={[
          'w-full flex items-center gap-2 px-3 py-2 text-left text-sm hover:bg-bambu-dark-tertiary disabled:opacity-50 disabled:cursor-not-allowed',
          item.danger ? 'text-red-600 dark:text-red-400' : 'text-white',
        ]}
      >
        {#if item.icon}<item.icon class="w-4 h-4 shrink-0" />{/if}
        {#if item.color}<span class="w-3 h-3 rounded-full shrink-0" style:background-color={item.color}
          ></span>{/if}
        <span class="flex-1 truncate">{item.label}</span>
        {#if item.submenu}<ChevronRight class="w-4 h-4" />{/if}
      </button>
    {/if}
  {:else}
    <p class="px-3 py-2 text-sm text-bambu-gray">{$t('archives.menu.noProjectsAvailable')}</p>
  {/each}
</div>
