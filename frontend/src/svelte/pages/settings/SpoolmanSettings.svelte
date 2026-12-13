<script lang="ts">
  import {
    Loader2,
    Check,
    X,
    RefreshCw,
    Link2,
    Link2Off,
    Database,
    ChevronDown,
    Info,
    AlertTriangle,
    Package,
    ExternalLink,
  } from '@lucide/svelte';
  import { api, ApiError } from '../../../api/client';
  import { type SpoolmanSyncResult, type Printer } from '../../../api/client';
  import Card from './Card.svelte';
  import CardContent from './CardContent.svelte';
  import CardHeader from './CardHeader.svelte';
  import Button from '../../Button.svelte';
  import ConfirmModal from './ConfirmModal.svelte';
  import { t } from '../../i18n';
  import { showToast } from '../../toast.svelte';
  import { queryClient, createQuery, createMutation as mutation } from '../inventory/query.svelte';

  let localEnabled = $state(false);

  let localUrl = $state('');

  let localSyncMode = $state('auto');

  let localDisableWeightSync = $state(false);

  let localReportPartialUsage = $state(true);

  let localAutoAddUnknownRfid = $state(true);

  let selectedPrinterId = $state.raw<number | 'all'>('all');

  let isInitialized = $state(false);

  let showAllSkipped = $state(false);

  let showAmsSyncConfirm = $state(false);

  let showSpoolmanAmsSyncConfirm = $state(false);

  // Fetch Spoolman settings
  const settingsRequest = createQuery(() => ({
    queryKey: ['spoolman-settings'],
    queryFn: api.getSpoolmanSettings,
  }));
  const { data: settings, isLoading: settingsLoading } = $derived(settingsRequest.current);

  // Fetch Spoolman status
  const statusRequest = createQuery(() => ({
    queryKey: ['spoolman-status'],
    queryFn: api.getSpoolmanStatus,
    refetchInterval: 30000, // Refresh every 30 seconds
  }));
  const { data: status, isLoading: statusLoading, refetch: refetchStatus } = $derived(statusRequest.current);

  // Fetch printers for the dropdown
  const printersRequest = createQuery(() => ({
    queryKey: ['printers'],
    queryFn: api.getPrinters,
  }));
  const { data: printers } = $derived(printersRequest.current);

  // Initialize local state from settings
  $effect(() => {
    if (settings) {
      localEnabled = settings.spoolman_enabled === 'true';
      localUrl = settings.spoolman_url || '';
      localSyncMode = settings.spoolman_sync_mode || 'auto';
      localDisableWeightSync = settings.spoolman_disable_weight_sync === 'true';
      localReportPartialUsage = settings.spoolman_report_partial_usage !== 'false';
      localAutoAddUnknownRfid = settings.auto_add_unknown_rfid !== 'false';
      isInitialized = true;
    }
  });

  // Auto-save when settings change (after initial load)

  $effect(() => {
    if (!isInitialized || !settings) return;

    const hasChanges =
      (settings.spoolman_enabled === 'true') !== localEnabled ||
      (settings.spoolman_url || '') !== localUrl ||
      (settings.spoolman_sync_mode || 'auto') !== localSyncMode ||
      (settings.spoolman_disable_weight_sync === 'true') !== localDisableWeightSync ||
      (settings.spoolman_report_partial_usage !== 'false') !== localReportPartialUsage ||
      (settings.auto_add_unknown_rfid !== 'false') !== localAutoAddUnknownRfid;

    if (hasChanges) {
      const timeoutId = setTimeout(() => {
        saveMutation.mutate();
      }, 500);
      return () => clearTimeout(timeoutId);
    }
  });

  // Save mutation
  const saveMutation = mutation({
    mutationFn: () =>
      api.updateSpoolmanSettings({
        spoolman_enabled: localEnabled ? 'true' : 'false',
        spoolman_url: localUrl,
        spoolman_sync_mode: localSyncMode,
        spoolman_disable_weight_sync: localDisableWeightSync ? 'true' : 'false',
        spoolman_report_partial_usage: localReportPartialUsage ? 'true' : 'false',
        auto_add_unknown_rfid: localAutoAddUnknownRfid ? 'true' : 'false',
      }),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['spoolman-settings'] });
      queryClient.invalidateQueries({ queryKey: ['spoolman-status'] });
      queryClient.invalidateQueries({ queryKey: ['spool-assignments'] });
      queryClient.invalidateQueries({ queryKey: ['settings'] });
      queryClient.invalidateQueries({ queryKey: ['spoolman-inventory-filaments'] });
      showToast($t('settings.toast.settingsSaved'));
    },
    onError: () => {
      showToast($t('settings.toast.saveFailed'), 'error');
    },
  });

  // Connect mutation
  const connectMutation = mutation({
    mutationFn: api.connectSpoolman,
    onSuccess: () => {
      refetchStatus();
    },
    onError: () => {
      showToast($t('settings.toast.saveFailed'), 'error');
    },
  });

  // Disconnect mutation
  const disconnectMutation = mutation({
    mutationFn: api.disconnectSpoolman,
    onSuccess: () => {
      refetchStatus();
    },
    onError: () => {
      showToast($t('settings.toast.saveFailed'), 'error');
    },
  });

  // Sync all mutation
  const syncAllMutation = mutation({
    mutationFn: api.syncAllPrintersAms,
    onSuccess: (data: SpoolmanSyncResult) => {
      showToast($t('settings.spoolmanAmsSyncSuccess', { synced: data.synced_count, skipped: 0 }), 'success');
    },
    onError: () => {
      showToast($t('settings.toast.saveFailed'), 'error');
    },
  });

  // Sync single printer mutation
  const syncPrinterMutation = mutation({
    mutationFn: (printerId: number) => api.syncPrinterAms(printerId),
    onSuccess: (data: SpoolmanSyncResult) => {
      showToast($t('settings.spoolmanAmsSyncSuccess', { synced: data.synced_count, skipped: 0 }), 'success');
    },
    onError: () => {
      showToast($t('settings.toast.saveFailed'), 'error');
    },
  });

  // Helper to handle sync based on selection
  const handleSync = () => {
    if (selectedPrinterId === 'all') {
      syncAllMutation.mutate();
    } else {
      syncPrinterMutation.mutate(selectedPrinterId);
    }
  };

  // Inventory AMS weight sync mutation
  const amsSyncMutation = mutation({
    mutationFn: api.syncWeightsFromAms,
    onSuccess: (data) => {
      queryClient.invalidateQueries({ queryKey: ['spools'] });
      queryClient.invalidateQueries({ queryKey: ['inventory-spools'] });
      showToast($t('settings.amsSyncSuccess', { synced: data.synced, skipped: data.skipped }), 'success');
      showAmsSyncConfirm = false;
    },
    onError: () => {
      showToast($t('settings.amsSyncError'), 'error');
      showAmsSyncConfirm = false;
    },
  });

  // Spoolman AMS weight sync mutation
  const spoolmanAmsSyncMutation = mutation({
    mutationFn: api.syncSpoolmanAmsWeights,
    onSuccess: (data) => {
      queryClient.invalidateQueries({ queryKey: ['spoolman-inventory-spools'] });
      showToast(
        $t('settings.spoolmanAmsSyncSuccess', { synced: data.synced, skipped: data.skipped }),
        'success',
      );
      showSpoolmanAmsSyncConfirm = false;
    },
    onError: (error: Error) => {
      if (error instanceof ApiError && error.status === 503) {
        showToast($t('settings.spoolmanAmsSyncErrorUnreachable'), 'error');
      } else if (error instanceof ApiError && error.status === 400) {
        showToast($t('settings.spoolmanAmsSyncErrorNotConfigured'), 'error');
      } else {
        showToast($t('settings.spoolmanAmsSyncError'), 'error');
      }
      showSpoolmanAmsSyncConfirm = false;
    },
  });

  // Combine mutation states
  const isSyncing = $derived(syncAllMutation.isPending || syncPrinterMutation.isPending);

  const syncResult = $derived(selectedPrinterId === 'all' ? syncAllMutation.data : syncPrinterMutation.data);

  const syncSuccess = $derived(
    selectedPrinterId === 'all' ? syncAllMutation.isSuccess : syncPrinterMutation.isSuccess,
  );
</script>

{#if settingsLoading}
  <Card id="card-spoolman">
    <CardHeader>
      <div class="flex items-center gap-2">
        <Database class="w-5 h-5 text-bambu-green" />
        <h2 class="text-lg font-semibold text-white">{$t('settings.filamentTracking')}</h2>
      </div>
    </CardHeader>
    <CardContent>
      <div class="flex justify-center py-8">
        <Loader2 class="w-6 h-6 text-bambu-green animate-spin" />
      </div>
    </CardContent>
  </Card>
{:else}
  <Card id="card-spoolman">
    <CardHeader>
      <div class="flex items-center justify-between">
        <div class="flex items-center gap-2">
          <Database class="w-5 h-5 text-bambu-green" />
          <h2 class="text-lg font-semibold text-white">{$t('settings.filamentTracking')}</h2>
        </div>
        {#if saveMutation.isPending}<Loader2 class="w-4 h-4 text-bambu-green animate-spin" />{/if}
      </div>
    </CardHeader>
    <CardContent className="space-y-4">
      <p class="text-sm text-bambu-gray">
        {$t('settings.filamentTrackingDesc')}
      </p>

      <!-- Mode selector cards -->
      <div class="grid grid-cols-2 gap-3">
        <!-- Built-in Inventory -->
        <button
          type="button"
          onclick={() => (localEnabled = false)}
          class={`p-3 rounded-lg border-2 text-left transition-colors ${
            !localEnabled
              ? 'border-bambu-green bg-bambu-green/10'
              : 'border-bambu-dark-tertiary bg-bambu-dark hover:border-bambu-gray/50'
          }`}
        >
          <div class="flex items-center gap-2 mb-1.5">
            <Package class={`w-4 h-4 ${!localEnabled ? 'text-bambu-green' : 'text-bambu-gray'}`} />
            <span class={`text-sm font-medium ${!localEnabled ? 'text-white' : 'text-bambu-gray'}`}>
              {$t('settings.trackingModeBuiltIn')}
            </span>
          </div>
          <p class={`text-xs ${!localEnabled ? 'text-bambu-gray' : 'text-bambu-gray/60'}`}>
            {$t('settings.trackingModeBuiltInDesc')}
          </p>
          {#if !localEnabled}<div class="flex items-center gap-1 mt-2">
              <Check class="w-3 h-3 text-bambu-green" />
              <span class="text-xs text-bambu-green">{$t('common.enabled')}</span>
            </div>{/if}
        </button>

        <!-- Spoolman -->
        <button
          type="button"
          onclick={() => (localEnabled = true)}
          class={`p-3 rounded-lg border-2 text-left transition-colors ${
            localEnabled
              ? 'border-bambu-green bg-bambu-green/10'
              : 'border-bambu-dark-tertiary bg-bambu-dark hover:border-bambu-gray/50'
          }`}
        >
          <div class="flex items-center gap-2 mb-1.5">
            <ExternalLink class={`w-4 h-4 ${localEnabled ? 'text-bambu-green' : 'text-bambu-gray'}`} />
            <span class={`text-sm font-medium ${localEnabled ? 'text-white' : 'text-bambu-gray'}`}>
              Spoolman
            </span>
          </div>
          <p class={`text-xs ${localEnabled ? 'text-bambu-gray' : 'text-bambu-gray/60'}`}>
            {$t('settings.trackingModeSpoolmanDesc')}
          </p>
          {#if localEnabled}<div class="flex items-center gap-1 mt-2">
              <Check class="w-3 h-3 text-bambu-green" />
              <span class="text-xs text-bambu-green">{$t('common.enabled')}</span>
            </div>{/if}
        </button>
      </div>

      <!-- Auto-add unknown RFID toggle — applies to both internal and Spoolman modes -->
      <div class="flex items-center justify-between pt-2 border-t border-bambu-dark-tertiary">
        <div class="pr-4">
          <p class="text-white">{$t('settings.autoAddUnknownRfid')}</p>
          <p class="text-sm text-bambu-gray">
            {$t('settings.autoAddUnknownRfidDesc')}
          </p>
        </div>
        <label class="relative inline-flex items-center cursor-pointer">
          <input
            type="checkbox"
            checked={localAutoAddUnknownRfid}
            onchange={(e) => (localAutoAddUnknownRfid = e.currentTarget.checked)}
            class="sr-only peer"
          />
          <div
            class="w-11 h-6 bg-bambu-dark-tertiary peer-focus:outline-none rounded-full peer peer-checked:after:translate-x-full peer-checked:after:border-white after:content-[''] after:absolute after:top-[2px] after:left-[2px] after:bg-white after:rounded-full after:h-5 after:w-5 after:transition-all peer-checked:bg-bambu-green"
          ></div>
        </label>
      </div>

      <!-- Built-in Inventory details -->
      {#if !localEnabled}<div class="space-y-3">
          <div class="p-3 bg-bambu-green/5 border border-bambu-green/20 rounded-lg">
            <div class="flex gap-2">
              <Info class="w-4 h-4 text-bambu-green flex-shrink-0 mt-0.5" />
              <div class="text-xs text-bambu-gray">
                <ul class="list-disc list-inside space-y-0.5">
                  <li>{$t('settings.builtInFeatureRfid')}</li>
                  <li>{$t('settings.builtInFeatureUsage')}</li>
                  <li>{$t('settings.builtInFeatureCatalog')}</li>
                  <li>{$t('settings.builtInFeatureThirdParty')}</li>
                </ul>
              </div>
            </div>
          </div>

          <Button
            variant="secondary"
            size="sm"
            onclick={() => (showAmsSyncConfirm = true)}
            disabled={amsSyncMutation.isPending}
          >
            {#if amsSyncMutation.isPending}<Loader2 class="w-4 h-4 mr-2 animate-spin" />{:else}<RefreshCw
                class="w-4 h-4 mr-2"
              />{/if}
            {$t('settings.amsSyncButton')}
          </Button>
        </div>{/if}

      <!-- Spoolman settings - only shown when Spoolman mode is selected -->
      {#if localEnabled}<div class="space-y-4">
          <!-- Info banner about sync requirements -->
          <div
            class="p-3 bg-blue-50 dark:bg-blue-500/10 border border-blue-300 dark:border-blue-500/30 rounded-lg"
          >
            <div class="flex gap-2">
              <Info class="w-4 h-4 text-blue-600 dark:text-blue-400 flex-shrink-0 mt-0.5" />
              <div class="text-xs text-blue-700 dark:text-blue-300">
                <p class="font-medium mb-1">{$t('settings.howSyncWorks')}</p>
                <ul class="list-disc list-inside space-y-0.5 text-blue-700/90 dark:text-blue-300/80">
                  <li>{$t('settings.syncInfoRfidOnly')}</li>
                  <li>{$t('settings.syncInfoAutoCreate')}</li>
                  <li>{$t('settings.syncInfoThirdPartySkipped')}</li>
                </ul>
                <p class="font-medium mt-2 mb-1">{$t('settings.linkingExistingSpools')}</p>
                <p class="text-blue-700/90 dark:text-blue-300/80">
                  {$t('settings.linkingExistingSpoolsDesc')}
                </p>
              </div>
            </div>
          </div>

          <!-- URL input -->
          <div>
            <label for="settings-spoolman-url" class="block text-sm text-bambu-gray mb-1">
              {$t('settings.spoolmanUrl')}
            </label>
            <input
              id="settings-spoolman-url"
              type="text"
              placeholder="http://192.168.1.100:7912"
              value={localUrl}
              oninput={(e) => (localUrl = e.currentTarget.value)}
              class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white placeholder-bambu-gray/50 focus:border-bambu-green focus:outline-none"
            />
            <p class="text-xs text-bambu-gray mt-1">
              {$t('settings.spoolmanUrlHint')}
            </p>
          </div>

          <!-- Sync mode -->
          <div>
            <label for="settings-sync-mode" class="block text-sm text-bambu-gray mb-1">
              {$t('settings.syncMode')}
            </label>
            <select
              id="settings-sync-mode"
              value={localSyncMode}
              onchange={(e) => (localSyncMode = e.currentTarget.value)}
              class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none"
            >
              <option value="auto">{$t('settings.syncModeAuto')}</option>
              <option value="manual">{$t('settings.syncModeManual')}</option>
            </select>
            <p class="text-xs text-bambu-gray mt-1">
              {localSyncMode === 'auto' ? $t('settings.syncModeAutoDesc') : $t('settings.syncModeManualDesc')}
            </p>
          </div>

          <!-- Disable Weight Sync toggle - only show when sync mode is auto -->
          {#if localSyncMode === 'auto'}<div class="flex items-center justify-between">
              <div>
                <p class="text-white">{$t('spoolman.disableWeightSync')}</p>
                <p class="text-sm text-bambu-gray">
                  {$t('spoolman.disableWeightSyncDesc')}
                </p>
              </div>
              <label class="relative inline-flex items-center cursor-pointer">
                <input
                  type="checkbox"
                  checked={localDisableWeightSync}
                  onchange={(e) => (localDisableWeightSync = e.currentTarget.checked)}
                  class="sr-only peer"
                />
                <div
                  class="w-11 h-6 bg-bambu-dark-tertiary peer-focus:outline-none rounded-full peer peer-checked:after:translate-x-full peer-checked:after:border-white after:content-[''] after:absolute after:top-[2px] after:left-[2px] after:bg-white after:rounded-full after:h-5 after:w-5 after:transition-all peer-checked:bg-bambu-green"
                ></div>
              </label>
            </div>{/if}

          <!-- Report Partial Usage toggle - only show when weight sync is disabled -->
          {#if localDisableWeightSync}<div class="flex items-center justify-between">
              <div>
                <p class="text-white">{$t('spoolman.reportPartialUsage')}</p>
                <p class="text-sm text-bambu-gray">
                  {$t('spoolman.reportPartialUsageDesc')}
                </p>
              </div>
              <label class="relative inline-flex items-center cursor-pointer">
                <input
                  type="checkbox"
                  checked={localReportPartialUsage}
                  onchange={(e) => (localReportPartialUsage = e.currentTarget.checked)}
                  class="sr-only peer"
                />
                <div
                  class="w-11 h-6 bg-bambu-dark-tertiary peer-focus:outline-none rounded-full peer peer-checked:after:translate-x-full peer-checked:after:border-white after:content-[''] after:absolute after:top-[2px] after:left-[2px] after:bg-white after:rounded-full after:h-5 after:w-5 after:transition-all peer-checked:bg-bambu-green"
                ></div>
              </label>
            </div>{/if}

          <!-- Connection status -->
          <div class="pt-2 border-t border-bambu-dark-tertiary">
            <div class="flex items-center justify-between mb-3">
              <div class="flex items-center gap-2">
                <span class="text-sm text-bambu-gray">{$t('settings.status')}:</span>
                {#if statusLoading}<Loader2
                    class="w-4 h-4 text-bambu-gray animate-spin"
                  />{:else}{#if status?.connected}<span
                      class="flex items-center gap-1 text-sm text-green-500"
                    >
                      <Check class="w-4 h-4" />
                      {$t('settings.spoolmanConnected')}
                    </span>{:else}<span class="flex items-center gap-1 text-sm text-red-500">
                      <X class="w-4 h-4" />
                      {$t('settings.spoolmanDisconnected')}
                    </span>{/if}{/if}
              </div>
              <div class="flex gap-2">
                {#if status?.connected}<Button
                    variant="secondary"
                    size="sm"
                    onclick={() => disconnectMutation.mutate()}
                    disabled={disconnectMutation.isPending}
                  >
                    {#if disconnectMutation.isPending}<Loader2 class="w-4 h-4 animate-spin" />{:else}<Link2Off
                        class="w-4 h-4"
                      />{/if}
                    {$t('settings.disconnect')}
                  </Button>{:else}<Button
                    size="sm"
                    onclick={() => connectMutation.mutate()}
                    disabled={connectMutation.isPending || !localUrl}
                  >
                    {#if connectMutation.isPending}<Loader2 class="w-4 h-4 animate-spin" />{:else}<Link2
                        class="w-4 h-4"
                      />{/if}
                    {$t('settings.connect')}
                  </Button>{/if}
              </div>
            </div>

            <!-- Error display -->
            {#if connectMutation.isError || disconnectMutation.isError}<div
                class="mb-3 p-2 bg-red-100 dark:bg-red-500/20 border border-red-300 dark:border-red-500/50 rounded text-sm text-red-700 dark:text-red-400"
              >
                {((connectMutation.error || disconnectMutation.error) as Error).message}
              </div>{/if}

            <!-- Manual sync section -->
            {#if status?.connected}<div class="space-y-3">
                <div>
                  <p class="text-sm text-white">{$t('settings.syncAmsData')}</p>
                  <p class="text-xs text-bambu-gray">
                    {$t('settings.syncAmsDataDesc')}
                  </p>
                </div>
                <div class="flex items-center gap-2">
                  <!-- Printer selector -->
                  <div class="relative flex-1">
                    <select
                      value={selectedPrinterId}
                      onchange={(e) =>
                        (selectedPrinterId =
                          e.currentTarget.value === 'all' ? 'all' : Number(e.currentTarget.value))}
                      class="w-full px-3 py-2 pr-8 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white text-sm focus:border-bambu-green focus:outline-none appearance-none cursor-pointer"
                    >
                      <option value="all">{$t('settings.allPrinters')}</option>
                      {#each printers?.filter((printer: Printer) => printer.capabilities.ams) ?? [] as printer (printer.id)}
                        <option value={printer.id}>
                          {printer.name}
                        </option>
                      {/each}
                    </select>
                    <ChevronDown
                      class="absolute right-2 top-1/2 -translate-y-1/2 w-4 h-4 text-bambu-gray pointer-events-none"
                    />
                  </div>
                  <!-- Sync button -->
                  <Button variant="secondary" size="sm" onclick={handleSync} disabled={isSyncing}>
                    {#if isSyncing}<Loader2 class="w-4 h-4 animate-spin" />{:else}<RefreshCw
                        class="w-4 h-4"
                      />{/if}
                    {$t('spoolman.sync')}
                  </Button>
                </div>
              </div>{/if}

            <!-- Spoolman AMS weight sync -->
            {#if status?.connected}<div class="mt-4 pt-4 border-t border-bambu-dark-tertiary">
                <div class="flex items-center justify-between">
                  <div>
                    <p class="text-sm text-white">{$t('settings.spoolmanAmsSyncButton')}</p>
                    <p class="text-xs text-bambu-gray">{$t('settings.spoolmanAmsSyncMessage')}</p>
                  </div>
                  <Button
                    variant="secondary"
                    size="sm"
                    onclick={() => (showSpoolmanAmsSyncConfirm = true)}
                    disabled={spoolmanAmsSyncMutation.isPending}
                  >
                    {#if spoolmanAmsSyncMutation.isPending}<Loader2
                        class="w-4 h-4 animate-spin"
                      />{:else}<RefreshCw class="w-4 h-4" />{/if}
                    {spoolmanAmsSyncMutation.isPending
                      ? $t('settings.spoolmanAmsSyncing')
                      : $t('settings.spoolmanAmsSyncButton')}
                  </Button>
                </div>
              </div>{/if}

            <!-- Sync result -->
            {#if syncSuccess && syncResult}<div class="mt-3 space-y-2">
                <!-- Main result -->
                <div
                  class={`p-2 rounded text-sm ${
                    syncResult.success
                      ? 'bg-green-100 dark:bg-green-500/20 border border-green-300 dark:border-green-500/50 text-green-700 dark:text-green-400'
                      : 'bg-yellow-100 dark:bg-yellow-500/20 border border-yellow-300 dark:border-yellow-500/50 text-yellow-700 dark:text-yellow-400'
                  }`}
                >
                  {syncResult.success
                    ? `Synced ${syncResult.synced_count} spool${syncResult.synced_count !== 1 ? 's' : ''} successfully`
                    : `Synced ${syncResult.synced_count} spool${syncResult.synced_count !== 1 ? 's' : ''} with ${syncResult.errors.length} error${syncResult.errors.length !== 1 ? 's' : ''}`}
                </div>

                <!-- Skipped spools -->
                {#if syncResult.skipped_count > 0}<div
                    class="p-2 bg-amber-50 dark:bg-amber-500/10 border border-amber-300 dark:border-amber-500/30 rounded text-sm"
                  >
                    <div class="flex items-center justify-between text-amber-700 dark:text-amber-400 mb-1">
                      <div class="flex items-center gap-1.5">
                        <AlertTriangle class="w-3.5 h-3.5" />
                        <span class="font-medium">
                          {syncResult.skipped_count} spool{syncResult.skipped_count !== 1 ? 's' : ''} skipped
                        </span>
                      </div>
                      {#if syncResult.skipped_count > 5}<button
                          onclick={() => (showAllSkipped = !showAllSkipped)}
                          class="text-xs text-amber-700 dark:text-amber-400 hover:text-amber-800 dark:hover:text-amber-300 underline"
                        >
                          {showAllSkipped ? 'Show less' : 'Show all'}
                        </button>{/if}
                    </div>
                    <ul class="text-xs text-amber-700/90 dark:text-amber-300/80 space-y-0.5">
                      {#each showAllSkipped ? syncResult.skipped : syncResult.skipped.slice(0, 5) as s, i (i)}
                        <li class="flex items-center gap-2">
                          {#if s.color}<span
                              class="w-3 h-3 rounded-full border border-black/20"
                              style:background-color={`#${s.color}`}
                            ></span>{/if}
                          <span>{s.location}</span>
                          <span class="text-amber-700/70 dark:text-amber-300/60">- {s.reason}</span>
                        </li>
                      {/each}
                      {#if !showAllSkipped && syncResult.skipped_count > 5}<li
                          class="text-amber-700/70 dark:text-amber-300/60 italic"
                        >
                          ...and {syncResult.skipped_count - 5} more
                        </li>{/if}
                    </ul>
                  </div>{/if}

                <!-- Errors -->
                {#if syncResult.errors.length > 0}<div
                    class="p-2 bg-red-50 dark:bg-red-500/10 border border-red-300 dark:border-red-500/30 rounded text-sm"
                  >
                    <div class="text-red-700 dark:text-red-400 font-medium mb-1">Errors:</div>
                    <ul class="text-xs text-red-700/90 dark:text-red-300/80 space-y-0.5">
                      {#each syncResult.errors as err, i (i)}
                        <li>{err}</li>
                      {/each}
                    </ul>
                  </div>{/if}
              </div>{/if}
          </div>
        </div>{/if}
    </CardContent>

    {#if showAmsSyncConfirm}<ConfirmModal
        title={$t('settings.amsSyncTitle')}
        message={$t('settings.amsSyncMessage')}
        confirmText={$t('settings.amsSyncButton')}
        variant="warning"
        isLoading={amsSyncMutation.isPending}
        loadingText={$t('settings.amsSyncing')}
        onConfirm={() => amsSyncMutation.mutate()}
        onCancel={() => (showAmsSyncConfirm = false)}
      />{/if}

    {#if showSpoolmanAmsSyncConfirm}<ConfirmModal
        title={$t('settings.spoolmanAmsSyncTitle')}
        message={$t('settings.spoolmanAmsSyncMessage')}
        confirmText={$t('settings.spoolmanAmsSyncButton')}
        variant="warning"
        isLoading={spoolmanAmsSyncMutation.isPending}
        loadingText={$t('settings.spoolmanAmsSyncing')}
        onConfirm={() => spoolmanAmsSyncMutation.mutate()}
        onCancel={() => (showSpoolmanAmsSyncConfirm = false)}
      />{/if}
  </Card>
{/if}
