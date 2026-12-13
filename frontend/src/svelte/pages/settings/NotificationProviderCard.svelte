<script lang="ts">
  import { showToast } from '../../toast.svelte';
  import {
    Bell,
    Trash2,
    Settings2,
    Edit2,
    Send,
    Loader2,
    CheckCircle,
    XCircle,
    Moon,
    Clock,
    ChevronDown,
    ChevronUp,
    Calendar,
  } from '@lucide/svelte';
  import { api } from '../../../api/client';
  import { formatDateOnly, parseUTCDate } from '../../../utils/date';
  import { type NotificationProvider, type NotificationProviderUpdate } from '../../../api/client';
  import Card from './Card.svelte';
  import CardContent from './CardContent.svelte';
  import Button from '../../Button.svelte';
  import ConfirmModal from './ConfirmModal.svelte';
  import Toggle from './Toggle.svelte';
  import { t } from '../../i18n';
  import { queryClient, createQuery, createMutation as mutation } from '../inventory/query.svelte';

  interface NotificationProviderCardProps {
    provider: NotificationProvider;
    onEdit: (provider: NotificationProvider) => void;
  }

  let { provider, onEdit }: NotificationProviderCardProps = $props();

  let showDeleteConfirm = $state(false);

  let isExpanded = $state(false);

  let testResult = $state.raw<{ success: boolean; message: string } | null>(null);

  // Fetch printers for linking
  const printersRequest = createQuery(() => ({
    queryKey: ['printers'],
    queryFn: api.getPrinters,
  }));
  const { data: printers } = $derived(printersRequest.current);

  const linkedPrinter = $derived(printers?.find((p) => p.id === provider.printer_id));

  // Update mutation
  const updateMutation = mutation({
    mutationFn: (data: NotificationProviderUpdate) => api.updateNotificationProvider(provider.id, data),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['notification-providers'] });
    },
    onError: (error) => showToast(error.message, 'error'),
  });

  // Delete mutation
  const deleteMutation = mutation({
    mutationFn: () => api.deleteNotificationProvider(provider.id),
    onError: (error) => showToast(error.message, 'error'),
    onSuccess: () => {
      showDeleteConfirm = false;
      queryClient.invalidateQueries({ queryKey: ['notification-providers'] });
    },
  });

  // Test mutation
  const testMutation = mutation({
    mutationFn: () => api.testNotificationProvider(provider.id),
    onSuccess: (result) => {
      testResult = result;
      queryClient.invalidateQueries({ queryKey: ['notification-providers'] });
    },
    onError: (err: Error) => {
      testResult = { success: false, message: err.message };
    },
  });

  // Format time for display
  const formatTime = (time: string | null) => {
    if (!time) return '';
    return time;
  };
</script>

<Card className="relative">
  <CardContent className="p-3">
    <!-- Header Row -->
    <div class={`flex items-start justify-between ${provider.enabled ? 'mb-3' : 'mb-0'}`}>
      <div class="flex items-center gap-3">
        <div class={`p-2 rounded-lg ${provider.enabled ? 'bg-bambu-green/20' : 'bg-bambu-dark'}`}>
          <Bell class={`w-5 h-5 ${provider.enabled ? 'text-bambu-green' : 'text-bambu-gray'}`} />
        </div>
        <div>
          <h3 class="font-medium text-white">{provider.name}</h3>
          <p class="text-sm text-bambu-gray">
            {$t(`notifications.providerTypes.${provider.provider_type}`, provider.provider_type)}
          </p>
        </div>
      </div>

      <!-- Quick enable/disable toggle + Status indicator -->
      <div class="flex items-center gap-3">
        {#if provider.last_success}<span class="text-xs text-status-ok hidden sm:inline">
            {$t('notifications.lastSuccess', { date: formatDateOnly(provider.last_success) })}
          </span>{/if}
        <!-- Only show error if it's more recent than last success -->
        {#if provider.last_error && provider.last_error_at && (!provider.last_success || (parseUTCDate(provider.last_error_at)?.getTime() || 0) > (parseUTCDate(provider.last_success)?.getTime() || 0))}<span
            class="text-xs text-status-error"
            title={provider.last_error}
          >
            {$t('notifications.error')}
          </span>{/if}
        <Toggle
          checked={provider.enabled}
          ariaLabel={`${$t('notifications.enabled')}: ${provider.name}`}
          onChange={(checked) => updateMutation.mutate({ enabled: checked })}
        />
      </div>
    </div>

    {#if provider.enabled}
      <!-- Linked Printer -->
      {#if linkedPrinter}<div class="mb-3 px-2 py-1.5 bg-bambu-dark rounded-lg">
          <span class="text-xs text-bambu-gray">{$t('notifications.printer')} </span>
          <span class="text-sm text-white">{linkedPrinter.name}</span>
        </div>{/if}
      {#if !linkedPrinter && !provider.printer_id}<div class="mb-3 px-2 py-1.5 bg-bambu-dark rounded-lg">
          <span class="text-xs text-bambu-gray">{$t('notifications.allPrinters')}</span>
        </div>{/if}

      <!-- Event summary - show all event tags -->
      <div class="mb-3 flex flex-wrap gap-1">
        {#if provider.on_print_start}<span
            class="px-2 py-0.5 bg-blue-100 dark:bg-blue-500/20 text-blue-700 dark:text-blue-400 text-xs rounded"
          >
            {$t('notifications.start')}
          </span>{/if}
        {#if provider.on_plate_not_empty}<span
            class="px-2 py-0.5 bg-rose-100 dark:bg-rose-600/20 text-rose-700 dark:text-rose-300 text-xs rounded"
          >
            {$t('notifications.plateCheck')}
          </span>{/if}
        {#if provider.on_print_complete}<span
            class="px-2 py-0.5 bg-bambu-green/20 text-bambu-green text-xs rounded"
          >
            {$t('notifications.complete')}
          </span>{/if}
        {#if provider.on_print_failed}<span
            class="px-2 py-0.5 bg-red-100 dark:bg-red-500/20 text-red-700 dark:text-red-400 text-xs rounded"
          >
            {$t('notifications.failed')}
          </span>{/if}
        {#if provider.on_print_stopped}<span
            class="px-2 py-0.5 bg-orange-100 dark:bg-orange-500/20 text-orange-700 dark:text-orange-400 text-xs rounded"
          >
            {$t('notifications.stopped')}
          </span>{/if}
        {#if provider.on_print_progress}<span
            class="px-2 py-0.5 bg-yellow-100 dark:bg-yellow-500/20 text-yellow-700 dark:text-yellow-400 text-xs rounded"
          >
            {$t('notifications.progress')}
          </span>{/if}
        {#if provider.on_printer_offline}<span
            class="px-2 py-0.5 bg-gray-500/20 text-gray-400 text-xs rounded"
          >
            {$t('notifications.offline')}
          </span>{/if}
        {#if provider.on_printer_error}<span
            class="px-2 py-0.5 bg-rose-100 dark:bg-rose-500/20 text-rose-700 dark:text-rose-400 text-xs rounded"
          >
            {$t('notifications.error')}
          </span>{/if}
        {#if provider.on_ai_failure_detection}<span
            class="px-2 py-0.5 bg-fuchsia-100 dark:bg-fuchsia-500/20 text-fuchsia-700 dark:text-fuchsia-300 text-xs rounded"
          >
            {$t('notifications.aiFailureDetection')}
          </span>{/if}
        {#if provider.on_filament_low}<span
            class="px-2 py-0.5 bg-cyan-100 dark:bg-cyan-500/20 text-cyan-700 dark:text-cyan-400 text-xs rounded"
          >
            {$t('notifications.lowFilament')}
          </span>{/if}
        {#if provider.on_maintenance_due}<span
            class="px-2 py-0.5 bg-purple-100 dark:bg-purple-500/20 text-purple-700 dark:text-purple-400 text-xs rounded"
          >
            {$t('notifications.maintenance')}
          </span>{/if}
        {#if provider.on_ams_humidity_high}<span
            class="px-2 py-0.5 bg-blue-100 dark:bg-blue-600/20 text-blue-700 dark:text-blue-300 text-xs rounded"
          >
            {$t('notifications.amsHumidity')}
          </span>{/if}
        {#if provider.on_ams_temperature_high}<span
            class="px-2 py-0.5 bg-orange-100 dark:bg-orange-600/20 text-orange-700 dark:text-orange-300 text-xs rounded"
          >
            {$t('notifications.amsTemp')}
          </span>{/if}
        {#if provider.on_ams_ht_humidity_high}<span
            class="px-2 py-0.5 bg-cyan-100 dark:bg-cyan-600/20 text-cyan-700 dark:text-cyan-300 text-xs rounded"
          >
            {$t('notifications.amsHtHumidity')}
          </span>{/if}
        {#if provider.on_ams_ht_temperature_high}<span
            class="px-2 py-0.5 bg-amber-100 dark:bg-amber-600/20 text-amber-700 dark:text-amber-300 text-xs rounded"
          >
            {$t('notifications.amsHtTemp')}
          </span>{/if}
        {#if provider.on_bed_cooled}<span
            class="px-2 py-0.5 bg-teal-100 dark:bg-teal-500/20 text-teal-700 dark:text-teal-400 text-xs rounded"
          >
            {$t('notifications.bedCooled')}
          </span>{/if}
        {#if provider.on_first_layer_complete}<span
            class="px-2 py-0.5 bg-emerald-100 dark:bg-emerald-600/20 text-emerald-700 dark:text-emerald-300 text-xs rounded"
          >
            {$t('notifications.firstLayer')}
          </span>{/if}
        {#if provider.on_print_missing_spool_assignment}<span
            class="px-2 py-0.5 bg-amber-100 dark:bg-amber-500/20 text-amber-700 dark:text-amber-300 text-xs rounded"
          >
            {$t('notifications.missingSpoolAssignmentLabel')}
          </span>{/if}
        {#if provider.on_stock_reorder_alert}<span
            class="px-2 py-0.5 bg-lime-100 dark:bg-lime-500/20 text-lime-700 dark:text-lime-400 text-xs rounded"
          >
            {$t('notifications.stockReorderAlert')}
          </span>{/if}
        {#if provider.on_stock_break_alert}<span
            class="px-2 py-0.5 bg-red-100 dark:bg-red-600/20 text-red-700 dark:text-red-300 text-xs rounded"
          >
            {$t('notifications.stockBreakAlert')}
          </span>{/if}
        {#if provider.quiet_hours_enabled}<span
            class="px-2 py-0.5 bg-indigo-100 dark:bg-indigo-500/20 text-indigo-700 dark:text-indigo-400 text-xs rounded flex items-center gap-1"
          >
            <Moon class="w-3 h-3" />
            {$t('notifications.quiet')}
          </span>{/if}
        {#if provider.daily_digest_enabled}<span
            class="px-2 py-0.5 bg-emerald-100 dark:bg-emerald-500/20 text-emerald-700 dark:text-emerald-400 text-xs rounded flex items-center gap-1"
          >
            <Calendar class="w-3 h-3" />
            {$t('notifications.digest', { time: provider.daily_digest_time })}
          </span>{/if}
      </div>

      <!-- Test Button -->
      <div class="mb-3">
        <Button
          size="sm"
          variant="secondary"
          disabled={testMutation.isPending}
          onclick={() => {
            testResult = null;
            testMutation.mutate();
          }}
          class="w-full"
        >
          {#if testMutation.isPending}<Loader2 class="w-4 h-4 animate-spin" />{:else}<Send
              class="w-4 h-4"
            />{/if}
          {$t('notifications.sendTestNotification')}
        </Button>
      </div>

      <!-- Test Result -->
      {#if testResult}<div
          class={`mb-3 p-2 rounded-lg flex items-center gap-2 text-sm ${
            testResult.success
              ? 'bg-bambu-green/20 text-bambu-green'
              : 'bg-red-100 dark:bg-red-500/20 text-red-700 dark:text-red-400'
          }`}
        >
          {#if testResult.success}<CheckCircle class="w-4 h-4" />{:else}<XCircle class="w-4 h-4" />{/if}
          <span>{testResult.message}</span>
        </div>{/if}
    {/if}
    <!-- Toggle Settings Panel -->
    <button
      onclick={() => (isExpanded = !isExpanded)}
      class={`w-full flex items-center justify-between py-2 text-sm text-bambu-gray hover:text-white transition-colors ${provider.enabled ? 'border-t border-bambu-dark-tertiary' : 'mt-2 border-t border-bambu-dark-tertiary'}`}
    >
      <span class="flex items-center gap-2">
        <Settings2 class="w-4 h-4" />
        {$t('notifications.eventSettings')}
      </span>
      {#if isExpanded}<ChevronUp class="w-4 h-4" />{:else}<ChevronDown class="w-4 h-4" />{/if}
    </button>

    <!-- Expanded Settings -->
    {#if isExpanded}<div class="pt-3 border-t border-bambu-dark-tertiary space-y-4">
        <!-- Enabled Toggle -->
        <div class="flex items-center justify-between">
          <div>
            <p class="text-sm text-white">{$t('notifications.enabled')}</p>
            <p class="text-xs text-bambu-gray">{$t('notifications.sendFromProvider')}</p>
          </div>
          <Toggle
            checked={provider.enabled}
            ariaLabel={`${$t('notifications.enabled')}: ${provider.name}`}
            onChange={(checked) => updateMutation.mutate({ enabled: checked })}
          />
        </div>

        <!-- Print Lifecycle Events -->
        <div class="space-y-2">
          <p class="text-xs text-bambu-gray uppercase tracking-wide">{$t('notifications.printEvents')}</p>

          <div class="flex items-center justify-between">
            <p class="text-sm text-white">{$t('notifications.printStarted')}</p>
            <Toggle
              checked={provider.on_print_start}
              ariaLabel={`${$t('notifications.printEvents')}: ${$t('notifications.printStarted')}`}
              onChange={(checked) => updateMutation.mutate({ on_print_start: checked })}
            />
          </div>

          <div class="flex items-center justify-between">
            <div>
              <p class="text-sm text-white">{$t('notifications.plateNotEmpty')}</p>
              <p class="text-xs text-bambu-gray">{$t('notifications.plateNotEmptyDescription')}</p>
            </div>
            <Toggle
              checked={provider.on_plate_not_empty ?? true}
              ariaLabel={`${$t('notifications.printEvents')}: ${$t('notifications.plateNotEmpty')}`}
              onChange={(checked) => updateMutation.mutate({ on_plate_not_empty: checked })}
            />
          </div>

          <div class="flex items-center justify-between">
            <p class="text-sm text-white">{$t('notifications.printCompleted')}</p>
            <Toggle
              checked={provider.on_print_complete}
              ariaLabel={`${$t('notifications.printEvents')}: ${$t('notifications.printCompleted')}`}
              onChange={(checked) => updateMutation.mutate({ on_print_complete: checked })}
            />
          </div>

          <div class="flex items-center justify-between">
            <div>
              <p class="text-sm text-white">{$t('notifications.bedCooledLabel')}</p>
              <p class="text-xs text-bambu-gray">{$t('notifications.bedCooledDescription')}</p>
            </div>
            <Toggle
              checked={provider.on_bed_cooled ?? false}
              ariaLabel={`${$t('notifications.printEvents')}: ${$t('notifications.bedCooledLabel')}`}
              onChange={(checked) => updateMutation.mutate({ on_bed_cooled: checked })}
            />
          </div>

          <div class="flex items-center justify-between">
            <div>
              <p class="text-sm text-white">{$t('notifications.firstLayerCompleteLabel')}</p>
              <p class="text-xs text-bambu-gray">{$t('notifications.firstLayerCompleteDescription')}</p>
            </div>
            <Toggle
              checked={provider.on_first_layer_complete ?? false}
              ariaLabel={`${$t('notifications.printEvents')}: ${$t('notifications.firstLayerCompleteLabel')}`}
              onChange={(checked) => updateMutation.mutate({ on_first_layer_complete: checked })}
            />
          </div>

          <div class="flex items-center justify-between">
            <div>
              <p class="text-sm text-white">{$t('notifications.missingSpoolAssignmentLabel')}</p>
              <p class="text-xs text-bambu-gray">{$t('notifications.missingSpoolAssignmentDescription')}</p>
            </div>
            <Toggle
              checked={provider.on_print_missing_spool_assignment ?? false}
              ariaLabel={`${$t('notifications.printEvents')}: ${$t('notifications.missingSpoolAssignmentLabel')}`}
              onChange={(checked) => updateMutation.mutate({ on_print_missing_spool_assignment: checked })}
            />
          </div>

          <div class="flex items-center justify-between">
            <p class="text-sm text-white">{$t('notifications.printFailed')}</p>
            <Toggle
              checked={provider.on_print_failed}
              ariaLabel={`${$t('notifications.printEvents')}: ${$t('notifications.printFailed')}`}
              onChange={(checked) => updateMutation.mutate({ on_print_failed: checked })}
            />
          </div>

          <div class="flex items-center justify-between">
            <p class="text-sm text-white">{$t('notifications.printStopped')}</p>
            <Toggle
              checked={provider.on_print_stopped}
              ariaLabel={`${$t('notifications.printEvents')}: ${$t('notifications.printStopped')}`}
              onChange={(checked) => updateMutation.mutate({ on_print_stopped: checked })}
            />
          </div>

          <div class="flex items-center justify-between">
            <div>
              <p class="text-sm text-white">{$t('notifications.progressMilestones')}</p>
              <p class="text-xs text-bambu-gray">{$t('notifications.progressMilestonesDescription')}</p>
            </div>
            <Toggle
              checked={provider.on_print_progress}
              ariaLabel={`${$t('notifications.printEvents')}: ${$t('notifications.progressMilestones')}`}
              onChange={(checked) => updateMutation.mutate({ on_print_progress: checked })}
            />
          </div>
        </div>

        <!-- Printer Status Events -->
        <div class="space-y-2">
          <p class="text-xs text-bambu-gray uppercase tracking-wide">{$t('notifications.printerStatus')}</p>

          <div class="flex items-center justify-between">
            <p class="text-sm text-white">{$t('notifications.printerOffline')}</p>
            <Toggle
              checked={provider.on_printer_offline}
              ariaLabel={`${$t('notifications.printerStatus')}: ${$t('notifications.printerOffline')}`}
              onChange={(checked) => updateMutation.mutate({ on_printer_offline: checked })}
            />
          </div>

          <div class="flex items-center justify-between">
            <p class="text-sm text-white">{$t('notifications.printerError')}</p>
            <Toggle
              checked={provider.on_printer_error}
              ariaLabel={`${$t('notifications.printerStatus')}: ${$t('notifications.printerError')}`}
              onChange={(checked) => updateMutation.mutate({ on_printer_error: checked })}
            />
          </div>

          <div class="flex items-center justify-between">
            <div>
              <p class="text-sm text-white">{$t('notifications.aiFailureDetection')}</p>
              <p class="text-xs text-bambu-gray">{$t('notifications.aiFailureDetectionDescription')}</p>
            </div>
            <Toggle
              checked={provider.on_ai_failure_detection ?? false}
              ariaLabel={`${$t('notifications.printerStatus')}: ${$t('notifications.aiFailureDetection')}`}
              onChange={(checked) => updateMutation.mutate({ on_ai_failure_detection: checked })}
            />
          </div>

          <div class="flex items-center justify-between">
            <p class="text-sm text-white">{$t('notifications.lowFilamentLabel')}</p>
            <Toggle
              checked={provider.on_filament_low}
              ariaLabel={`${$t('notifications.printerStatus')}: ${$t('notifications.lowFilamentLabel')}`}
              onChange={(checked) => updateMutation.mutate({ on_filament_low: checked })}
            />
          </div>

          <div class="flex items-center justify-between">
            <div>
              <p class="text-sm text-white">{$t('notifications.maintenanceDue')}</p>
              <p class="text-xs text-bambu-gray">{$t('notifications.maintenanceDueDescription')}</p>
            </div>
            <Toggle
              checked={provider.on_maintenance_due ?? false}
              ariaLabel={`${$t('notifications.printerStatus')}: ${$t('notifications.maintenanceDue')}`}
              onChange={(checked) => updateMutation.mutate({ on_maintenance_due: checked })}
            />
          </div>
        </div>

        <!-- AMS Environmental Alarms (regular AMS) -->
        <div class="space-y-2">
          <p class="text-xs text-bambu-gray uppercase tracking-wide">{$t('notifications.amsAlarms')}</p>

          <div class="flex items-center justify-between">
            <div>
              <p class="text-sm text-white">{$t('notifications.amsHumidityHigh')}</p>
              <p class="text-xs text-bambu-gray">{$t('notifications.amsHumidityHighDescription')}</p>
            </div>
            <Toggle
              checked={provider.on_ams_humidity_high ?? false}
              ariaLabel={`${$t('notifications.amsAlarms')}: ${$t('notifications.amsHumidityHigh')}`}
              onChange={(checked) => updateMutation.mutate({ on_ams_humidity_high: checked })}
            />
          </div>

          <div class="flex items-center justify-between">
            <div>
              <p class="text-sm text-white">{$t('notifications.amsTemperatureHigh')}</p>
              <p class="text-xs text-bambu-gray">{$t('notifications.amsTemperatureHighDescription')}</p>
            </div>
            <Toggle
              checked={provider.on_ams_temperature_high ?? false}
              ariaLabel={`${$t('notifications.amsAlarms')}: ${$t('notifications.amsTemperatureHigh')}`}
              onChange={(checked) => updateMutation.mutate({ on_ams_temperature_high: checked })}
            />
          </div>
        </div>

        <!-- AMS-HT Environmental Alarms -->
        <div class="space-y-2">
          <p class="text-xs text-bambu-gray uppercase tracking-wide">{$t('notifications.amsHtAlarms')}</p>

          <div class="flex items-center justify-between">
            <div>
              <p class="text-sm text-white">{$t('notifications.amsHtHumidityHigh')}</p>
              <p class="text-xs text-bambu-gray">{$t('notifications.amsHtHumidityHighDescription')}</p>
            </div>
            <Toggle
              checked={provider.on_ams_ht_humidity_high ?? false}
              ariaLabel={`${$t('notifications.amsHtAlarms')}: ${$t('notifications.amsHtHumidityHigh')}`}
              onChange={(checked) => updateMutation.mutate({ on_ams_ht_humidity_high: checked })}
            />
          </div>

          <div class="flex items-center justify-between">
            <div>
              <p class="text-sm text-white">{$t('notifications.amsHtTemperatureHigh')}</p>
              <p class="text-xs text-bambu-gray">{$t('notifications.amsHtTemperatureHighDescription')}</p>
            </div>
            <Toggle
              checked={provider.on_ams_ht_temperature_high ?? false}
              ariaLabel={`${$t('notifications.amsHtAlarms')}: ${$t('notifications.amsHtTemperatureHigh')}`}
              onChange={(checked) => updateMutation.mutate({ on_ams_ht_temperature_high: checked })}
            />
          </div>
        </div>

        <!-- Inventory Stock Alerts -->
        <div class="space-y-2">
          <p class="text-xs text-bambu-gray uppercase tracking-wide">{$t('notifications.inventoryAlerts')}</p>

          <div class="flex items-center justify-between">
            <div>
              <p class="text-sm text-white">{$t('notifications.stockReorderAlert')}</p>
              <p class="text-xs text-bambu-gray">{$t('notifications.stockReorderAlertDescription')}</p>
            </div>
            <Toggle
              checked={provider.on_stock_reorder_alert ?? false}
              ariaLabel={`${$t('notifications.inventoryAlerts')}: ${$t('notifications.stockReorderAlert')}`}
              onChange={(checked) => updateMutation.mutate({ on_stock_reorder_alert: checked })}
            />
          </div>

          <div class="flex items-center justify-between">
            <div>
              <p class="text-sm text-white">{$t('notifications.stockBreakAlert')}</p>
              <p class="text-xs text-bambu-gray">{$t('notifications.stockBreakAlertDescription')}</p>
            </div>
            <Toggle
              checked={provider.on_stock_break_alert ?? false}
              ariaLabel={`${$t('notifications.inventoryAlerts')}: ${$t('notifications.stockBreakAlert')}`}
              onChange={(checked) => updateMutation.mutate({ on_stock_break_alert: checked })}
            />
          </div>
        </div>

        <!-- Print Queue Events -->
        <div class="space-y-2">
          <p class="text-xs text-bambu-gray uppercase tracking-wide">{$t('notifications.printQueue')}</p>

          <div class="flex items-center justify-between">
            <div>
              <p class="text-sm text-white">{$t('notifications.jobAdded')}</p>
              <p class="text-xs text-bambu-gray">{$t('notifications.jobAddedDescription')}</p>
            </div>
            <Toggle
              checked={provider.on_queue_job_added ?? false}
              ariaLabel={`${$t('notifications.printQueue')}: ${$t('notifications.jobAdded')}`}
              onChange={(checked) => updateMutation.mutate({ on_queue_job_added: checked })}
            />
          </div>

          <div class="flex items-center justify-between">
            <div>
              <p class="text-sm text-white">{$t('notifications.jobAssigned')}</p>
              <p class="text-xs text-bambu-gray">{$t('notifications.jobAssignedDescription')}</p>
            </div>
            <Toggle
              checked={provider.on_queue_job_assigned ?? false}
              ariaLabel={`${$t('notifications.printQueue')}: ${$t('notifications.jobAssigned')}`}
              onChange={(checked) => updateMutation.mutate({ on_queue_job_assigned: checked })}
            />
          </div>

          <div class="flex items-center justify-between">
            <div>
              <p class="text-sm text-white">{$t('notifications.jobStarted')}</p>
              <p class="text-xs text-bambu-gray">{$t('notifications.jobStartedDescription')}</p>
            </div>
            <Toggle
              checked={provider.on_queue_job_started ?? false}
              ariaLabel={`${$t('notifications.printQueue')}: ${$t('notifications.jobStarted')}`}
              onChange={(checked) => updateMutation.mutate({ on_queue_job_started: checked })}
            />
          </div>

          <div class="flex items-center justify-between">
            <div>
              <p class="text-sm text-white">{$t('notifications.jobWaiting')}</p>
              <p class="text-xs text-bambu-gray">{$t('notifications.jobWaitingDescription')}</p>
            </div>
            <Toggle
              checked={provider.on_queue_job_waiting ?? true}
              ariaLabel={`${$t('notifications.printQueue')}: ${$t('notifications.jobWaiting')}`}
              onChange={(checked) => updateMutation.mutate({ on_queue_job_waiting: checked })}
            />
          </div>

          <div class="flex items-center justify-between">
            <div>
              <p class="text-sm text-white">{$t('notifications.jobSkipped')}</p>
              <p class="text-xs text-bambu-gray">{$t('notifications.jobSkippedDescription')}</p>
            </div>
            <Toggle
              checked={provider.on_queue_job_skipped ?? true}
              ariaLabel={`${$t('notifications.printQueue')}: ${$t('notifications.jobSkipped')}`}
              onChange={(checked) => updateMutation.mutate({ on_queue_job_skipped: checked })}
            />
          </div>

          <div class="flex items-center justify-between">
            <div>
              <p class="text-sm text-white">{$t('notifications.jobFailed')}</p>
              <p class="text-xs text-bambu-gray">{$t('notifications.jobFailedDescription')}</p>
            </div>
            <Toggle
              checked={provider.on_queue_job_failed ?? true}
              ariaLabel={`${$t('notifications.printQueue')}: ${$t('notifications.jobFailed')}`}
              onChange={(checked) => updateMutation.mutate({ on_queue_job_failed: checked })}
            />
          </div>

          <div class="flex items-center justify-between">
            <div>
              <p class="text-sm text-white">{$t('notifications.queueComplete')}</p>
              <p class="text-xs text-bambu-gray">{$t('notifications.queueCompleteDescription')}</p>
            </div>
            <Toggle
              checked={provider.on_queue_completed ?? false}
              ariaLabel={`${$t('notifications.printQueue')}: ${$t('notifications.queueComplete')}`}
              onChange={(checked) => updateMutation.mutate({ on_queue_completed: checked })}
            />
          </div>
        </div>

        <!-- Quiet Hours -->
        <div class="space-y-2">
          <div class="flex items-center justify-between">
            <div class="flex items-center gap-2">
              <Moon class="w-4 h-4 text-purple-600 dark:text-purple-400" />
              <p class="text-sm text-white">{$t('notifications.quietHours')}</p>
            </div>
            <Toggle
              checked={provider.quiet_hours_enabled}
              ariaLabel={`${provider.name}: ${$t('notifications.quietHours')}`}
              onChange={(checked) => updateMutation.mutate({ quiet_hours_enabled: checked })}
            />
          </div>

          {#if provider.quiet_hours_enabled}<div class="pl-4 border-l-2 border-bambu-dark-tertiary space-y-2">
              <p class="text-xs text-bambu-gray">{$t('notifications.noNotificationsDuring')}</p>
              <div class="flex items-center gap-2">
                <Clock class="w-4 h-4 text-bambu-gray" />
                <span class="text-sm text-white">
                  {formatTime(provider.quiet_hours_start) || '22:00'} - {formatTime(
                    provider.quiet_hours_end,
                  ) || '07:00'}
                </span>
              </div>
              <p class="text-xs text-bambu-gray">{$t('notifications.editProviderToChangeQuietHours')}</p>
            </div>{/if}
        </div>

        <!-- Daily Digest -->
        <div class="space-y-2">
          <div class="flex items-center justify-between">
            <div class="flex items-center gap-2">
              <Calendar class="w-4 h-4 text-emerald-600 dark:text-emerald-400" />
              <p class="text-sm text-white">{$t('notifications.dailyDigest')}</p>
            </div>
            <Toggle
              checked={provider.daily_digest_enabled}
              ariaLabel={`${provider.name}: ${$t('notifications.dailyDigest')}`}
              onChange={(checked) => updateMutation.mutate({ daily_digest_enabled: checked })}
            />
          </div>

          {#if provider.daily_digest_enabled}<div
              class="pl-4 border-l-2 border-bambu-dark-tertiary space-y-2"
            >
              <p class="text-xs text-bambu-gray">{$t('notifications.batchNotifications')}</p>
              <div class="flex items-center gap-2">
                <Clock class="w-4 h-4 text-bambu-gray" />
                <span class="text-sm text-white">
                  {$t('notifications.sendAt', { time: formatTime(provider.daily_digest_time) || '08:00' })}
                </span>
              </div>
              <p class="text-xs text-bambu-gray">{$t('notifications.editProviderToChangeDigestTime')}</p>
            </div>{/if}
        </div>

        <!-- Action Buttons -->
        <div class="flex gap-2 pt-2">
          <Button size="sm" variant="secondary" onclick={() => onEdit(provider)} class="flex-1">
            <Edit2 class="w-4 h-4" />
            {$t('notifications.edit')}
          </Button>
          <Button
            size="sm"
            variant="secondary"
            onclick={() => (showDeleteConfirm = true)}
            aria-label={`${$t('notifications.deleteProvider')}: ${provider.name}`}
            class="text-red-700 dark:text-red-400 hover:text-red-800 dark:hover:text-red-300"
          >
            <Trash2 class="w-4 h-4" />
          </Button>
        </div>
      </div>{/if}
  </CardContent>
</Card>

<!-- Delete Confirmation -->
{#if showDeleteConfirm}<ConfirmModal
    title={$t('notifications.deleteProvider')}
    message={$t('notifications.deleteConfirm', { name: provider.name })}
    confirmText={$t('notifications.delete')}
    variant="danger"
    isLoading={deleteMutation.isPending}
    onConfirm={() => { if (!deleteMutation.isPending) deleteMutation.mutate(); }}
    onCancel={() => (showDeleteConfirm = false)}
  />{/if}
