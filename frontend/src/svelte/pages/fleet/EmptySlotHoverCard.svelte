<script lang="ts">
  import { Settings2, Package } from '@lucide/svelte';
  import { type EmptySlotHoverCardProps } from './FilamentHoverCardData';
  import { t } from '../../i18n';
  import { untrack, onMount } from 'svelte';
  import { portal, inlineStyles } from './dom';

  let {
    children,
    className = '',
    configureSlot,
    onAssignSpool,
    actions,
    kind,
  }: EmptySlotHoverCardProps = $props();
  let isVisible = $state.raw(false);
  let coords = $state.raw<{
    below: boolean;
    top: number;
    left: number;
  } | null>(null);
  const triggerRef: { current: HTMLDivElement | null } = { current: null };
  const cardRef: { current: HTMLDivElement | null } = { current: null };
  const timeoutRef: { current: ReturnType<typeof setTimeout> | null } = { current: null };
  const handleMouseEnter = () => {
    if (timeoutRef.current) clearTimeout(timeoutRef.current);
    timeoutRef.current = setTimeout(() => (isVisible = true), 80);
  };
  const handleMouseLeave = () => {
    if (timeoutRef.current) clearTimeout(timeoutRef.current);
    timeoutRef.current = setTimeout(() => (isVisible = false), 100);
  };
  onMount(() => {
    return () => {
      if (timeoutRef.current) clearTimeout(timeoutRef.current);
    };
  });
  $effect(() => {
    void [isVisible];
    return untrack(() => {
      if (!isVisible) {
        coords = null;
        return;
      }
      const compute = () => {
        if (!triggerRef.current || !cardRef.current) return;
        const triggerRect = triggerRef.current.getBoundingClientRect();
        const cardHeight = cardRef.current.offsetHeight;
        const cardWidth = cardRef.current.offsetWidth;
        const centerX = triggerRect.left + triggerRect.width / 2;
        const left = Math.max(8, Math.min(centerX - cardWidth / 2, window.innerWidth - cardWidth - 8));
        const above = triggerRect.top - 56;
        const below = above < cardHeight + 12 && window.innerHeight - triggerRect.bottom > above;
        const top = below ? triggerRect.bottom + 8 : triggerRect.top - cardHeight - 8;
        coords = {
          top,
          below,
          left,
        };
      };
      compute();
      const rafId = requestAnimationFrame(compute);
      window.addEventListener('scroll', compute, true);
      window.addEventListener('resize', compute);
      return () => {
        cancelAnimationFrame(rafId);
        window.removeEventListener('scroll', compute, true);
        window.removeEventListener('resize', compute);
      };
    });
  });
</script>

<div
  role="group"
  onfocusin={handleMouseEnter}
  onfocusout={handleMouseLeave}
  bind:this={triggerRef.current}
  class={`relative ${className}`}
  onmouseenter={handleMouseEnter}
  onmouseleave={handleMouseLeave}
>
  {@render children?.()}

  {#if isVisible}<div
      role="group"
      onfocusin={handleMouseEnter}
      onfocusout={handleMouseLeave}
      bind:this={cardRef.current}
      class="fixed z-[60]"
      style={inlineStyles({
        top: coords?.top ?? -9999,
        left: coords?.left ?? -9999,
        visibility: coords ? 'visible' : 'hidden',
      })}
      onmouseenter={handleMouseEnter}
      onmouseleave={handleMouseLeave}
      use:portal
    >
      <div
        class="
            bg-bambu-dark-secondary border border-bambu-dark-tertiary
            rounded-md shadow-lg overflow-hidden
          "
      >
        <div class="px-3 py-1.5 text-xs text-bambu-gray whitespace-nowrap">
          {kind === 'reset' ? $t('ams.emptySlotReset') : $t('ams.emptySlot')}
        </div>

        {#if configureSlot?.enabled || onAssignSpool || actions}<div class="px-2 pb-2 space-y-1">
            {#if configureSlot?.enabled}<button
                onclick={(e) => {
                  e.stopPropagation();
                  configureSlot.onConfigure?.();
                }}
                class="w-full flex items-center justify-center gap-1.5 px-2 py-1.5 text-xs font-medium rounded transition-colors bg-bambu-blue/20 hover:bg-bambu-blue/30 text-bambu-blue"
                title={$t('ams.configureSlot')}
              >
                <Settings2 class="w-3.5 h-3.5" />
                {$t('ams.configure')}
              </button>{/if}
            {#if onAssignSpool}<button
                onclick={(e) => {
                  e.stopPropagation();
                  onAssignSpool();
                }}
                class="w-full flex items-center justify-center gap-1.5 px-2 py-1.5 text-xs font-medium rounded transition-colors bg-bambu-blue/20 hover:bg-bambu-blue/30 text-bambu-blue"
              >
                <Package class="w-3.5 h-3.5" />
                {$t('inventory.assignSpool')}
              </button>{/if}
            {#if actions}<div class="pt-1 mt-1 border-t border-bambu-dark-tertiary space-y-1">
                {@render actions?.()}
              </div>{/if}
          </div>{/if}
      </div>
      <div
        class={`
            absolute left-1/2 -translate-x-1/2 w-0 h-0
            border-l-[5px] border-l-transparent
            border-r-[5px] border-r-transparent
            ${coords?.below ? 'bottom-full border-b-[5px] border-b-bambu-dark-tertiary' : 'top-full border-t-[5px] border-t-bambu-dark-tertiary'}
          `}
      ></div>
    </div>{/if}
</div>
