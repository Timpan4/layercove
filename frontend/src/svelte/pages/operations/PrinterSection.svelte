<script lang="ts">
  import { Check, AlertTriangle, Clock, ChevronDown, ChevronUp, Edit3, Timer } from '@lucide/svelte';
  import { type PrinterMaintenanceOverview, type Permission } from '../../../api/client';
  import { focusInput } from './dialog';
  import MaintenanceCard from './MaintenanceCard.svelte';
  import Button from '../../Button.svelte';
  import { type TFunction, getIcon } from './maintenance';

  let {
    overview,
    onPerform,
    onToggle,
    onSetHours,
    hasPermission,
    t,
  }: {
    overview: PrinterMaintenanceOverview;
    onPerform: (id: number) => void;
    onToggle: (id: number, enabled: boolean) => void;
    onSetHours: (printerId: number, hours: number) => void;
    hasPermission: (permission: Permission) => boolean;
    t: TFunction;
  } = $props();

  let expanded = $state(false);
  let editingHours = $state(false);
  let hoursInput = $state('');
  const sortedItems = $derived(
    [...overview.maintenance_items].sort((a, b) => {
      // Sort by urgency first, then by type
      if (a.is_due && !b.is_due) return -1;
      if (!a.is_due && b.is_due) return 1;
      if (a.is_warning && !b.is_warning) return -1;
      if (!a.is_warning && b.is_warning) return 1;
      return a.maintenance_type_id - b.maintenance_type_id;
    }),
  );
  const nextTask = $derived(sortedItems.find((item) => item.enabled && (item.is_due || item.is_warning)));
  const handleSaveHours = () => {
    const hours = parseFloat(hoursInput);
    if (!isNaN(hours) && hours >= 0) {
      onSetHours(overview.printer_id, hours);
      editingHours = false;
    }
  };
</script>

<div class="bg-bambu-dark-secondary rounded-xl border border-bambu-dark-tertiary card-shadow overflow-hidden">
  <div class="p-5">
    <div class="flex flex-wrap items-center justify-between">
      <div class="flex flex-wrap items-center gap-4">
        <h2 class="text-xl font-semibold text-white">{overview.printer_name}</h2>
        <div class="flex items-center gap-2">
          {#if overview.due_count > 0}
            <span
              class="px-2.5 py-1 bg-red-100 text-red-700 dark:bg-red-500/20 dark:text-red-400 text-xs font-medium rounded-full flex items-center gap-1.5"
            >
              <AlertTriangle class="w-3 h-3" />
              {t('maintenance.overdueCount', { count: overview.due_count })}
            </span>
          {/if}
          {#if overview.warning_count > 0}
            <span
              class="px-2.5 py-1 bg-amber-100 text-amber-700 dark:bg-amber-500/20 dark:text-amber-400 text-xs font-medium rounded-full flex items-center gap-1.5"
            >
              <Clock class="w-3 h-3" />
              {t('maintenance.dueSoonCount', { count: overview.warning_count })}
            </span>
          {/if}
          {#if overview.due_count === 0 && overview.warning_count === 0}
            <span
              class="px-2.5 py-1 bg-bambu-green/20 text-bambu-green text-xs font-medium rounded-full flex items-center gap-1.5"
            >
              <Check class="w-3 h-3" />
              {t('maintenance.allGood')}
            </span>
          {/if}
        </div>
      </div>
      <button
        onclick={() => (expanded = !expanded)}
        class="flex items-center gap-1.5 px-3 py-1.5 text-sm text-bambu-gray hover:text-white hover:bg-bambu-dark rounded-lg transition-colors"
      >
        {#if expanded}
          <ChevronUp class="w-4 h-4" />
        {:else}
          <ChevronDown class="w-4 h-4" />
        {/if}
        {expanded ? t('common.collapse') : t('common.expand')}
      </button>
    </div>
    <div class="flex flex-wrap items-center gap-6 mt-4">
      <div class="flex items-center gap-3">
        <div class="p-2 bg-bambu-dark/50 rounded-lg"><Timer class="w-4 h-4 text-bambu-gray" /></div>
        {#if editingHours}
          <div class="flex items-center gap-2">
            <label for={`maintenance-hours-${overview.printer_id}`} class="sr-only">
              {t('maintenance.editPrintHours')}, {overview.printer_name}
            </label>
            <input
              id={`maintenance-hours-${overview.printer_id}`}
              type="number"
              value={hoursInput}
              oninput={(e) => (hoursInput = e.currentTarget.value)}
              onkeydown={(e) => {
                if (e.key === 'Enter') handleSaveHours();
                if (e.key === 'Escape') editingHours = false;
              }}
              class="w-24 px-2 py-1 bg-bambu-dark border border-bambu-dark-tertiary rounded text-white text-sm"
              min="0"
              step="1"
              use:focusInput
            />
            <span class="text-xs text-bambu-gray">{t('common.hours')}</span>
            <Button size="sm" onclick={handleSaveHours}>{t('common.save')}</Button>
            <Button size="sm" variant="secondary" onclick={() => (editingHours = false)}>
              {t('common.cancel')}
            </Button>
          </div>
        {:else}
          <button
            onclick={() => {
              if (!hasPermission('maintenance:update')) return;
              hoursInput = Math.round(overview.total_print_hours).toString();
              editingHours = true;
            }}
            class={`group ${!hasPermission('maintenance:update') ? 'cursor-not-allowed opacity-60' : ''}`}
            title={!hasPermission('maintenance:update') ? t('maintenance.noPermissionEditHours') : undefined}
          >
            <div
              class={`text-sm font-medium text-white ${hasPermission('maintenance:update') ? 'group-hover:text-bambu-green' : ''} transition-colors flex items-center gap-1`}
            >
              {Math.round(overview.total_print_hours)}
              {t('common.hours')}
              <Edit3
                class={`w-3 h-3 text-bambu-gray ${hasPermission('maintenance:update') ? 'group-hover:text-bambu-green' : ''}`}
              />
            </div>
            <div class="text-xs text-bambu-gray">{t('maintenance.totalPrintTime')}</div>
          </button>
        {/if}
      </div>
      <div class="w-px h-10 bg-bambu-dark-tertiary"></div>
      {#if nextTask}
        {@const Icon = getIcon(nextTask.maintenance_type_icon)}
        <div class="flex items-center gap-3">
          <div class={`p-2 rounded-lg ${nextTask.is_due ? 'bg-red-500/20' : 'bg-amber-500/20'}`}>
            <Icon
              class={`w-4 h-4 ${nextTask.is_due ? 'text-red-600 dark:text-red-400' : 'text-amber-600 dark:text-amber-400'}`}
            />
          </div>
          <div>
            <div
              class={`text-sm font-medium ${nextTask.is_due ? 'text-red-700 dark:text-red-400' : 'text-amber-700 dark:text-amber-400'}`}
            >
              {nextTask.maintenance_type_name}
            </div>
            <div
              class={`text-xs ${nextTask.is_due ? 'text-red-700/80 dark:text-red-400/70' : 'text-amber-700/80 dark:text-amber-400/70'}`}
            >
              {nextTask.is_due ? t('common.overdue') : t('maintenance.dueSoon')}
            </div>
          </div>
        </div>
      {/if}
    </div>
  </div>
  {#if expanded}
    <div class="p-6 pt-0 border-t border-bambu-dark-tertiary">
      <div class="grid grid-cols-1 lg:grid-cols-2 gap-3 pt-4">
        {#each sortedItems as item (item.id)}
          <MaintenanceCard {item} {onPerform} {onToggle} {hasPermission} {t} />
        {/each}
      </div>
    </div>
  {/if}
</div>
