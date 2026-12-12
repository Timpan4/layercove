<script lang="ts">
  import { Check, ChevronDown } from '@lucide/svelte';

  type DropdownOption = { value: string; label: string; group?: string };
  let {
    value,
    onChange,
    options,
    icon: Icon,
    ariaLabel,
  }: {
    value: string;
    onChange: (value: string) => void;
    options: DropdownOption[];
    icon: typeof Check;
    ariaLabel: string;
  } = $props();
  let open = $state(false);
  let trigger = $state<HTMLButtonElement>();
  function close() {
    open = false;
    trigger?.focus();
  }

  function keyboard(event: KeyboardEvent) {
    if (!['ArrowDown', 'ArrowUp', 'Home', 'End'].includes(event.key)) return;
    event.preventDefault();
    if (!open) {
      open = true;
      return;
    }
    const choices = Array.from(ref?.querySelectorAll<HTMLButtonElement>('[role=option]') ?? []);
    const current = choices.findIndex((button) => button === document.activeElement);
    const index =
      event.key === 'Home'
        ? 0
        : event.key === 'End'
          ? choices.length - 1
          : (current + (event.key === 'ArrowDown' ? 1 : -1) + choices.length) % choices.length;
    choices[index]?.focus();
  }
  let ref = $state<HTMLDivElement | null>(null);
  $effect(() => {
    if (!open) return;
    ref?.querySelector<HTMLButtonElement>('[aria-selected=true]')?.focus();
    const handleMouseDown = (e: MouseEvent) => {
      if (ref && e.target instanceof Node && !ref.contains(e.target)) open = false;
    };
    const handleKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') close();
    };
    document.addEventListener('mousedown', handleMouseDown);
    document.addEventListener('keydown', handleKey);
    return () => {
      document.removeEventListener('mousedown', handleMouseDown);
      document.removeEventListener('keydown', handleKey);
    };
  });
  const selected = $derived(options.find((o) => o.value === value));
  const grouped = $derived.by(() => {
    const grouped: { group: string | undefined; options: DropdownOption[] }[] = [];
    for (const opt of options) {
      const last = grouped[grouped.length - 1];
      if (last && last.group === opt.group) last.options.push(opt);
      else grouped.push({ group: opt.group, options: [opt] });
    }
    return grouped;
  });
</script>

<div bind:this={ref} class="relative">
  <button
    bind:this={trigger}
    type="button"
    onkeydown={keyboard}
    onclick={() => (open = !open)}
    aria-label={ariaLabel}
    aria-haspopup="listbox"
    aria-expanded={open}
    class="flex items-center gap-1.5 px-2 py-1 border border-bambu-dark-tertiary rounded bg-bambu-dark/40 text-xs text-white hover:border-bambu-gray/60 focus:outline-none focus:ring-1 focus:ring-bambu-green/40"
  >
    <Icon class="w-3.5 h-3.5 text-bambu-gray" />
    <span class="truncate max-w-[14rem]">{selected?.label ?? ''}</span>
    <ChevronDown class={`w-3 h-3 text-bambu-gray transition-transform ${open ? 'rotate-180' : ''}`} />
  </button>
  {#if open}
    <div
      role="listbox"
      aria-label={ariaLabel}
      tabindex="-1"
      class="absolute left-0 top-full mt-1 z-30 min-w-full max-h-72 overflow-auto rounded border border-bambu-dark-tertiary bg-bambu-dark-secondary shadow-xl py-1"
    >
      {#each grouped as g}
        <div>
          {#if g.group}
            <div class="px-2 pt-1.5 pb-0.5 text-[10px] uppercase tracking-wider text-bambu-gray/60">{g.group}</div>
          {/if}
          {#each g.options as opt}
            {@const isSelected = opt.value === value}
            <button
              type="button"
              role="option"
              onkeydown={keyboard}
              aria-selected={isSelected}
              onclick={() => {
                onChange(opt.value);
                close();
              }}
              class={`flex w-full items-center gap-1.5 text-left px-2 py-1 text-xs whitespace-nowrap ${
                isSelected
                  ? 'bg-bambu-dark-tertiary text-white'
                  : 'text-bambu-gray hover:bg-bambu-dark-tertiary/60 hover:text-white'
              }`}
            >
              <Check class={`w-3 h-3 flex-shrink-0 ${isSelected ? 'opacity-100' : 'opacity-0'}`} />
              <span class="truncate">{opt.label}</span>
            </button>
          {/each}
        </div>
      {/each}
    </div>
  {/if}
</div>
