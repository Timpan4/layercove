<script lang="ts">
  import { backdrop } from './dom';

  import { Droplets, Copy, Check, Settings2, Package, Unlink } from '@lucide/svelte';
  import { isLightColor } from '../../../utils/colors';
  import { type FilamentHoverCardProps } from './FilamentHoverCardData';
  import { t } from '../../i18n';
  import { untrack, onMount } from 'svelte';
  import { portal, inlineStyles, navigate } from './dom';

  let {
    data,
    children,
    disabled,
    className = '',
    spoolman,
    inventory,
    configureSlot,
    actions,
  }: FilamentHoverCardProps = $props();
  let isVisible = $state.raw(false);
  let position = $state.raw<'top' | 'bottom'>('top');
  let coords = $state.raw<{
    top: number;
    left: number;
  } | null>(null);
  let copied = $state.raw(false);
  let showUnlinkConfirm = $state.raw(false);
  const triggerRef: { current: HTMLDivElement | null } = { current: null };
  const cardRef: { current: HTMLDivElement | null } = { current: null };
  const timeoutRef: { current: ReturnType<typeof setTimeout> | null } = { current: null };
  const handleCopyUuid = () => {
    const uuid = data.trayUuid;
    if (!uuid) return;
    if (navigator.clipboard && window.isSecureContext) {
      navigator.clipboard
        .writeText(uuid)
        .then(() => {
          copied = true;
          setTimeout(() => (copied = false), 2000);
        })
        .catch(() => {
          fallbackCopy(uuid);
        });
    } else {
      fallbackCopy(uuid);
    }
  };
  const fallbackCopy = (text: string) => {
    const textarea = document.createElement('textarea');
    textarea.value = text;
    textarea.style.position = 'fixed';
    textarea.style.opacity = '0';
    document.body.appendChild(textarea);
    textarea.select();
    try {
      document.execCommand('copy');
      copied = true;
      setTimeout(() => (copied = false), 2000);
    } catch {
      console.error('Failed to copy to clipboard');
    }
    document.body.removeChild(textarea);
  };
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
        const headerHeight = 56;
        const spaceAbove = triggerRect.top - headerHeight;
        const spaceBelow = window.innerHeight - triggerRect.bottom;
        const placement: 'top' | 'bottom' =
          spaceAbove < cardHeight + 12 && spaceBelow > spaceAbove ? 'bottom' : 'top';
        const centerX = triggerRect.left + triggerRect.width / 2;
        const left = Math.max(8, Math.min(centerX - cardWidth / 2, window.innerWidth - cardWidth - 8));
        const top = placement === 'top' ? triggerRect.top - cardHeight - 8 : triggerRect.bottom + 8;
        position = placement;
        coords = {
          top,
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
  const handleMouseEnter = () => {
    if (disabled) return;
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
  const getFillColor = (fill: number): string => {
    if (fill <= 15) return '#ef4444';
    if (fill <= 30) return '#f97316';
    if (fill <= 50) return '#eab308';
    return '#22c55e';
  };
  const colorHex = $derived(data.colorHex ? `#${data.colorHex.replace('#', '')}` : null);
  const assignedRemainingWeight = $derived(inventory?.assignedSpool?.remainingWeightGrams ?? null);
</script>

<div
  role="group"
  onfocusin={handleMouseEnter}
  onfocusout={handleMouseLeave}
  bind:this={triggerRef.current}
  data-testid="filament-slot"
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
        maxWidth: 'calc(100vw - 24px)',
        visibility: coords ? 'visible' : 'hidden',
      })}
      onmouseenter={handleMouseEnter}
      onmouseleave={handleMouseLeave}
      use:portal
    >
      <div
        class="
            w-52 bg-bambu-dark-secondary border border-bambu-dark-tertiary
            rounded-lg shadow-xl overflow-hidden
            backdrop-blur-sm
          "
      >
        <div
          class="h-12 relative overflow-hidden"
          style={inlineStyles({
            backgroundColor: colorHex || '#3d3d3d',
          })}
        >
          <div class="absolute inset-0 bg-gradient-to-b from-white/10 to-transparent"></div>

          <div
            class={`
                absolute inset-0 flex items-center justify-center
                font-semibold text-sm tracking-wide
                ${isLightColor(colorHex) ? 'text-black/80' : 'text-white/90'}
              `}
          >
            {data.colorName}
          </div>

          <div
            class={`
                absolute top-1.5 right-1.5 px-1.5 py-0.5 rounded text-[9px] font-bold uppercase tracking-wider
                ${data.vendor === 'Bambu Lab' ? 'bg-black/60 text-white' : 'bg-black/50 text-white/90'}
              `}
          >
            {data.vendor === 'Bambu Lab' ? 'BBL' : 'GEN'}
          </div>
        </div>

        <div class="p-3 space-y-2.5">
          <div class="flex items-center justify-between">
            <span class="text-[10px] uppercase tracking-wider text-bambu-gray font-medium">
              {$t('ams.profile')}
            </span>
            <span class="text-xs text-white font-semibold truncate max-w-[120px]">
              {data.profile}
            </span>
          </div>

          <div class="flex items-center justify-between">
            <span class="text-[10px] uppercase tracking-wider text-bambu-gray font-medium">
              {$t('ams.kFactor')}
            </span>
            <span class="text-xs text-bambu-green font-mono font-bold">
              {data.kFactor}
            </span>
          </div>

          <div class="space-y-1">
            <div class="flex items-center justify-between">
              <span
                class="text-[10px] uppercase tracking-wider text-bambu-gray font-medium flex items-center gap-1"
              >
                <Droplets class="w-3 h-3" />
                {$t('ams.fill')}
              </span>
              <span class="text-xs text-white font-semibold flex items-center gap-1">
                <span>{data.fillLevel !== null ? `${data.fillLevel}%` : '—'}</span>
                {#if assignedRemainingWeight !== null && data.fillLevel !== null}<span
                    class="text-[9px] text-bambu-gray font-normal"
                  >
                    • {assignedRemainingWeight}g
                  </span>{/if}
              </span>
            </div>

            <div class="h-1.5 bg-black/40 rounded-full overflow-hidden">
              {#if data.fillLevel !== null}<div
                  class="h-full rounded-full transition-all duration-300"
                  style={inlineStyles({
                    width: `${data.fillLevel}%`,
                    backgroundColor: getFillColor(data.fillLevel),
                  })}
                ></div>{:else}<div class="h-full w-full bg-bambu-gray/30 rounded-full"></div>{/if}
            </div>
          </div>

          {#if spoolman?.enabled}<div class="pt-2 mt-2 border-t border-bambu-dark-tertiary space-y-2">
              <div class="flex items-center justify-between">
                <span class="text-[10px] uppercase tracking-wider text-bambu-gray font-medium">
                  {$t('spoolman.spoolId')}
                </span>
                {#if data.trayUuid}<button
                    onclick={(e) => {
                      e.stopPropagation();
                      handleCopyUuid();
                    }}
                    class="flex items-center gap-1 text-xs text-bambu-gray hover:text-white transition-colors"
                    title="Copy spool UUID"
                  >
                    <span class="font-mono text-[10px] truncate max-w-[80px]">
                      {data.trayUuid.slice(0, 8)}...
                    </span>
                    {#if copied}<Check class="w-3 h-3 text-bambu-green" />{:else}<Copy class="w-3 h-3" />{/if}
                  </button>{:else}<span class="text-[10px] text-bambu-gray">—</span>{/if}
              </div>

              {#if spoolman.linkedSpoolId}
                <button
                  onclick={(e) => {
                    e.stopPropagation();
                    navigate(`/inventory?spool=${spoolman.linkedSpoolId}`);
                  }}
                  class="w-full flex items-center justify-center gap-1.5 px-2 py-1.5 text-xs font-medium rounded transition-colors bg-bambu-green/20 hover:bg-bambu-green/30 text-bambu-green"
                  title={$t('inventory.openInInventory')}
                >
                  <Package class="w-3.5 h-3.5" />
                  {$t('inventory.openInInventory')}
                </button>
              {/if}
            </div>{/if}

          {#if inventory}<div class="pt-2 mt-2 border-t border-bambu-dark-tertiary space-y-2">
              {#if inventory.assignedSpool}
                <div class="flex items-center gap-1.5">
                  <Package class="w-3 h-3 text-bambu-green" />
                  <span class="text-[10px] uppercase tracking-wider text-bambu-gray font-medium">
                    {$t('inventory.assigned')}
                  </span>
                </div>
                <div class="flex items-baseline gap-1.5 min-w-0 mb-1">
                  <p class="text-xs text-white truncate">
                    {inventory.assignedSpool.brand ? `${inventory.assignedSpool.brand} ` : ''}
                    {inventory.assignedSpool.material}
                    {inventory.assignedSpool.color_name ? ` - ${inventory.assignedSpool.color_name}` : ''}
                  </p>
                  <span class="text-[10px] font-mono text-bambu-gray shrink-0">
                    #{inventory.assignedSpool.id}
                  </span>
                </div>
                {#if !spoolman?.linkedSpoolId || inventory.assignedSpool!.id !== spoolman.linkedSpoolId}<button
                    onclick={(e) => {
                      e.stopPropagation();
                      navigate(`/inventory?spool=${inventory.assignedSpool!.id}`);
                    }}
                    class="w-full flex items-center justify-center gap-1.5 px-2 py-1.5 text-xs font-medium rounded transition-colors bg-bambu-green/20 hover:bg-bambu-green/30 text-bambu-green"
                    title={$t('inventory.openInInventory')}
                  >
                    <Package class="w-3.5 h-3.5" />
                    {$t('inventory.openInInventory')}
                  </button>{/if}
                {#if inventory.onUnassignSpool}<button
                    onclick={(e) => {
                      e.stopPropagation();
                      inventory.onUnassignSpool?.();
                    }}
                    class="w-full flex items-center justify-center gap-1.5 px-2 py-1.5 text-xs font-medium rounded transition-colors bg-red-100 dark:bg-red-500/20 hover:bg-red-200 dark:hover:bg-red-500/30 text-red-700 dark:text-red-400"
                  >
                    <Unlink class="w-3.5 h-3.5" />
                    {$t('inventory.unassignSpool')}
                  </button>{/if}
              {:else}{#if inventory.onAssignSpool}<button
                    onclick={inventory.isAssigned
                      ? undefined
                      : (e) => {
                          e.stopPropagation();
                          inventory.onAssignSpool?.();
                        }}
                    disabled={!!inventory.isAssigned}
                    class={`w-full flex items-center justify-center gap-1.5 px-2 py-1.5 text-xs font-medium rounded transition-colors bg-bambu-blue/20 text-bambu-blue ${inventory.isAssigned ? 'opacity-50 cursor-not-allowed' : 'hover:bg-bambu-blue/30'}`}
                  >
                    <Package class="w-3.5 h-3.5" />
                    {$t('inventory.assignSpool')}
                  </button>{/if}{/if}
            </div>{/if}

          {#if configureSlot?.enabled}<div
              class={`${spoolman?.enabled && data.trayUuid ? '' : 'pt-2 mt-2 border-t border-bambu-dark-tertiary'}`}
            >
              <button
                onclick={(e) => {
                  e.stopPropagation();
                  configureSlot.onConfigure?.();
                }}
                class="w-full flex items-center justify-center gap-1.5 px-2 py-1.5 text-xs font-medium rounded transition-colors bg-bambu-blue/20 hover:bg-bambu-blue/30 text-bambu-blue"
                title={$t('ams.configureSlot')}
              >
                <Settings2 class="w-3.5 h-3.5" />
                {$t('ams.configure')}
              </button>
            </div>{/if}
          {#if actions}<div class="pt-2 mt-2 border-t border-bambu-dark-tertiary space-y-1">
              {@render actions?.()}
            </div>{/if}
        </div>
      </div>

      <div
        class={`
              absolute left-1/2 -translate-x-1/2 w-0 h-0
              border-l-[6px] border-l-transparent
              border-r-[6px] border-r-transparent
              ${position === 'top' ? 'top-full border-t-[6px] border-t-bambu-dark-tertiary' : 'bottom-full border-b-[6px] border-b-bambu-dark-tertiary'}
            `}
      ></div>
    </div>{/if}

  {#if showUnlinkConfirm}<div
      class="fixed inset-0 z-[100] flex items-center justify-center"
      use:backdrop={() => (showUnlinkConfirm = false)}
    >
      <div class="absolute inset-0 bg-black/60 backdrop-blur-sm"></div>
      <div
        class="relative bg-bambu-dark-secondary rounded-lg shadow-xl w-full max-w-sm mx-4 border border-bambu-dark-tertiary"
      >
        <div class="p-4 space-y-4">
          <div class="space-y-2">
            <h3 class="text-base font-semibold text-white">
              {$t('spoolman.unlinkConfirmTitle')}
            </h3>
            <p class="text-sm text-bambu-gray">
              {$t('spoolman.unlinkConfirmMessage')}
            </p>
          </div>
          <div class="flex gap-2">
            <button
              onclick={() => (showUnlinkConfirm = false)}
              class="flex-1 px-3 py-2 text-sm font-medium rounded transition-colors bg-bambu-dark hover:bg-bambu-dark-tertiary text-white"
            >
              {$t('common.cancel')}
            </button>
            <button
              onclick={() => {
                spoolman?.onUnlinkSpool?.();
                showUnlinkConfirm = false;
              }}
              class="flex-1 px-3 py-2 text-sm font-medium rounded transition-colors bg-red-100 dark:bg-red-500/20 hover:bg-red-200 dark:hover:bg-red-500/30 text-red-700 dark:text-red-400"
            >
              {$t('inventory.unassignSpool')}
            </button>
          </div>
        </div>
      </div>
    </div>{/if}
</div>
