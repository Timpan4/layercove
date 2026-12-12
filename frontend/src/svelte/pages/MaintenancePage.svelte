<script lang="ts">
  import { Wrench, Loader2 } from '@lucide/svelte';
  import { api } from '../../api/client';
  import { t as translate } from '../i18n';
  import { showToast } from '../toast.svelte';
  import { resource, action } from './operations/requests.svelte';
  import PrinterSection from './operations/PrinterSection.svelte';
  import SettingsSection from './operations/SettingsSection.svelte';
  import Button from '../Button.svelte';
  import { hasPermission } from '../auth.svelte';
  const t = $derived($translate);

  type TabType = 'status' | 'settings';
  let activeTab = $state<TabType>('status');
  const overviewRequest = resource(() => api.getMaintenanceOverview());
  const overview = $derived(overviewRequest.data);
  const isLoading = $derived(overviewRequest.isLoading);
  const typesRequest = resource(() => api.getMaintenanceTypes());
  const types = $derived(typesRequest.data);
  const performMutation = action({
    mutationFn: ({ id, notes }: { id: number; notes?: string }) => api.performMaintenance(id, notes),
    onSuccess: () => {
      void overviewRequest.refresh();
      showToast(t('maintenance.maintenanceComplete'));
    },
  });
  const updateMutation = action({
    mutationFn: ({
      id,
      data,
    }: {
      id: number;
      data: {
        custom_interval_hours?: number | null;
        custom_interval_type?: 'hours' | 'days' | null;
        enabled?: boolean;
      };
    }) => api.updateMaintenanceItem(id, data),
    onSuccess: () => {
      void overviewRequest.refresh();
    },
  });
  const updateTypeMutation = action({
    mutationFn: ({
      id,
      data,
    }: {
      id: number;
      data: Partial<{
        name: string;
        default_interval_hours: number;
        interval_type: 'hours' | 'days';
        icon: string;
        wiki_url: string | null;
      }>;
    }) => api.updateMaintenanceType(id, data),
    onSuccess: () => {
      void typesRequest.refresh();
      void overviewRequest.refresh();
      showToast(t('maintenance.typeUpdated'));
    },
  });
  const deleteTypeMutation = action({
    mutationFn: api.deleteMaintenanceType,
    onSuccess: () => {
      void typesRequest.refresh();
      void overviewRequest.refresh();
      showToast(t('maintenance.typeDeleted'));
    },
  });
  const restoreDefaultsMutation = action({
    mutationFn: api.restoreDefaultMaintenanceTypes,
    onSuccess: (data: { restored: number }) => {
      void typesRequest.refresh();
      void overviewRequest.refresh();
      showToast(t('maintenance.defaultsRestored', { count: data.restored }));
    },
  });
  const setHoursMutation = action({
    mutationFn: ({ printerId, hours }: { printerId: number; hours: number }) =>
      api.setPrinterHours(printerId, hours),
    onSuccess: () => {
      void overviewRequest.refresh();
      showToast(t('maintenance.printHoursUpdated'));
    },
  });
  const assignTypeMutation = action({
    mutationFn: ({ printerId, typeId }: { printerId: number; typeId: number }) =>
      api.assignMaintenanceType(printerId, typeId),
    onSuccess: () => {
      void overviewRequest.refresh();
      showToast(t('maintenance.printerAssigned'));
    },
  });
  const removeItemMutation = action({
    mutationFn: api.removeMaintenanceItem,
    onSuccess: () => {
      void overviewRequest.refresh();
      showToast(t('maintenance.printerRemoved'));
    },
  });
  const handlePerform = (id: number) => {
    performMutation.mutate({ id });
  };
  const handleToggle = (id: number, enabled: boolean) => {
    updateMutation.mutate({ id, data: { enabled } });
  };
  const handleSetHours = (printerId: number, hours: number) => {
    setHoursMutation.mutate({ printerId, hours });
  };
  const totalDue = $derived(overview?.reduce((sum, p) => sum + p.due_count, 0) || 0);
  const totalWarning = $derived(overview?.reduce((sum, p) => sum + p.warning_count, 0) || 0);
</script>

{#if isLoading}
  <div class="p-4 md:p-8 flex justify-center"><Loader2 class="w-8 h-8 text-bambu-green animate-spin" /></div>
{:else if overviewRequest.error}
  <div class="p-6" role="alert">
    {overviewRequest.error.message}
    <Button onclick={overviewRequest.refresh}>{t('common.retry')}</Button>
  </div>
{:else}
  <div class="p-4 md:p-8">
    <div class="mb-6">
      <h1 class="text-2xl font-bold text-white flex items-center gap-3">
        <Wrench class="w-7 h-7 text-bambu-green" />
        {t('maintenance.title')}
      </h1>
      <p class="text-bambu-gray mt-1">
        {#if activeTab === 'status'}
          {#if totalDue > 0}
            <span class="text-red-700 dark:text-red-400">{t('maintenance.dueCount', { count: totalDue })}</span>
          {/if}
          {#if totalDue > 0 && totalWarning > 0}
            {' · '}
          {/if}
          {#if totalWarning > 0}
            <span class="text-amber-700 dark:text-amber-400">
              {t('maintenance.warningCount', { count: totalWarning })}
            </span>
          {/if}
          {#if totalDue === 0 && totalWarning === 0}
            <span class="text-bambu-green">{t('maintenance.allOk')}</span>
          {/if}
        {:else}
          {t('maintenance.configureSettings')}
        {/if}
      </p>
    </div>
    <div class="flex gap-1 mb-6 border-b border-bambu-dark-tertiary">
      <button
        onclick={() => (activeTab = 'status')}
        class={`px-4 py-2 text-sm font-medium border-b-2 -mb-px transition-colors ${
          activeTab === 'status'
            ? 'text-bambu-green border-bambu-green'
            : 'text-bambu-gray border-transparent hover:text-white'
        }`}
      >
        {t('maintenance.statusTab')}
      </button>
      <button
        onclick={() => (activeTab = 'settings')}
        class={`px-4 py-2 text-sm font-medium border-b-2 -mb-px transition-colors ${
          activeTab === 'settings'
            ? 'text-bambu-green border-bambu-green'
            : 'text-bambu-gray border-transparent hover:text-white'
        }`}
      >
        {t('maintenance.settingsTab')}
      </button>
    </div>
    {#if activeTab === 'status'}
      <div class="space-y-6">
        {#if overview && overview.length > 0}
          {#each [...overview].sort((a, b) => {
            // Sort printers with issues first
            const aScore = a.due_count * 10 + a.warning_count;
            const bScore = b.due_count * 10 + b.warning_count;
            if (aScore !== bScore) return bScore - aScore;
            return a.printer_name.localeCompare(b.printer_name);
          }) as printerOverview (printerOverview.printer_id)}
            <PrinterSection
              overview={printerOverview}
              onPerform={handlePerform}
              onToggle={handleToggle}
              onSetHours={handleSetHours}
              {hasPermission}
              {t}
            />
          {/each}
        {:else}
          <div class="bg-bambu-dark-secondary rounded-xl border border-bambu-dark-tertiary card-shadow">
            <div class="p-6 text-center py-16">
              <Wrench class="w-16 h-16 mx-auto mb-4 text-bambu-gray/30" />
              <p class="text-lg font-medium text-white mb-2">{t('common.noPrinters')}</p>
              <p class="text-bambu-gray">{t('maintenance.configureSettings')}</p>
            </div>
          </div>
        {/if}
      </div>
    {:else}
      <SettingsSection
        {overview}
        types={types || []}
        onUpdateInterval={(id, data) => updateMutation.mutate({ id, data })}
        onAddType={async (data, printerIds) => {
          try {
            const newType = await api.createMaintenanceType(data);
            for (const printerId of printerIds) await api.assignMaintenanceType(printerId, newType.id);
            showToast(t('maintenance.typeUpdated'));
          } catch (error) {
            showToast(error instanceof Error ? error.message : String(error), 'error');
          } finally {
            void typesRequest.refresh();
            void overviewRequest.refresh();
          }
        }}
        onUpdateType={(id, data) => updateTypeMutation.mutate({ id, data })}
        onDeleteType={(id) => deleteTypeMutation.mutate(id)}
        onRestoreDefaults={() => restoreDefaultsMutation.mutate()}
        isRestoringDefaults={restoreDefaultsMutation.isPending}
        onAssignType={(printerId, typeId) => assignTypeMutation.mutate({ printerId, typeId })}
        onRemoveItem={(itemId) => removeItemMutation.mutate(itemId)}
        {hasPermission}
        {t}
      />
    {/if}
  </div>
{/if}
