<script lang="ts">
  import { Box, ChevronRight, Layers3, MapPin, Thermometer, Wifi, WifiOff } from '@lucide/svelte';
  import { getPrinterImage } from '../../../utils/printer';
  import { type PrototypePrinter, stateMeta, getState, formatTime } from './PrintersPagePrototypeData';
  import StatusChip from './StatusChip.svelte';
  import ReadOnlyAction from './ReadOnlyAction.svelte';
  import Metric from './Metric.svelte';
  import { inlineStyles } from './dom';

  let {
    item,
    onAction,
    onInspect,
    selected = false,
    portrait = false,
  }: {
    item: PrototypePrinter;
    onAction: () => void;
    onInspect?: () => void;
    selected?: boolean;
    portrait?: boolean;
  } = $props();
  const { printer, status } = $derived(item);
  const state = $derived(getState(status, printer.provider !== 'moonraker'));
  const progress = $derived(Math.round(status?.progress ?? 0));
  const active = $derived(state === 'printing' || state === 'paused');
  const printName = $derived(
    status?.current_print ||
      status?.gcode_file ||
      (state === 'finished' ? 'Print finished' : 'No active job'),
  );
  const temperatures = $derived(status?.temperatures);
  const amsSlots = $derived(
    status?.ams?.reduce(
      (count, unit) => count + (unit.tray?.filter((tray) => tray.tray_type).length ?? 0),
      0,
    ) ?? 0,
  );
  const handleKeyDown = (event: KeyboardEvent) => {
    if (!onInspect || (event.key !== 'Enter' && event.key !== ' ')) return;
    event.preventDefault();
    onInspect();
  };
</script>

<article
  role={onInspect ? 'button' : undefined}
  {...onInspect ? { tabindex: 0 } : {}}
  aria-label={onInspect ? `Inspect ${printer.name}` : undefined}
  aria-current={onInspect && selected ? 'true' : undefined}
  onclick={onInspect}
  onkeydown={handleKeyDown}
  class={`lc-printer-card lc-glass group flex flex-col overflow-hidden rounded-[1.375rem] border p-4 shadow-[0_24px_60px_rgba(0,0,0,0.24)] ${portrait ? 'min-h-[32rem]' : 'min-h-[25rem]'} ${onInspect ? 'cursor-pointer text-left focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-bambu-green focus-visible:ring-offset-2 focus-visible:ring-offset-bambu-dark' : ''} ${selected ? 'border-bambu-green/60 ring-2 ring-bambu-green/15' : 'border-white/10'}`}
>
  <div class="flex items-start gap-3">
    <div
      class="flex h-16 w-16 shrink-0 items-center justify-center rounded-2xl bg-bambu-dark-tertiary/30 dark:bg-black/30 p-2 ring-1 ring-white/5"
    >
      <img
        src={getPrinterImage(printer.model)}
        alt=""
        class="h-full w-full object-contain transition-transform duration-300 group-hover:scale-[1.04]"
      />
    </div>
    <div class="min-w-0 flex-1 pt-0.5">
      <div class="mb-1 flex items-start justify-between gap-2">
        <h2 class="truncate text-[1.0625rem] font-semibold tracking-[-0.015em] text-white">{printer.name}</h2>
        <StatusChip {status} supportsHms={printer.provider !== 'moonraker'} />
      </div>
      <p class="truncate text-sm text-bambu-gray">{printer.model || 'Unknown model'}</p>
      <p class="mt-1 flex items-center gap-1 text-xs text-bambu-gray/80">
        <MapPin class="h-3 w-3" />{printer.location || 'Unassigned'}
      </p>
    </div>
  </div>

  <div class="mt-4 rounded-2xl border border-white/5 bg-bambu-dark-tertiary/30 dark:bg-black/30 p-3.5">
    <div class="flex items-start gap-3">
      <div
        class="flex h-11 w-11 shrink-0 items-center justify-center rounded-xl bg-white/[0.06] text-bambu-gray"
      >
        <Box class="h-5 w-5" />
      </div>
      <div class="min-w-0 flex-1">
        <div class="flex items-center justify-between gap-3">
          <p class="truncate text-sm font-medium text-white">{printName}</p>
          <span class="text-xs tabular-nums text-bambu-gray">
            {active ? `${progress}%` : stateMeta[state].label}
          </span>
        </div>
        <p class="mt-1 text-xs text-bambu-gray">
          {active
            ? formatTime(status?.remaining_time)
            : state === 'offline'
              ? 'Reconnect to view telemetry'
              : 'Ready for next job'}
        </p>
        <div class="mt-3 h-1.5 overflow-hidden rounded-full bg-white/[0.07]">
          <div
            class="h-full rounded-full bg-bambu-green transition-[width] duration-300"
            style={inlineStyles({
              width: `${active ? Math.max(progress, 2) : 0}%`,
            })}
          ></div>
        </div>
      </div>
    </div>
  </div>

  <div class="mt-3 grid grid-cols-3 gap-2">
    <Metric
      label="Nozzle"
      value={temperatures?.nozzle != null ? `${Math.round(temperatures.nozzle)}°C` : '—'}
    >
      {#snippet icon()}<Thermometer class="h-3 w-3 text-orange-300" />{/snippet}
    </Metric>
    <Metric label="Bed" value={temperatures?.bed != null ? `${Math.round(temperatures.bed)}°C` : '—'}>
      {#snippet icon()}<Thermometer class="h-3 w-3 text-blue-300" />{/snippet}
    </Metric>
    <Metric label="Filament" value={amsSlots ? `${amsSlots} loaded` : 'External'}>
      {#snippet icon()}<Layers3 class="h-3 w-3 text-bambu-green" />{/snippet}
    </Metric>
  </div>

  <div class="mt-auto flex items-center justify-between gap-3 pt-4">
    <span class="inline-flex items-center gap-1.5 text-xs text-bambu-gray">
      {#if status?.connected}<Wifi class="h-3.5 w-3.5 text-emerald-400" />{:else}<WifiOff
          class="h-3.5 w-3.5"
        />{/if}
      {status?.connected ? 'Live telemetry' : 'Last known state'}
    </span>
    {#if onInspect}<span
        class="inline-flex h-10 items-center justify-center gap-1.5 rounded-xl border border-bambu-green/40 bg-bambu-green/10 px-3.5 text-sm font-semibold text-bambu-green"
        aria-hidden="true"
      >
        Inspect <ChevronRight class="h-4 w-4" />
      </span>{:else}<ReadOnlyAction {onAction} primary>Open printer</ReadOnlyAction>{/if}
  </div>
</article>
