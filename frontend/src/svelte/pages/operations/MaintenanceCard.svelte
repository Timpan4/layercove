<script lang="ts">
  import { Check, AlertTriangle, Clock, RotateCcw, Calendar, ExternalLink } from '@lucide/svelte';
  import { type MaintenanceStatus, type Permission } from '../../../api/client';
  import Button from '../../Button.svelte';
  import Toggle from './Toggle.svelte';
  import { type TFunction, getIcon, formatDuration } from './maintenance';
  import { getMaintenanceWikiUrl } from '../../../utils/maintenanceWikiUrls';

  let {
    item,
    onPerform,
    onToggle,
    hasPermission,
    t,
  }: {
    item: MaintenanceStatus;
    onPerform: (id: number) => void;
    onToggle: (id: number, enabled: boolean) => void;
    hasPermission: (permission: Permission) => boolean;
    t: TFunction;
  } = $props();

  const Icon = $derived(getIcon(item.maintenance_type_icon));
  const intervalType = $derived(item.interval_type || 'hours');
  const getProgress = () => {
    if (intervalType === 'days') {
      const daysSince = item.days_since_maintenance ?? 0;
      return Math.max(0, Math.min(100, (daysSince / item.interval_hours) * 100));
    }
    return Math.max(0, Math.min(100, ((item.interval_hours - item.hours_until_due) / item.interval_hours) * 100));
  };
  const progressPercent = $derived(getProgress());
  const getStatusColor = () => {
    if (!item.enabled) return 'text-bambu-gray';
    if (item.is_due) return 'text-red-700 dark:text-red-400';
    if (item.is_warning) return 'text-amber-700 dark:text-amber-400';
    return 'text-bambu-green';
  };
  const getProgressColor = () => {
    if (!item.enabled) return 'bg-bambu-gray/30';
    if (item.is_due) return 'bg-red-500';
    if (item.is_warning) return 'bg-amber-500';
    return 'bg-bambu-green';
  };
  const getBgColor = () => {
    if (!item.enabled) return 'bg-bambu-dark-secondary/50';
    if (item.is_due) return 'bg-red-500/5 border-red-500/20';
    if (item.is_warning) return 'bg-amber-500/5 border-amber-500/20';
    return 'bg-bambu-dark-secondary border-bambu-dark-tertiary';
  };
  const getStatusText = () => {
    if (!item.enabled) return t('common.disabled');

    if (intervalType === 'days') {
      const daysUntil = item.days_until_due ?? 0;
      if (item.is_due)
        return t('maintenance.overdueBy', { duration: formatDuration(Math.abs(daysUntil), 'days', t) });
      if (item.is_warning) return t('maintenance.dueIn', { duration: formatDuration(daysUntil, 'days', t) });
      return t('maintenance.timeLeft', { duration: formatDuration(daysUntil, 'days', t) });
    } else {
      if (item.is_due)
        return t('maintenance.overdueBy', {
          duration: formatDuration(Math.abs(item.hours_until_due), 'hours', t),
        });
      if (item.is_warning)
        return t('maintenance.dueIn', { duration: formatDuration(item.hours_until_due, 'hours', t) });
      return t('maintenance.timeLeft', { duration: formatDuration(item.hours_until_due, 'hours', t) });
    }
  };
  const wikiUrl = $derived(
    item.maintenance_type_wiki_url ||
      getMaintenanceWikiUrl(item.maintenance_type_name, item.printer_model, item.printer_provider),
  );
</script>

<div class={`rounded-xl border p-4 transition-all ${getBgColor()}`}>
  <div class="flex items-start gap-3 max-[550px]:flex-wrap">
    <div
      class={`relative p-2.5 rounded-lg shrink-0 ${
        item.is_due
          ? 'bg-red-500/20'
          : item.is_warning
            ? 'bg-amber-500/20'
            : item.enabled
              ? 'bg-bambu-dark'
              : 'bg-bambu-dark/50'
      }`}
    >
      <Icon class={`w-5 h-5 ${getStatusColor()}`} />
      {#if item.enabled && (item.is_due || item.is_warning)}
        <span
          class={`absolute -top-1 -right-1 w-2.5 h-2.5 rounded-full ${
            item.is_due ? 'bg-red-500' : 'bg-amber-500'
          } animate-pulse`}
        ></span>
      {/if}
    </div>
    <div class="flex-1 min-w-0">
      <div class="flex items-center gap-2">
        <h3 class={`font-medium truncate ${item.enabled ? 'text-white' : 'text-bambu-gray'}`}>
          {item.maintenance_type_name}
        </h3>
        {#if intervalType === 'days'}
          <span title={t('maintenance.timeBasedInterval')}>
            <Calendar class="w-3.5 h-3.5 text-bambu-gray shrink-0" />
          </span>
        {/if}
        {#if wikiUrl && /^https?:\/\//i.test(wikiUrl)}
          <a
            href={wikiUrl}
            target="_blank"
            rel="noopener noreferrer"
            class="text-bambu-gray hover:text-bambu-green transition-colors shrink-0"
            title={t('maintenance.viewDocumentation')}
            onclick={(e) => e.stopPropagation()}
          >
            <ExternalLink class="w-3.5 h-3.5" />
          </a>
        {/if}
      </div>
      <div class="mt-2 mb-1.5">
        <div class="w-full h-1.5 bg-bambu-dark rounded-full overflow-hidden">
          <div
            class={`h-full rounded-full transition-all duration-500 ${getProgressColor()}`}
            style:width={`${progressPercent}%`}
          ></div>
        </div>
      </div>
      <div class={`text-xs flex items-center gap-1 ${getStatusColor()}`}>
        {#if item.is_due}
          <AlertTriangle class="w-3 h-3" />
        {/if}
        {#if item.is_warning && !item.is_due}
          <Clock class="w-3 h-3" />
        {/if}
        {#if !item.is_due && !item.is_warning && item.enabled}
          <Check class="w-3 h-3" />
        {/if}
        {getStatusText()}
      </div>
    </div>
    <div class="flex items-center gap-2 shrink-0 max-[550px]:w-full max-[550px]:justify-end max-[550px]:mt-1">
      <span title={!hasPermission('maintenance:update') ? t('maintenance.noPermissionUpdate') : undefined}>
        <Toggle
          checked={item.enabled}
          ariaLabel={`${t('common.enable')} ${item.maintenance_type_name}, ${item.printer_name}`}
          onChange={(checked) => onToggle(item.id, checked)}
          disabled={!hasPermission('maintenance:update')}
        />
      </span>
      <Button
        size="sm"
        variant={item.is_due ? 'primary' : 'secondary'}
        onclick={() => onPerform(item.id)}
        disabled={!item.enabled || !hasPermission('maintenance:update')}
        title={!hasPermission('maintenance:update') ? t('maintenance.noPermissionPerform') : undefined}
        class="!px-3"
      >
        <RotateCcw class="w-3.5 h-3.5" />
        {t('common.reset')}
      </Button>
    </div>
  </div>
</div>
