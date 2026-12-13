<script lang="ts">
  import { createTimer } from './timer';
  import { Check, AlertTriangle, RefreshCw, Unlink } from '@lucide/svelte';
  import { type InventorySpool, spoolbuddyApi, api } from '../../../api/client';
  import SpoolIcon from './SpoolIcon.svelte';
  import { spoolColorString } from '../../../utils/colors';
  import { createQuery } from './query.svelte';
  import { styles } from './styles';
  import { t as translations } from '../../i18n';

  import { getDefaultCoreWeight } from './SpoolInfoCardTypes';

  interface InventorySpoolInfoCardProps {
    spool: InventorySpool;
    liveScaleWeight: number | null;
    persistedGrossWeight?: number | null;
    onClose?: () => void;
    onSyncWeight?: () => void;
    onAssignToAms?: () => void;
    isAssigned?: boolean;
    onUnassignFromAms?: () => void;
    className?: string;
  }
  let {
    spool,
    liveScaleWeight,
    persistedGrossWeight,
    onClose,
    onSyncWeight,
    onAssignToAms,
    isAssigned,
    onUnassignFromAms,
    className,
  }: InventorySpoolInfoCardProps = $props();
  const t = $derived($translations);
  const syncTimer = createTimer();
  let syncing = $state.raw(false);
  let synced = $state.raw(false);
  let syncedGrossWeight = $state.raw<number | null>(null);
  // Fetch k_profiles if not already present in the spool object
  const fetchedKProfilesQuery = createQuery(() => ({
    queryKey: ['spool-k-profiles', spool.id],
    queryFn: () => api.getSpoolKProfiles(spool.id),
    // Inventory list payloads may omit k_profiles, so lazily fetch when missing.
    enabled: !spool.k_profiles || spool.k_profiles.length === 0,
    staleTime: 5 * 60 * 1000,
  }));
  const { data: fetchedKProfiles } = $derived(fetchedKProfilesQuery.current);
  // Use fetched k_profiles if available, otherwise use the ones from the spool object
  const kProfiles = $derived(
    spool.k_profiles && spool.k_profiles.length > 0 ? spool.k_profiles : fetchedKProfiles,
  );
  const colorHex = $derived(spoolColorString(spool.rgba));
  const coreWeight = $derived(
    spool.core_weight && spool.core_weight > 0 ? spool.core_weight : getDefaultCoreWeight(),
  );
  const grossWeightFromScale = $derived(
    liveScaleWeight !== null ? Math.round(Math.max(0, liveScaleWeight)) : null,
  );
  // Inventory scenario: prefer the most recently synced value in this modal session.
  const displayedGrossWeight = $derived(
    syncedGrossWeight ??
      (persistedGrossWeight !== undefined
        ? persistedGrossWeight !== null
          ? Math.round(Math.max(0, persistedGrossWeight))
          : null
        : grossWeightFromScale),
  );
  const inventoryRemaining = $derived(
    Math.round(Math.max(0, (spool.label_weight || 0) - (spool.weight_used || 0))),
  );
  // Use live scale for remaining/fill only when scale has a meaningful reading.
  const minDynamicScaleReading = 10;
  const useDynamicRemaining = $derived(
    grossWeightFromScale !== null && grossWeightFromScale >= minDynamicScaleReading,
  );
  const remaining = $derived(
    useDynamicRemaining && grossWeightFromScale !== null
      ? Math.round(Math.max(0, grossWeightFromScale - coreWeight))
      : inventoryRemaining,
  );
  const labelWeight = $derived(Math.round(spool.label_weight || 1000));
  const fillPercent = $derived(
    labelWeight > 0 ? Math.min(100, Math.round((remaining / labelWeight) * 100)) : null,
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
  const netWeight = $derived(Math.max(0, (spool.label_weight || 0) - (spool.weight_used || 0)));
  const calculatedWeight = $derived(netWeight + coreWeight);
  const difference = $derived(grossWeightFromScale !== null ? grossWeightFromScale - calculatedWeight : null);
  const isMatch = $derived(difference !== null ? Math.abs(difference) <= 50 : null);
  // Inventory fallback so gross is always populated across spools.
  const inventoryDerivedGrossWeight = $derived(Math.round(calculatedWeight));
  const resolvedGrossWeight = $derived(displayedGrossWeight ?? inventoryDerivedGrossWeight);
  const nozzleTempRange = $derived(
    spool.nozzle_temp_min != null && spool.nozzle_temp_max != null
      ? `${spool.nozzle_temp_min}-${spool.nozzle_temp_max}\u00B0C`
      : null,
  );
  const slicerPreset = $derived(spool.slicer_filament_name || spool.slicer_filament || null);
  const note = $derived(spool.note?.trim() || null);
  const kFactorSummary = $derived(
    kProfiles && kProfiles.length > 0
      ? Array.from(new Set(kProfiles.map((kp) => kp.k_value.toFixed(3)))).join(', ')
      : null,
  );
  const handleSyncWeight = async () => {
    if (syncing || liveScaleWeight === null) return;
    const roundedLiveWeight = Math.round(Math.max(0, liveScaleWeight));
    syncing = true;
    try {
      await spoolbuddyApi.updateSpoolWeight(spool.id, roundedLiveWeight);
      syncedGrossWeight = roundedLiveWeight;
      synced = true;
      onSyncWeight?.();
      syncTimer.schedule(() => (synced = false), 3000);
    } catch (e) {
      console.error('Failed to sync weight:', e);
    } finally {
      syncing = false;
    }
  };
</script>

<div class={`flex flex-col items-center space-y-4 max-w-md ${className ?? ''}`}>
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
      <div class="mt-3">
        <div class="flex items-baseline gap-2">
          <span class="text-3xl font-bold font-mono text-zinc-100">{remaining}g</span>
          <span class="text-sm text-zinc-500">/ {labelWeight}g</span>
        </div>
        <p class="text-xs text-zinc-500 mt-0.5">{t('spoolbuddy.spool.remaining', 'Remaining')}</p>
        <div class="mt-2 max-w-xs">
          <div class="h-2 bg-zinc-700 rounded-full overflow-hidden">
            <div
              class="h-full rounded-full transition-all duration-500"
              use:styles={{ width: `${fillPercent ?? 0}%`, backgroundColor: fillColor }}
            ></div>
          </div>
        </div>
      </div>
    </div>
  </div>
  <div class="grid grid-cols-2 gap-x-6 gap-y-2 text-sm bg-zinc-800 rounded-lg p-4 w-full">
    <div class="flex justify-between">
      <span class="text-zinc-500">{t('spoolbuddy.dashboard.grossWeight', 'Gross weight')}</span>
      <span class="font-mono text-zinc-300">{resolvedGrossWeight}g</span>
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
      {#if grossWeightFromScale !== null}<span
          class={`flex items-center gap-1 font-mono ${isMatch ? 'text-green-500' : 'text-yellow-500'}`}
        >
          {grossWeightFromScale}g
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
    {#if nozzleTempRange}<div class="flex justify-between items-center">
        <span class="text-zinc-500">{t('spoolbuddy.inventory.nozzleTemp', 'Nozzle')}</span>
        <span class="font-mono text-zinc-300">{nozzleTempRange}</span>
      </div>{/if}
    {#if spool.cost_per_kg != null && spool.cost_per_kg > 0}<div class="flex justify-between items-center">
        <span class="text-zinc-500">{t('spoolbuddy.inventory.costPerKg', 'Cost/kg')}</span>
        <span class="font-mono text-zinc-300">{spool.cost_per_kg.toFixed(2)}/kg</span>
      </div>{/if}
    {#if kFactorSummary}<div class="flex justify-between items-center">
        <span class="text-zinc-500">{t('spoolbuddy.inventory.kProfiles', 'K-Profile')}</span>
        <span class="font-mono text-zinc-300 truncate max-w-[220px] text-right" title={kFactorSummary}
          >{kFactorSummary}</span
        >
      </div>{/if}
    {#if slicerPreset}<div class="min-w-0">
        <p class="text-xs text-zinc-500 mb-1">
          {t('spoolbuddy.inventory.slicerFilament', 'Slicer Filament')}
        </p>
        <p class="text-sm text-zinc-300 whitespace-pre-wrap break-words">{slicerPreset}</p>
      </div>{/if}
    {#if note}<div class="col-span-2">
        <p class="text-xs text-zinc-500 mb-1">{t('spoolbuddy.inventory.note', 'Note')}</p>
        <p
          class="text-sm leading-5 text-zinc-300 whitespace-pre-wrap break-words max-h-[3.75rem] overflow-y-auto pr-1"
        >
          {note}
        </p>
      </div>{/if}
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
      disabled={liveScaleWeight === null || syncing}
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
