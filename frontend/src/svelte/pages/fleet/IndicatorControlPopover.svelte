<script lang="ts">
  import { t } from '../../i18n';
  import { backdrop, portal } from './dom';

  import { computePopoverPosition } from '../../../utils/popoverPosition';
  import { untrack, type Snippet } from 'svelte';
  import { inlineStyles } from './dom';

  let {
    title,
    options = [],
    unit,
    customMin,
    customMax,
    customStep = 1,
    widthClass = 'w-[240px]',
    popoverWidth = 240,
    popoverHeight = 280,
    isPending,
    onClose,
    onSubmit,
    children,
  }: {
    title: string;
    options?: Array<{
      label: string;
      value: number;
    }>;
    unit?: string;
    customMin?: number;
    customMax?: number;
    customStep?: number;
    widthClass?: string;
    popoverWidth?: number;
    popoverHeight?: number;
    isPending?: boolean;
    onClose: () => void;
    onSubmit?: (value: number) => void;
    children?: Snippet;
  } = $props();
  const anchorRef: { current: HTMLSpanElement | null } = { current: null };
  let coords = $state.raw<{
    top: number;
    left: number;
  } | null>(null);
  let customValue = $state.raw('');
  $effect(() => {
    void [popoverWidth, popoverHeight];
    return untrack(() => {
      const trigger = anchorRef.current?.parentElement;
      if (!trigger) return;
      const measure = () => {
        const rect = trigger.getBoundingClientRect();
        coords = computePopoverPosition({
          triggerRect: rect,
          popoverWidth,
          estimatedHeight: popoverHeight,
          horizontalAlign: 'center',
        });
      };
      measure();
      window.addEventListener('resize', measure);
      window.addEventListener('scroll', measure, true);
      return () => {
        window.removeEventListener('resize', measure);
        window.removeEventListener('scroll', measure, true);
      };
    });
  });
  let panel = $state<HTMLDivElement>();
  const positioned = $derived(coords !== null);
  $effect(() => {
    if (!positioned || !panel) return;
    const previous = document.activeElement;
    const handleKey = (event: KeyboardEvent) => {
      if (event.key === 'Escape') {
        event.stopPropagation();
        onClose();
      }
    };
    panel.querySelector<HTMLElement>('button:enabled,input:enabled')?.focus({ preventScroll: true });
    window.addEventListener('keydown', handleKey);
    return () => {
      window.removeEventListener('keydown', handleKey);
      if (previous instanceof HTMLElement && previous.isConnected) previous.focus({ preventScroll: true });
    };
  });
  const showCustomInput = $derived(unit !== undefined);
  const submitCustom = () => {
    if (isPending || !customValue.trim()) return;
    const value = Number(customValue);
    if (!Number.isFinite(value)) return;
    const bounded = Math.min(customMax ?? value, Math.max(customMin ?? value, value));
    if (value === bounded) onSubmit?.(Math.round(value));
  };
</script>

<span bind:this={anchorRef.current} class="hidden" aria-hidden="true"></span>

<div use:portal class="fixed inset-0 z-[1000]" use:backdrop={onClose}></div>
<div
  bind:this={panel}
  use:portal
  class={`fixed z-[1001] flex ${widthClass} flex-col overflow-hidden rounded-xl border border-bambu-dark-tertiary bg-bambu-dark-secondary shadow-2xl`}
  style={inlineStyles({
    top: coords?.top ?? -9999,
    left: coords?.left ?? -9999,
    visibility: coords ? 'visible' : 'hidden',
  })}
>
  <div class="shrink-0 px-3 py-2.5 text-center text-sm font-medium text-white">{title}</div>
  <div class="shrink-0 h-px bg-bambu-dark-tertiary"></div>
  {#if options.length > 0}<div class="px-3 py-2.5">
      <div class="grid grid-cols-2 gap-1.5">
        {#each options as option (`${option.label}-${option.value}`)}
          <button
            type="button"
            disabled={isPending}
            onclick={() => onSubmit?.(option.value)}
            class="h-8 rounded-lg border border-bambu-dark-tertiary bg-bambu-dark px-2 text-xs font-medium text-white transition-colors hover:bg-bambu-dark-tertiary disabled:cursor-not-allowed disabled:opacity-50"
          >
            {option.label}
          </button>
        {/each}
      </div>
    </div>{/if}
  {@render children?.()}
  {#if showCustomInput}
    <div class="shrink-0 h-px bg-bambu-dark-tertiary"></div>
    <form
      class="flex gap-1.5 px-3 pt-2.5 pb-3"
      onsubmit={(e) => {
        e.preventDefault();
        submitCustom();
      }}
    >
      <input
        type="number"
        min={customMin}
        max={customMax}
        step={customStep}
        value={customValue}
        oninput={(e) => (customValue = e.currentTarget.value)}
        placeholder={$t('configureAmsSlot.custom')}
        class="h-8 min-w-0 flex-1 rounded-lg border border-bambu-dark-tertiary bg-bambu-dark px-2 text-xs text-white placeholder:text-bambu-gray/60 focus:border-bambu-green focus:outline-none"
      />
      <button
        type="submit"
        disabled={isPending || customValue.trim() === ''}
        class="h-8 rounded-lg border border-bambu-dark-tertiary bg-bambu-dark px-2 text-xs font-medium text-white transition-colors hover:bg-bambu-dark-tertiary disabled:cursor-not-allowed disabled:opacity-50"
      >
        {$t('common.apply')}
      </button>
    </form>
  {/if}
</div>
