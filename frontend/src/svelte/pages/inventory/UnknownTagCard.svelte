<script lang="ts">
  import { t as translations } from '../../i18n';
  import { getDefaultCoreWeight, type UnknownTagCardProps } from './SpoolInfoCardTypes';

  let { tagUid, scaleWeight, coreWeight, onLinkSpool, onAddToInventory, onClose }: UnknownTagCardProps =
    $props();
  const t = $derived($translations);
  const defaultCoreWeight = $derived(coreWeight ?? getDefaultCoreWeight());
  const grossWeight = $derived(scaleWeight !== null ? Math.round(Math.max(0, scaleWeight)) : null);
  const estimatedRemaining = $derived(
    grossWeight !== null ? Math.round(Math.max(0, grossWeight - defaultCoreWeight)) : null,
  );
</script>

<div class="flex flex-col items-center text-center space-y-5">
  <div class="w-20 h-20 rounded-2xl bg-green-500/15 flex items-center justify-center">
    <svg class="w-10 h-10 text-green-500" fill="none" viewBox="0 0 24 24" stroke="currentColor">
      <path
        stroke-linecap="round"
        stroke-linejoin="round"
        stroke-width="2"
        d="M7 7h.01M7 3h5c.512 0 1.024.195 1.414.586l7 7a2 2 0 010 2.828l-7 7a2 2 0 01-2.828 0l-7-7A2 2 0 013 12V7a4 4 0 014-4z"
      />
    </svg>
  </div>
  <div>
    <h3 class="text-lg font-semibold text-zinc-100">
      {t('spoolbuddy.dashboard.newTag', 'New Tag Detected')}
    </h3>
    <p class="text-sm text-zinc-500 font-mono mt-1">{tagUid}</p>
  </div>
  {#if grossWeight !== null}<div class="text-sm text-zinc-400">
      <span class="font-mono font-semibold">{grossWeight}g</span>
      {t('spoolbuddy.dashboard.onScale', 'on scale')}
      {#if estimatedRemaining !== null && estimatedRemaining > 0}<span class="text-zinc-500">
          &bull; ~{estimatedRemaining}g filament</span
        >{/if}
    </div>{/if}
  <div class="flex flex-wrap gap-2 justify-center">
    {#if onAddToInventory}<button
        onclick={onAddToInventory}
        class="px-5 py-2.5 rounded-lg text-sm font-medium bg-green-600 text-white hover:bg-green-700 transition-colors min-h-[44px]"
      >
        {t('spoolbuddy.modal.addToInventory', 'Add to Inventory')}
      </button>{/if}
    {#if onLinkSpool}<button
        onclick={onLinkSpool}
        class="px-5 py-2.5 rounded-lg text-sm font-medium bg-zinc-700 text-zinc-300 hover:bg-zinc-600 transition-colors min-h-[44px]"
      >
        <svg
          class="w-4 h-4 inline-block mr-1.5 -mt-0.5"
          fill="none"
          viewBox="0 0 24 24"
          stroke="currentColor"
        >
          <path
            stroke-linecap="round"
            stroke-linejoin="round"
            stroke-width="2"
            d="M13.828 10.172a4 4 0 00-5.656 0l-4 4a4 4 0 105.656 5.656l1.102-1.101m-.758-4.899a4 4 0 005.656 0l4-4a4 4 0 00-5.656-5.656l-1.1 1.1"
          />
        </svg>
        {t('inventory.assignSpool', 'Assign Spool')}
      </button>{/if}
    {#if onClose}<button
        onclick={onClose}
        class="px-5 py-2.5 rounded-lg text-sm font-medium bg-zinc-700 text-zinc-300 hover:bg-zinc-600 transition-colors min-h-[44px]"
      >
        {t('spoolbuddy.dashboard.close', 'Close')}
      </button>{/if}
  </div>
</div>
