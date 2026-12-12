<script lang="ts">
  import { onMount } from 'svelte';
  import { Clock3, Layers, Pause, Play, Settings2 } from '@lucide/svelte';
  import { api } from '../../../../api/client';
  import { queryKeys } from '../../../../api/queryKeys';
  import { getAmsLabel } from '../../../../utils/amsHelpers';
  import { isActivePrintState, normalizePrintState } from '../../../../utils/printerState';
  import { formatDuration, type TimeFormat } from '../../../../utils/date';
  import { hasPermission } from '../../../auth.svelte';
  import { showToast } from '../../../toast.svelte';
  import { t } from '../../../i18n';
  import { queryClient } from '../queries.svelte';
  import { filterKnownHMSErrors } from '../HMSErrorModalData';
  import { colorCode, type Cursor, type Field, type FleetPrinter, type Inventory } from './overview';
  import OverviewDialog from './OverviewDialog.svelte';
  import Preview from './Preview.svelte';
  import PrinterReadings from './PrinterReadings.svelte';

  let { item, fields, labels, cursor, inventory, timeFormat, minutes, next, selected, single, onControls, camera, setCamera, live, snapshotMs }: {
    item: FleetPrinter; fields: Field[]; labels: Record<Field,string>; cursor: Cursor; inventory: Inventory;
    timeFormat: TimeFormat; minutes: number; next?: string; selected: boolean; single: boolean;
    onControls: (id: number) => void; camera: boolean; setCamera: (on: boolean) => void; live: boolean; snapshotMs: number;
  } = $props();
  let expanded = $state(false);
  let card = $state<HTMLElement>();
  let visible = $state(typeof IntersectionObserver === 'undefined');
  let pending = $state(false);
  let confirming = $state('');
  const printer = $derived(item.printer);
  const status = $derived(item.status);
  const bucket = $derived(item.state);
  const active = $derived(status?.connected && isActivePrintState(status.state));
  const normalized = $derived(normalizePrintState(status?.state));
  const paused = $derived(normalized === 'paused');
  const action = $derived(paused ? 'resume' : 'pause');
  const maintenance = $derived(printer.is_active === false);
  const canAct = $derived(!maintenance && status?.connected && (normalized === 'printing' || paused)
    && printer.capabilities?.[action] && hasPermission('printers:control'));
  const percent = $derived(active && status?.progress != null ? Math.round(Math.min(100, Math.max(0, status.progress))) : null);
  const job = $derived(status?.subtask_name || status?.current_print || status?.gcode_file);
  const jobKey = $derived(JSON.stringify([action, status?.current_archive_id, job]));
  const errors = $derived(bucket === 'error' ? filterKnownHMSErrors(status?.hms_errors ?? []) : []);
  const label = $derived.by(() => {
    if (maintenance) return $t('overview.maintenance', 'Maintenance');
    if (!status) return $t('common.loading');
    if (bucket === 'finished' && /^(CANCELLED|CANCELED|STOPPED)$/i.test(status.state || '')) return $t('slicerFooter.cancelled');
    if (bucket === 'finished' && normalized === 'failed') return $t('slicerFooter.failed');
    if (bucket === 'idle') return $t('overview.ready', 'Ready');
    if (bucket === 'printing' && normalized === 'preparing') return $t('overview.preparing', 'Preparing');
    return $t('printers.status.' + bucket);
  });
  const door = $derived(printer.provider !== 'moonraker' && status?.connected && typeof status.door_open === 'boolean'
    && ['X1C', 'X1', 'X1E', 'X2D', 'P2S', 'H2D', 'H2D Pro', 'H2C', 'H2S'].includes(printer.model ?? ''));
  const notice = $derived(maintenance || !status ? label : bucket === 'error' ? $t('printers.status.problem') : !status.connected
    ? $t('overview.noTelemetry', 'Reconnect to view telemetry') : status.awaiting_plate_clear
    ? $t('overview.clear', 'Waiting for plate clearance') : bucket === 'finished' ? label : $t('printers.readyToPrint'));
  const title = $derived(active ? job || label : notice);
  const preview = $derived({ item, inspect, camera, setCamera, live, snapshotMs });
  const readings = $derived({ item, fields, labels, cursor, inventory, timeFormat, minutes, next });
  onMount(() => {
    if (!card || typeof IntersectionObserver === 'undefined') return;
    const observer = new IntersectionObserver(([entry]) => visible = entry.isIntersecting, { rootMargin: '100px' });
    observer.observe(card);
    return () => observer.disconnect();
  });
  function inspect() {
    if (camera) setCamera(true);
    expanded = true;
  }
  $effect(() => {
    if (!canAct || confirming !== jobKey) confirming = '';
  });
  async function submit() {
    if (pending || !canAct || confirming !== jobKey) return;
    const command = action;
    confirming = '';
    pending = true;
    try {
      const result = command === 'pause' ? await api.pausePrint(printer.id) : await api.resumePrint(printer.id);
      if (!result.success) throw new Error(result.message || $t('printers.toast.failedToSendCommand'));
      showToast($t(command === 'pause' ? 'printers.toast.printPaused' : 'printers.toast.printResumed'));
      await queryClient.invalidateQueries({ queryKey: queryKeys.printerStatus(printer.id) });
    } catch (error) {
      showToast(error instanceof Error ? error.message : $t('printers.toast.failedToSendCommand'), 'error');
    } finally { pending = false; }
  }
</script>

{#snippet controls()}
  <button class="po-controls" onclick={() => onControls(printer.id)}><Settings2 />{$t('overview.controls', 'Open controls')}</button>
{/snippet}
{#snippet doorLabel()}
  {#if door}<small class:po-hold={status?.door_open}>
    {status?.door_open ? $t('overview.doorOpen', 'Door open') : $t('overview.doorClosed', 'Door closed')}
  </small>{/if}
{/snippet}
{#snippet summary()}
  <div class="po-job">
    {#if percent != null}
      <span class="po-ring" role="progressbar" aria-label={job || printer.name} aria-valuenow={percent}
        style:background-image={`conic-gradient(var(--po-tone) ${percent}%,var(--po-line) 0)`}><b>{percent}%</b></span>
    {/if}
    <div><strong {title}>{title}</strong>
      {#if active && status}
        <div class="po-times">
          {#if status.remaining_time != null && status.remaining_time >= 0}
            <span><Clock3 />{$t('printers.camWall.timeLeft', { time: formatDuration(status.remaining_time * 60) })}</span>
          {/if}
          {#if status.layer_num != null && status.total_layers}<span><Layers />{status.layer_num} / {status.total_layers}</span>{/if}
        </div>
      {:else}<small>{printer.location ?? ''}</small>{/if}
    </div>
  </div>
{/snippet}

<article class="po-tile" bind:this={card} id={`overview-printer-${printer.id}`} aria-label={printer.name}
  data-state={maintenance ? 'offline' : normalized === 'failed' && bucket === 'finished' ? 'error' : bucket}>
  <div class="po-cap">
    <div>
      <h2 aria-label={printer.name}><button onclick={inspect} aria-current={selected || expanded || undefined}
        aria-label={$t('overview.inspect', 'Inspect {{name}}', { name: printer.name })}>
        {printer.name}<span class="sr-only">{status?.connected ? $t('overview.live', 'Live telemetry') : $t('overview.noTelemetry', 'Reconnect to view telemetry')}</span>
      </button></h2>
      <div class="po-state">
        {#if paused}<Pause />{:else}<i></i>{/if}<span>{label}</span>
        {#if printer.model && printer.name !== printer.model}<small>{printer.model}</small>{/if}
      </div>
    </div>
    {#if canAct}
      <button class="po-action" class:po-resume={paused} disabled={pending} onclick={() => confirming = jobKey} aria-label={$t('printers.' + action)}>
        {#if paused}<Play />{:else}<Pause />{/if}<span>{$t('printers.' + action)}</span>
      </button>
    {/if}
  </div>
  <Preview {...preview} visible={visible && !expanded} />
  <div class="po-job-wrap">
    {@render summary()}
    {@render doorLabel()}
    {#if errors.length}<button class="po-problem" onclick={() => onControls(printer.id)}>
      {$t('printers.status.problem')} · {errors[0].code}
    </button>{/if}
  </div>
  <PrinterReadings {...readings} {visible} />
  {#if single && !expanded}{@render controls()}{/if}
  {#if confirming && confirming === jobKey && canAct}
    <OverviewDialog title={$t(`printers.confirm.${action}Title`)} close={() => confirming = ''}>
      <p>{$t(`printers.confirm.${action}Message`, { name: printer.name })}</p>
      <footer><button onclick={() => confirming = ''}>{$t('common.cancel')}</button>
        <button class="po-primary" onclick={submit}>{$t(`printers.confirm.${action}Button`)}</button>
      </footer>
    </OverviewDialog>
  {/if}
  {#if expanded}
    <OverviewDialog wide title={printer.name} close={() => expanded = false}>
      <div class="po-inspector">
        <Preview {...preview} visible expanded />
        <div>
          <div class="po-state">{label}</div>
          {@render summary()}
          <div class="po-inspector-info">
            {#if printer.model}<span>{printer.model}</span>{/if}
            {#if printer.location && active}<span>{printer.location}</span>{/if}
            {#if status?.firmware_version}<span>{$t('printers.firmware')} {status.firmware_version}</span>{/if}
            {@render doorLabel()}
            {#each errors as error}<span class="po-problem">{error.code}</span>{/each}
          </div>
          {@render controls()}
          <PrinterReadings {...readings} visible />
          {#if status?.connected}
            {#each status.ams ?? [] as unit}
              <div class="po-trays">
                {#each unit.tray as tray}
                  {#if tray.tray_type}<span><i style:background-color={colorCode(tray.tray_color)}></i>
                    {getAmsLabel(unit.id, unit.tray.length)} · {tray.id + 1} {tray.tray_type}</span>{/if}
                {/each}
              </div>
            {/each}
          {/if}
        </div>
      </div>
    </OverviewDialog>
  {/if}
</article>
