<script lang="ts">
  import { showToast } from '../../toast.svelte';
  import { createTimer } from './timer';
  import { Check, AlertTriangle, RefreshCw, Unlink } from '@lucide/svelte';
  import { spoolbuddyApi } from '../../../api/client';
  import SpoolIcon from './SpoolIcon.svelte';
  import { spoolColorString } from '../../../utils/colors';
  import { styles } from './styles';
  import { t as translations } from '../../i18n';
  import { getDefaultCoreWeight, type SpoolInfoCardProps } from './SpoolInfoCardTypes';

  let {
    spool,
    scaleWeight,
    onClose,
    onSyncWeight,
    onAssignToAms,
    isAssigned,
    onUnassignFromAms,
  }: SpoolInfoCardProps = $props();
  const t = $derived($translations);
  const syncTimer = createTimer();
  let syncing = $state.raw(false);
  let synced = $state.raw(false);
  const colorHex = $derived(spoolColorString(spool.rgba));
  // Use spool's core_weight if set, otherwise fall back to default
  const coreWeight = $derived(
    spool.core_weight && spool.core_weight > 0 ? spool.core_weight : getDefaultCoreWeight(),
  );
  // Gross weight from scale (live) or fallback
  const grossWeight = $derived(scaleWeight !== null ? Math.round(Math.max(0, scaleWeight)) : null);
  // Remaining filament = gross - core
  const remaining = $derived(grossWeight !== null ? Math.round(Math.max(0, grossWeight - coreWeight)) : null);
  const labelWeight = $derived(Math.round(spool.label_weight || 1000));
  const fillPercent = $derived(
    remaining !== null ? Math.min(100, Math.round((remaining / labelWeight) * 100)) : null,
  );
  const fillColor = $derived(
    fillPercent !== null
      ? fillPercent > 50
        ? '#22c55e'
        : fillPercent > 20
          ? '#eab308'
          : '#ef4444'
      : '#808080',
  );
  // Weight comparison (scale vs calculated expected)
  const netWeight = $derived(Math.max(0, (spool.label_weight || 0) - (spool.weight_used || 0)));
  const calculatedWeight = $derived(netWeight + coreWeight);
  const difference = $derived(grossWeight !== null ? grossWeight - calculatedWeight : null);
  const isMatch = $derived(difference !== null ? Math.abs(difference) <= 50 : null);
  const handleSyncWeight = async () => {
    if (syncing || grossWeight === null) return;
    syncing = true;
    try {
      await spoolbuddyApi.updateSpoolWeight(spool.id, grossWeight);
      synced = true;
      onSyncWeight?.();
      syncTimer.schedule(() => (synced = false), 3000);
    } catch {
      showToast(t('inventory.syncWeightFailed'), 'error');
    } finally {
      syncing = false;
    }
  };
</script>

<div class="flex flex-col items-center space-y-4 max-w-md">
  <div class="flex items-start gap-5">
    <div class="relative shrink-0">
      <SpoolIcon color={colorHex} isEmpty={false} size={100} />
      {#if fillPercent !== null}<div
          class="absolute -bottom-2 -right-2 px-2 py-0.5 rounded-full text-xs font-bold text-white shadow-lg"
          use:styles={{ backgroundColor: fillColor }}
        >
          {fillPercent}%
        </div>{/if}
    </div>

    <div class="flex-1 min-w-0 pt-1">
      <div class="flex items-center gap-2">
        <h3 class="text-lg font-semibold text-zinc-100">
          {spool.color_name || 'Unknown color'}
        </h3>
        <span class="text-xs font-mono text-zinc-500 shrink-0">#{spool.id}</span>
      </div>
      <p class="text-sm text-zinc-400">
        {spool.brand} &bull; {spool.material}
        {#if spool.subtype}{` ${spool.subtype}`}{/if}
      </p>

      {#if remaining !== null}<div class="mt-3">
          <div class="flex items-baseline gap-2">
            <span class="text-3xl font-bold font-mono text-zinc-100">{remaining}g</span>
            <span class="text-sm text-zinc-500">/ {labelWeight}g</span>
          </div>
          <p class="text-xs text-zinc-500 mt-0.5">{t('spoolbuddy.spool.remaining', 'Remaining')}</p>

          <div class="mt-2 max-w-xs">
            <div class="h-2 bg-zinc-700 rounded-full overflow-hidden">
              <div
                class="h-full rounded-full transition-all duration-500"
                use:styles={{ width: `${fillPercent}%`, backgroundColor: fillColor }}
              ></div>
            </div>
          </div>
        </div>{/if}
    </div>
  </div>

  <div class="grid grid-cols-2 gap-x-6 gap-y-2 text-sm bg-zinc-800 rounded-lg p-4 w-full">
    <div class="flex justify-between">
      <span class="text-zinc-500">{t('spoolbuddy.dashboard.grossWeight', 'Gross weight')}</span>
      <span class="font-mono text-zinc-300">{grossWeight !== null ? `${grossWeight}g` : '\u2014'}</span>
    </div>
    <div class="flex justify-between">
      <span class="text-zinc-500">{t('spoolbuddy.spool.coreWeight', 'Core')}</span>
      <span class="font-mono text-zinc-300">{coreWeight}g</span>
    </div>
    <div class="flex justify-between">
      <span class="text-zinc-500">{t('spoolbuddy.dashboard.spoolSize', 'Spool size')}</span>
      <span class="font-mono text-zinc-300">{labelWeight}g</span>
    </div>
    <div class="flex justify-between items-center">
      <span class="text-zinc-500">{t('spoolbuddy.spool.scaleWeight', 'Scale')}</span>
      {#if grossWeight !== null}<span
          class={`flex items-center gap-1 font-mono ${isMatch ? 'text-green-500' : 'text-yellow-500'}`}
        >
          {grossWeight}g
          {#if isMatch}<Check class="w-3.5 h-3.5" />{:else}
            <AlertTriangle class="w-3.5 h-3.5" />
            <button
              onclick={handleSyncWeight}
              disabled={syncing}
              class="p-1 hover:bg-green-500/20 rounded transition-colors text-green-500"
              title={t('spoolbuddy.dashboard.syncWeight', 'Sync Weight')}
            >
              <RefreshCw class="w-4 h-4" />
            </button>
          {/if}
        </span>{:else}<span class="text-zinc-500">{'\u2014'}</span>{/if}
    </div>
    <div class="flex justify-between items-center">
      <span class="text-zinc-500">{t('spoolbuddy.dashboard.tagId', 'Tag')}</span>
      <span class="font-mono text-xs text-zinc-400 truncate max-w-[120px]" title={spool.tag_uid || ''}>
        {spool.tag_uid ? spool.tag_uid.slice(-8) : '\u2014'}
      </span>
    </div>
  </div>

  <div class="flex gap-2 justify-center">
    {#if onAssignToAms}<button
        onclick={isAssigned ? undefined : onAssignToAms}
        disabled={!!isAssigned}
        class="px-5 py-2.5 rounded-lg text-sm font-medium bg-green-600 text-white hover:bg-green-700 transition-colors min-h-[44px] disabled:opacity-50 disabled:cursor-not-allowed"
      >
        {t('spoolbuddy.modal.assignToAms', 'Assign to AMS')}
      </button>{/if}
    {#if onUnassignFromAms}<button
        onclick={onUnassignFromAms}
        class="px-5 py-2.5 rounded-lg text-sm font-medium bg-red-600/20 text-red-400 hover:bg-red-600/30 transition-colors min-h-[44px]"
      >
        <Unlink class="w-4 h-4 inline mr-1" />
        {t('inventory.unassignSpool')}
      </button>{/if}
    <button
      onclick={handleSyncWeight}
      disabled={scaleWeight === null || syncing}
      class={`px-5 py-2.5 rounded-lg text-sm font-medium transition-colors min-h-[44px] ${
        synced
          ? 'bg-green-600/20 text-green-400'
          : onAssignToAms
            ? 'bg-zinc-700 text-zinc-300 hover:bg-zinc-600 disabled:opacity-40 disabled:cursor-not-allowed'
            : 'bg-green-600 text-white hover:bg-green-700 disabled:opacity-40 disabled:cursor-not-allowed'
      }`}
    >
      {syncing
        ? '...'
        : synced
          ? t('spoolbuddy.dashboard.weightSynced', 'Synced!')
          : t('spoolbuddy.dashboard.syncWeight', 'Sync Weight')}
    </button>
    {#if onClose}<button
        onclick={onClose}
        class="px-5 py-2.5 rounded-lg text-sm font-medium bg-zinc-700 text-zinc-300 hover:bg-zinc-600 transition-colors min-h-[44px]"
      >
        {t('spoolbuddy.dashboard.close', 'Close')}
      </button>{/if}
  </div>
</div>
