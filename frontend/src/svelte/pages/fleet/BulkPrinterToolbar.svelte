<script lang="ts">
  import { backdrop } from './dom';

  import { queryKeys } from '../../../api/queryKeys';
  import { X, Square, Pause, Play, ChevronDown, BellOff, Eraser } from '@lucide/svelte';
  import Button from '../../Button.svelte';
  import { filterKnownHMSErrors } from './HMSErrorModalData';
  import { isActivePrintState, normalizePrintState } from '../../../utils/printerState';
  import {
    type PrinterState,
    type PrinterStatus,
    type BulkPrinterToolbarProps,
    STATE_OPTIONS,
  } from './BulkPrinterToolbarData';
  import { queryClient } from './queries.svelte';
  import { t } from '../../i18n';
  import { hasPermission } from '../../auth.svelte';

  let {
    selectedIds,
    printers,
    onClose,
    onSelectAll,
    onSelectByLocation,
    onSelectByState,
    onAction,
    actionPending,
  }: BulkPrinterToolbarProps = $props();
  let showLocationDropdown = $state.raw(false);
  let showStateDropdown = $state.raw(false);
  const selectedStatuses = $derived(
    Array.from(selectedIds).map((id) => ({
      id,
      status: queryClient.getQueryData<PrinterStatus>(queryKeys.printerStatus(id)),
      printer: printers.find((printer) => printer.id === id),
    })),
  );
  const anyRunning = $derived(
    selectedStatuses.some(
      ({ status, printer }) =>
        status?.connected &&
        normalizePrintState(status.state) === 'printing' &&
        printer?.capabilities?.pause !== false,
    ),
  );
  const anyPaused = $derived(
    selectedStatuses.some(
      ({ status, printer }) =>
        status?.connected &&
        normalizePrintState(status.state) === 'paused' &&
        printer?.capabilities?.resume !== false,
    ),
  );
  const anyStoppable = $derived(
    selectedStatuses.some(
      ({ status, printer }) =>
        status?.connected && isActivePrintState(status.state) && printer?.capabilities?.cancel !== false,
    ),
  );
  const anyNeedsClearPlate = $derived(
    selectedStatuses.some(({ status }) => !!(status?.connected && status.awaiting_plate_clear)),
  );
  const anyWithHMS = $derived(
    selectedStatuses.some(({ status, printer }) => {
      if (printer?.provider === 'moonraker' || !status?.connected || !status.hms_errors) return false;
      return filterKnownHMSErrors(status.hms_errors).length > 0;
    }),
  );
  const canControl = $derived(hasPermission('printers:control'));
  const canClearPlate = $derived(hasPermission('printers:clear_plate'));
  const locations = $derived(
    [...new Set(printers.map((p) => p.location).filter((l): l is string => !!l))].sort(),
  );
  const stateCounts = $derived.by(() => {
    const stateCounts: Record<PrinterState, number> = {
      printing: 0,
      paused: 0,
      finished: 0,
      idle: 0,
      error: 0,
      offline: 0,
    };
    printers.forEach((p) => {
      const status = queryClient.getQueryData<PrinterStatus>(queryKeys.printerStatus(p.id));
      if (!status || !status.connected) {
        stateCounts.offline++;
        return;
      }
      const hasKnownHms =
        p.provider !== 'moonraker' && status.hms_errors
          ? filterKnownHMSErrors(status.hms_errors).length > 0
          : false;
      if (hasKnownHms) stateCounts.error++;
      switch (normalizePrintState(status.state)) {
        case 'preparing':
          stateCounts.printing++;
          break;
        case 'printing':
          stateCounts.printing++;
          break;
        case 'paused':
          stateCounts.paused++;
          break;
        case 'finished':
          stateCounts.finished++;
          break;
        case 'failed':
          if (!hasKnownHms) stateCounts.finished++;
          break;
        default:
          stateCounts.idle++;
          break;
      }
    });
    return stateCounts;
  });
  const stateLabels: Record<PrinterState, string> = $derived({
    printing: $t('printers.status.printing'),
    paused: $t('printers.status.paused', 'Paused'),
    finished: $t('printers.status.finished', 'Finished'),
    idle: $t('printers.status.idle'),
    error: $t('printers.status.problem'),
    offline: $t('printers.status.offline'),
  });
</script>

<div
  class="fixed bottom-6 left-1/2 -translate-x-1/2 z-40 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg shadow-xl px-4 py-3 flex items-center gap-3 flex-wrap"
>
  <Button variant="secondary" size="sm" onclick={onClose}>
    <X class="w-4 h-4" />
  </Button>

  <div class="w-px h-6 bg-bambu-dark-tertiary"></div>

  <span class="text-white font-medium text-sm">
    {$t('printers.bulk.selected', {
      count: selectedIds.size,
    })}
  </span>

  <div class="w-px h-6 bg-bambu-dark-tertiary"></div>

  <Button variant="secondary" size="sm" onclick={onSelectAll}>
    {$t('printers.bulk.selectAll')}
  </Button>

  <div class="relative">
    <Button
      variant="secondary"
      size="sm"
      onclick={() => {
        showStateDropdown = !showStateDropdown;
        showLocationDropdown = false;
      }}
    >
      {$t('printers.bulk.selectByState')}
      <ChevronDown class={`w-3 h-3 transition-transform ${showStateDropdown ? 'rotate-180' : ''}`} />
    </Button>
    {#if showStateDropdown}
      <div class="fixed inset-0 z-10" use:backdrop={() => (showStateDropdown = false)}></div>
      <div
        class="absolute bottom-full mb-2 left-0 w-48 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg shadow-lg z-20 py-1"
      >
        {#each STATE_OPTIONS.filter(({ key }) => stateCounts[key] > 0) as { key, dot } (key)}
          <button
            onclick={() => {
              onSelectByState(key);
              showStateDropdown = false;
            }}
            class="w-full text-left px-3 py-2 text-sm text-bambu-gray-light hover:bg-bambu-dark-tertiary hover:text-white transition-colors flex items-center gap-2"
          >
            <div class={`w-2 h-2 rounded-full ${dot}`}></div>
            {stateLabels[key]}
            <span class="ml-auto text-bambu-gray text-xs">{stateCounts[key]}</span>
          </button>
        {/each}
      </div>
    {/if}
  </div>

  {#if locations.length > 0}<div class="relative">
      <Button
        variant="secondary"
        size="sm"
        onclick={() => {
          showLocationDropdown = !showLocationDropdown;
          showStateDropdown = false;
        }}
      >
        {$t('printers.bulk.selectByLocation')}
        <ChevronDown class={`w-3 h-3 transition-transform ${showLocationDropdown ? 'rotate-180' : ''}`} />
      </Button>
      {#if showLocationDropdown}
        <div class="fixed inset-0 z-10" use:backdrop={() => (showLocationDropdown = false)}></div>
        <div
          class="absolute bottom-full mb-2 left-0 w-48 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg shadow-lg z-20 py-1"
        >
          {#each locations as location (location)}
            <button
              onclick={() => {
                onSelectByLocation(location);
                showLocationDropdown = false;
              }}
              class="w-full text-left px-3 py-2 text-sm text-bambu-gray-light hover:bg-bambu-dark-tertiary hover:text-white transition-colors"
            >
              {location}
            </button>
          {/each}
        </div>
      {/if}
    </div>{/if}

  <div class="w-px h-6 bg-bambu-dark-tertiary"></div>

  <Button
    size="sm"
    class="bg-red-500 hover:bg-red-600"
    onclick={() => onAction('stop')}
    disabled={actionPending || !canControl || !anyStoppable}
    title={!canControl
      ? $t('printers.permission.noControl')
      : !anyStoppable
        ? $t('printers.bulk.noneApplicable')
        : undefined}
  >
    <Square class="w-3.5 h-3.5" />
    {$t('printers.bulk.actions.stop')}
  </Button>

  <Button
    variant="secondary"
    size="sm"
    onclick={() => onAction('pause')}
    disabled={actionPending || !canControl || !anyRunning}
    title={!canControl
      ? $t('printers.permission.noControl')
      : !anyRunning
        ? $t('printers.bulk.noneApplicable')
        : undefined}
  >
    <Pause class="w-3.5 h-3.5" />
    {$t('printers.bulk.actions.pause')}
  </Button>

  <Button
    variant="secondary"
    size="sm"
    onclick={() => onAction('resume')}
    disabled={actionPending || !canControl || !anyPaused}
    title={!canControl
      ? $t('printers.permission.noControl')
      : !anyPaused
        ? $t('printers.bulk.noneApplicable')
        : undefined}
  >
    <Play class="w-3.5 h-3.5" />
    {$t('printers.bulk.actions.resume')}
  </Button>

  <Button
    variant="secondary"
    size="sm"
    onclick={() => onAction('clearHMS')}
    disabled={actionPending || !canControl || !anyWithHMS}
    title={!canControl
      ? $t('printers.permission.noControl')
      : !anyWithHMS
        ? $t('printers.bulk.noneApplicable')
        : undefined}
  >
    <BellOff class="w-3.5 h-3.5" />
    {$t('printers.bulk.actions.clearHMS')}
  </Button>

  <Button
    variant="secondary"
    size="sm"
    onclick={() => onAction('clearPlate')}
    disabled={actionPending || !canClearPlate || !anyNeedsClearPlate}
    title={!canClearPlate
      ? $t('printers.permission.noControl')
      : !anyNeedsClearPlate
        ? $t('printers.bulk.noneApplicable')
        : undefined}
  >
    <Eraser class="w-3.5 h-3.5" />
    {$t('printers.bulk.actions.clearPlate')}
  </Button>
</div>
