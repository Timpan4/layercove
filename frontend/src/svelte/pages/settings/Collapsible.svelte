<script lang="ts">
  import { ChevronDown } from '@lucide/svelte';
  import { type Snippet, untrack } from 'svelte';

  interface CollapsibleProps {
    summary: Snippet;
    children: Snippet;
    defaultOpen?: boolean;
    className?: string;
    summaryClassName?: string;
    /** When provided, the component is controlled — parent owns the open state. */
    open?: boolean;
    /** Called when the user clicks the toggle. Use with `open` for controlled mode. */
    onToggle?: (open: boolean) => void;
  }

  let {
    summary,
    children,
    defaultOpen = false,
    className = '',
    summaryClassName = '',
    open: controlledOpen,
    onToggle,
  }: CollapsibleProps = $props();

  let internalOpen = $state(untrack(() => defaultOpen));

  const isControlled = $derived(controlledOpen !== undefined);

  const isOpen = $derived(isControlled ? controlledOpen : internalOpen);

  const handleToggle = () => {
    const next = !isOpen;
    if (!isControlled) internalOpen = next;
    onToggle?.(next);
  };
</script>

<div class={className}>
  <div
    role="button"
    tabindex={0}
    onclick={handleToggle}
    onkeydown={(e) => {
      if (e.key === 'Enter' || e.key === ' ') {
        e.preventDefault();
        handleToggle();
      }
    }}
    class={`w-full flex items-center justify-between gap-2 text-left cursor-pointer ${summaryClassName}`}
    aria-expanded={isOpen}
  >
    <div class="flex-1 min-w-0">{@render summary()}</div>
    <ChevronDown
      class={`w-4 h-4 text-bambu-gray flex-shrink-0 transition-transform ${isOpen ? 'rotate-180' : ''}`}
    />
  </div>
  {#if isOpen}<div class="mt-3">{@render children()}</div>{/if}
</div>
