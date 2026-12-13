<script lang="ts">
  import { Box, Cable, ChevronDown, ChevronUp, Clock3, Gauge, Layers, ListOrdered, MapPin, SquareStack, Wifi } from '@lucide/svelte';
  import { api, type HeaterSensorKind } from '../../../../api/client';
  import { formatETA, type TimeFormat } from '../../../../utils/date';
  import { isActivePrintState, normalizePrintState } from '../../../../utils/printerState';
  import { hasAnyPermission, hasPermission } from '../../../auth.svelte';
  import { t } from '../../../i18n';
  import { createQuery } from '../queries.svelte';
  import { activeSpool, type Field, type FleetPrinter, type Inventory, type Cursor } from './overview';
  import HeaterTrend from './HeaterTrend.svelte';

  let { item, fields, labels, cursor, inventory, timeFormat, minutes, next, visible }: {
    item: FleetPrinter; fields: Field[]; labels: Record<Field,string>; cursor: Cursor; inventory: Inventory;
    timeFormat: TimeFormat; minutes: number; next?: string; visible: boolean;
  } = $props();
  let more = $state(false);
  const show = (key: Field) => fields.includes(key) || more;
  const live = $derived(item.status?.connected ? item.status : undefined);
  const temps = $derived(live?.temperatures);
  const active = $derived(isActivePrintState(live?.state));
  const paused = $derived(normalizePrintState(live?.state) === 'paused');
  const spool = $derived(activeSpool(item, inventory));
  const kinds = $derived.by(() => {
    const sensors: HeaterSensorKind[] = [];
    if (show('nozzle') && temps?.nozzle != null) sensors.push('nozzle');
    if (show('nozzle') && temps?.nozzle_2 != null) sensors.push('nozzle_2');
    if (show('bed') && temps?.bed != null) sensors.push('bed');
    return sensors;
  });
  const history = createQuery(() => ({
    queryKey: ['printer-sensor-history', item.printer.id, 1, kinds.join(',')],
    queryFn: () => api.getPrinterSensorHistory(item.printer.id, 1, kinds),
    enabled: visible && minutes > 0 && kinds.length > 0 && hasPermission('printer_sensor_history:read'),
    refetchInterval: 60000, staleTime: 45000, retry: false,
  }));
  const archiveId = $derived(active && hasAnyPermission('archives:read', 'archives:read_all', 'archives:read_own')
    ? live?.current_archive_id : null);
  const archive = createQuery(() => ({
    queryKey: ['archive', archiveId],
    queryFn: () => api.getArchive(archiveId!),
    enabled: visible && !!archiveId && show('layerHeight'),
    staleTime: 300000, retry: false,
  }));
  const finish = $derived(paused ? $t('overview.onHold', 'On hold') : active && live?.remaining_time != null && live.remaining_time >= 0
    ? formatETA(live.remaining_time, timeFormat, $t) : null);
  const nozzle = $derived(live?.nozzles?.[0]?.nozzle_diameter);
  const network = $derived(live?.wired_network ? 'Ethernet' : live?.wifi_signal != null ? `${live.wifi_signal} dBm` : null);
  const speeds = ['', 'silent', 'standard', 'sport', 'ludicrous'];
  const speed = $derived(active && live?.speed_level && speeds[live.speed_level]);
  const values = $derived([
    ['source', Cable, spool ? spool.source ?? $t('printers.external') : null],
    ['speed', Gauge, speed ? $t('printers.speed.' + speed) : null],
    ['layerHeight', Layers, archive.data?.layer_height ? `${archive.data.layer_height} mm` : null],
    ['nozzleSize', Gauge, nozzle ? `${nozzle} mm` : null],
    ['plate', SquareStack, active && live?.current_plate_id != null ? '#' + live.current_plate_id : null],
    ['location', MapPin, item.printer.location], ['network', Wifi, network], ['next', ListOrdered, next],
  ] as const);
  const hasExtras = $derived((Object.keys(labels) as Field[]).some(field => {
    if (fields.includes(field)) return false;
    if (field === 'layerHeight') return !!archiveId;
    const row = values.find(([key]) => key === field);
    return !row || !!row[2];
  }));
  const amount = $derived(spool?.grams != null ? spool.grams + ' g' : spool?.percent != null ? spool.percent + '%' : null);
</script>

<div class="po-instrument">
  {#if show('finish') || show('chamber')}
    <div class="po-summary">
      {#if show('finish')}<div class="po-reading"><span><Clock3 />{labels.finish}</span><b class:po-hold={paused}>{finish ?? '—'}</b></div>{/if}
      {#if show('chamber')}<div class="po-reading"><span><Box />{labels.chamber}</span><b>{temps?.chamber != null ? Math.round(temps.chamber) + '°' : '—'}</b></div>{/if}
    </div>
  {/if}
  <div class="po-temperatures">
    {#each (['nozzle', 'nozzle_2', 'bed'] as const) as kind}
      {#if show(kind === 'bed' ? 'bed' : 'nozzle') && (kind !== 'nozzle_2' || temps?.nozzle_2 != null)}
        <HeaterTrend {cursor} {minutes} end={history.current.dataUpdatedAt}
          series={temps?.[kind] != null ? history.data?.series?.find(s => s.sensor_kind === kind) : undefined}
          label={$t('printers.heaterHistory.' + (kind === 'nozzle_2' ? 'nozzle2' : kind))}
          current={temps?.[kind]} target={temps?.[`${kind}_target`]} bed={kind === 'bed'} />
      {/if}
    {/each}
  </div>
  {#if show('filament')}
    <div class="po-filament">
      <div class="po-reading"><span>{#if spool}<i style:background-color={spool.color}></i>{/if}{spool?.material ?? labels.filament}</span>
        <b>{amount ? $t('overview.remaining', '{{amount}} left', { amount }) : '—'}</b></div>
      {#if spool?.percent != null}
        <div class="po-balance" role="meter" aria-label={labels.filament} aria-valuemin={0} aria-valuemax={100} aria-valuenow={spool.percent}>
          <div style:width={spool.percent + '%'} style:background-color={spool.color}></div>
        </div>
      {/if}
    </div>
  {/if}
  {#each values as [key, Icon, value]}
    {#if fields.includes(key) || (more && value)}
      <div class="po-reading"><span><Icon />{labels[key]}</span><b>{value || '—'}</b></div>
    {/if}
  {/each}
  {#if more || hasExtras}
    <button class="po-more" aria-expanded={more} onclick={() => more = !more}>
      {#if more}{$t('overview.less', 'Show less')}<ChevronUp />{:else}{$t('overview.more', 'More details')}<ChevronDown />{/if}
    </button>
  {/if}
</div>
