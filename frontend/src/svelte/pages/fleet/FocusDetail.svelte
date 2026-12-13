<script lang="ts">
  import {
    AlertTriangle,
    Box,
    Clock3,
    DoorOpen,
    HardDrive,
    Layers3,
    Radio,
    Thermometer,
    VideoOff,
    X,
  } from '@lucide/svelte';
  import { getPrinterImage } from '../../../utils/printer';
  import CameraTile from './CameraTile.svelte';
  import { filterKnownHMSErrors } from './HMSErrorModalData';
  import { type PrototypePrinter, stateMeta, getState, formatTime } from './PrintersPagePrototypeData';
  import StatusChip from './StatusChip.svelte';
  import ReadOnlyAction from './ReadOnlyAction.svelte';
  import Metric from './Metric.svelte';
  import { inlineStyles } from './dom';

  let {
    item,
    onAction,
    onOpenControls,
    compact = false,
    onClose,
  }: {
    item: PrototypePrinter;
    onAction: () => void;
    onOpenControls?: (printerId: number) => void;
    compact?: boolean;
    onClose?: () => void;
  } = $props();
  const { printer, status } = $derived(item);
  const state = $derived(getState(status, printer.provider !== 'moonraker'));
  const doorOpen = $derived(
    printer.provider !== 'moonraker' &&
      status?.connected &&
      ['X1C', 'X1', 'X1E', 'X2D', 'P2S', 'H2D', 'H2D Pro', 'H2C', 'H2S'].includes(printer.model ?? '') &&
      typeof status.door_open === 'boolean'
      ? status.door_open
      : null,
  );
  const progress = $derived(Math.round(status?.progress ?? 0));
  const temperatures = $derived(status?.temperatures);
  const active = $derived(state === 'printing' || state === 'paused');
  const hasCamera = $derived(printer.capabilities?.camera ?? printer.provider !== 'moonraker');
  const knownHmsCount = $derived(
    printer.provider !== 'moonraker' && status?.hms_errors
      ? filterKnownHMSErrors(status.hms_errors).length
      : 0,
  );
  const jobName = $derived(
    status?.subtask_name || status?.current_print || status?.gcode_file || 'No active job',
  );
  const connection = $derived(
    status?.wired_network
      ? 'Ethernet'
      : status?.wifi_signal != null
        ? `${status.wifi_signal} dBm`
        : status?.connected
          ? 'Online'
          : 'Offline',
  );
  const temperature = (current?: number, target?: number) => {
    if (current == null) return '—';
    return `${Math.round(current)}°${target != null && target > 0 ? ` / ${Math.round(target)}°` : ''}`;
  };
  const filamentSlots = $derived([
    ...(status?.ams ?? []).flatMap((unit) =>
      unit.tray.map((tray) => ({
        key: `ams-${unit.id}-${tray.id}`,
        name: tray.tray_type || 'Empty',
        detail:
          tray.tray_sub_brands ||
          (tray.tray_type
            ? Number.isFinite(tray.remain) && tray.remain >= 0
              ? `${Math.round(tray.remain)}%`
              : 'Remaining unknown'
            : 'AMS'),
        color: tray.tray_color,
      })),
    ),
    ...(status?.vt_tray ?? []).map((tray) => ({
      key: `external-${tray.id}`,
      name: tray.tray_type || 'Empty',
      detail: tray.tray_sub_brands || 'External',
      color: tray.tray_color,
    })),
  ]);
  const notices = $derived.by(() => {
    const notices: string[] = [];
    if (knownHmsCount) notices.push(`${knownHmsCount} machine ${knownHmsCount === 1 ? 'alert' : 'alerts'}`);
    if (status?.awaiting_plate_clear && (state === 'idle' || state === 'finished'))
      notices.push('Build plate needs clearing');
    if (doorOpen === true) notices.push('Enclosure door open');
    return notices;
  });
  const nextAction = $derived(
    state === 'finished' || (state === 'idle' && status?.awaiting_plate_clear)
      ? 'Clear plate and prepare next job'
      : active
        ? null
        : state === 'offline'
          ? 'Check printer connection'
          : 'Choose a file to print',
  );
</script>

<section
  class={`lc-glass overflow-hidden rounded-[1.75rem] border border-white/10 shadow-[0_30px_80px_rgba(0,0,0,0.3)] ${compact ? '' : 'min-h-[42rem]'}`}
>
  <header
    class="flex flex-col gap-5 border-b border-white/[0.07] p-5 sm:flex-row sm:items-center sm:justify-between md:p-7"
  >
    <div class="flex min-w-0 items-center gap-4">
      <div
        class="flex h-20 w-20 shrink-0 items-center justify-center rounded-[1.25rem] bg-bambu-dark-tertiary/30 dark:bg-black/30 p-2 ring-1 ring-white/5"
      >
        <img src={getPrinterImage(printer.model)} alt="" class="h-full w-full object-contain" />
      </div>
      <div class="min-w-0">
        <div class="mb-2 flex flex-wrap items-center gap-2">
          <h1 class="truncate text-2xl font-semibold tracking-[-0.03em] text-white">{printer.name}</h1>
          <StatusChip {status} supportsHms={printer.provider !== 'moonraker'} />
        </div>
        <p class="text-sm text-bambu-gray">
          {printer.model || 'Unknown model'} · {printer.location || 'Unassigned'}
        </p>
      </div>
    </div>
    <div class="flex items-center gap-2">
      <ReadOnlyAction onAction={onOpenControls ? () => onOpenControls(item.printer.id) : onAction} primary>
        Open controls
      </ReadOnlyAction>
      {#if onClose}<button
          type="button"
          onclick={onClose}
          class="lc-pressable flex h-10 w-10 items-center justify-center rounded-xl border border-white/10 bg-white/5 text-bambu-gray hover:text-white"
          aria-label="Close inspector"
        >
          <X class="h-4 w-4" />
        </button>{/if}
    </div>
  </header>

  <div class={`grid gap-4 p-5 md:p-7 ${compact ? '' : 'md:grid-cols-[minmax(0,1.4fr)_minmax(16rem,0.6fr)]'}`}>
    <div class="grid min-w-0 items-start gap-4 lg:grid-cols-[minmax(0,0.95fr)_minmax(0,1.05fr)]">
      <div
        class="overflow-hidden rounded-[1.375rem] border border-white/[0.07] bg-bambu-dark-tertiary/30 dark:bg-black/30 p-3"
      >
        <div class="mb-3 flex items-center justify-between gap-3 px-1">
          <p class="text-xs font-semibold uppercase tracking-[0.12em] text-bambu-gray">Camera</p>
          <span class="inline-flex items-center gap-1.5 text-xs text-bambu-gray">
            <span
              class={`h-1.5 w-1.5 rounded-full ${status?.connected && hasCamera ? 'bg-red-400' : 'bg-zinc-500'}`}
            ></span>
            {status?.connected && hasCamera ? 'Live' : 'Unavailable'}
          </span>
        </div>
        {#if hasCamera}<CameraTile
            printerId={printer.id}
            printerName={printer.name}
            provider={printer.provider}
            cameraRotation={printer.camera_rotation}
            mode="live"
            snapshotIntervalMs={10_000}
            connected={status?.connected ?? false}
          />{:else}<div
            class="flex aspect-video items-center justify-center rounded-xl border border-white/[0.07] bg-bambu-dark-tertiary/50 dark:bg-black/50 text-bambu-gray"
          >
            <div class="text-center">
              <VideoOff class="mx-auto h-8 w-8 opacity-70" aria-hidden="true" />
              <p class="mt-2 text-sm">No camera configured</p>
            </div>
          </div>{/if}
      </div>

      <div
        class="rounded-[1.375rem] border border-white/[0.07] bg-bambu-dark-tertiary/30 dark:bg-black/30 p-5"
      >
        <div class="flex items-start justify-between gap-3">
          <div class="min-w-0">
            <p class="text-xs font-semibold uppercase tracking-[0.12em] text-bambu-gray">Current job</p>
            <h2 class="mt-2 truncate text-xl font-semibold tracking-[-0.02em] text-white">{jobName}</h2>
            <p class="mt-1 text-sm text-bambu-gray">
              {status?.stg_cur_name ||
                (active ? 'Printing' : stateMeta[state].label)}{status?.current_plate_id != null
                ? ` · Plate ${status.current_plate_id}`
                : ''}
            </p>
          </div>
          <div
            class="flex h-16 w-16 shrink-0 items-center justify-center rounded-2xl bg-white/[0.05] text-bambu-gray"
          >
            <Box class="h-7 w-7" />
          </div>
        </div>
        <div class="mt-8 flex items-end justify-between gap-4">
          <span class="text-5xl font-semibold tracking-[-0.05em] tabular-nums text-white">
            {active ? progress : 0}<span class="text-2xl text-bambu-gray">%</span>
          </span><span class="mb-1 inline-flex items-center gap-1.5 text-sm text-bambu-gray">
            <Clock3 class="h-4 w-4" />{formatTime(status?.remaining_time)}
          </span>
        </div>
        <div class="mt-4 h-2.5 overflow-hidden rounded-full bg-white/[0.07]">
          <div
            class="h-full rounded-full bg-bambu-green transition-[width] duration-300"
            style={inlineStyles({
              width: `${active ? Math.max(progress, 2) : 0}%`,
            })}
          ></div>
        </div>
        <div class="mt-8 grid grid-cols-2 gap-3 sm:grid-cols-3">
          <Metric
            label={temperatures?.nozzle_2 != null ? 'Nozzle L' : 'Nozzle'}
            value={temperature(temperatures?.nozzle, temperatures?.nozzle_target)}
          >
            {#snippet icon()}<Thermometer class="h-3 w-3 text-orange-300" />{/snippet}
          </Metric>
          {#if temperatures?.nozzle_2 != null}<Metric
              label="Nozzle R"
              value={temperature(temperatures.nozzle_2, temperatures.nozzle_2_target)}
            >
              {#snippet icon()}<Thermometer class="h-3 w-3 text-orange-300" />{/snippet}
            </Metric>{/if}
          <Metric label="Bed" value={temperature(temperatures?.bed, temperatures?.bed_target)}>
            {#snippet icon()}<Thermometer class="h-3 w-3 text-blue-300" />{/snippet}
          </Metric>
          {#if temperatures?.chamber != null}<Metric
              label="Chamber"
              value={temperature(temperatures.chamber, temperatures.chamber_target)}
            >
              {#snippet icon()}<Thermometer class="h-3 w-3 text-emerald-300" />{/snippet}
            </Metric>{/if}
          <Metric
            label="Layer"
            value={status?.total_layers ? `${status.layer_num ?? 0}/${status.total_layers}` : '—'}
          >
            {#snippet icon()}<Layers3 class="h-3 w-3 text-bambu-green" />{/snippet}
          </Metric>
          <Metric label="Connection" value={connection}>
            {#snippet icon()}<Radio class="h-3 w-3 text-emerald-300" />{/snippet}
          </Metric>
        </div>
      </div>
    </div>

    <aside class="flex flex-col gap-3">
      <div
        class="rounded-[1.375rem] border border-white/[0.07] bg-bambu-dark-tertiary/25 dark:bg-black/25 p-5"
      >
        {#if nextAction}
          <p class="text-xs font-semibold uppercase tracking-[0.12em] text-bambu-gray">Next best action</p>
          <p class="mt-3 text-base font-medium text-white">{nextAction}</p>
        {/if}
        <div class="mt-4 grid grid-cols-2 gap-2 text-xs">
          <span class="rounded-lg bg-white/[0.05] px-2.5 py-2 text-bambu-gray">
            <HardDrive class="mr-1.5 inline h-3.5 w-3.5" />{status?.firmware_version || 'Firmware unknown'}
          </span>
          {#if doorOpen !== null}<span class="rounded-lg bg-white/[0.05] px-2.5 py-2 text-bambu-gray">
              <DoorOpen class="mr-1.5 inline h-3.5 w-3.5" />{doorOpen ? 'Door open' : 'Door closed'}
            </span>{/if}
        </div>
      </div>

      <div
        class="rounded-[1.375rem] border border-white/[0.07] bg-bambu-dark-tertiary/25 dark:bg-black/25 p-5"
      >
        <div class="flex items-center justify-between gap-3">
          <p class="text-xs font-semibold uppercase tracking-[0.12em] text-bambu-gray">Filament</p>
          <span class="text-xs text-bambu-gray">
            {filamentSlots.filter((slot) => slot.name !== 'Empty').length} loaded
          </span>
        </div>
        {#if filamentSlots.length}<div class="mt-3 grid grid-cols-2 gap-2">
            {#each filamentSlots.slice(0, 8) as slot (slot.key)}
              {@const color = slot.color ? `#${slot.color.replace('#', '').slice(0, 6)}` : undefined}
              <div class="flex min-w-0 items-center gap-2 rounded-xl bg-white/[0.05] p-2">
                <span
                  class="h-6 w-6 shrink-0 rounded-full border border-white/15 bg-white/10"
                  style={inlineStyles(
                    color
                      ? {
                          backgroundColor: color,
                        }
                      : undefined,
                  )}
                ></span><span class="min-w-0">
                  <span class="block truncate text-xs font-semibold text-white">{slot.name}</span><span
                    class="block truncate text-[0.625rem] text-bambu-gray"
                  >
                    {slot.detail}
                  </span>
                </span>
              </div>
            {/each}
          </div>{:else}<p class="mt-3 text-sm text-bambu-gray">External spool or no AMS telemetry.</p>{/if}
      </div>

      {#if notices.length > 0}<div
          class="rounded-[1.375rem] border border-amber-400/20 bg-amber-400/[0.07] p-4"
        >
          <p
            class="flex items-center gap-2 text-xs font-semibold uppercase tracking-[0.12em] text-bambu-gray"
          >
            <AlertTriangle class="h-4 w-4 text-amber-300" />Machine state
          </p>
          <p class="mt-2 text-sm font-medium text-white">{notices.join(' · ')}</p>
        </div>{/if}
    </aside>
  </div>
</section>
