<script lang="ts">
  import { queryKeys } from '../../../api/queryKeys';
  import { Settings as SettingsIcon } from '@lucide/svelte';
  import CameraTile from './CameraTile.svelte';
  import { type CameraTileMode, type CameraTileStatusMode } from './CameraTileData';
  import { filterKnownHMSErrors } from './HMSErrorModalData';
  import { api, type Printer, type PrinterStatus } from '../../../api/client';
  import { createQueries } from './queries.svelte';
  import { t } from '../../i18n';
  import { untrack } from 'svelte';

  interface CameraWallProps {
    printers: Printer[];
    maxLive: number;
    snapshotIntervalSec: number;
    statusMode: CameraTileStatusMode;
    onTileClick: (printerId: number, printerName: string) => void;
    onChangeMaxLive: (next: number) => void;
    onChangeSnapshotIntervalSec: (next: number) => void;
    onChangeStatusMode: (next: CameraTileStatusMode) => void;
  }
  const MIN_MAX_LIVE = 1;
  const MAX_MAX_LIVE = 16;
  const MIN_SNAPSHOT_SEC = 2;
  const MAX_SNAPSHOT_SEC = 60;
  const STATUS_MODES: CameraTileStatusMode[] = ['off', 'compact', 'full'];
  let {
    printers,
    maxLive,
    snapshotIntervalSec,
    statusMode,
    onTileClick,
    onChangeMaxLive,
    onChangeSnapshotIntervalSec,
    onChangeStatusMode,
  }: CameraWallProps = $props();
  const tileRefs: { current: Map<number, HTMLDivElement | null> } = { current: new Map() };
  const statusQueriesQuery = createQueries(() =>
    printers.map((p) => ({
      queryKey: queryKeys.printerStatus(p.id),
      queryFn: () => api.getPrinterStatus(p.id),
      staleTime: 5000,
    })),
  );
  const statusQueries = $derived(statusQueriesQuery.current);
  const statusByPrinter = $derived.by(() => {
    const map = new Map<number, PrinterStatus | undefined>();
    printers.forEach((p, i) => {
      map.set(p.id, statusQueries[i]?.data);
    });
    return map;
  });
  let visibleIds = $state.raw<Set<number>>(untrack(() => new Set()));
  let showSettings = $state.raw(false);
  const settingsRef: { current: HTMLDivElement | null } = { current: null };
  $effect(() => {
    void [showSettings];
    return untrack(() => {
      if (!showSettings) return;
      const handler = (e: MouseEvent) => {
        if (settingsRef.current && !settingsRef.current.contains(e.target as Node)) {
          showSettings = false;
        }
      };
      document.addEventListener('mousedown', handler);
      return () => document.removeEventListener('mousedown', handler);
    });
  });
  $effect(() => {
    void [printers];
    return untrack(() => {
      const observer = new IntersectionObserver(
        (entries) => {
          visibleIds = ((prev: typeof visibleIds) => {
            const next = new Set(prev);
            for (const entry of entries) {
              const id = Number((entry.target as HTMLElement).dataset.printerId);
              if (!Number.isFinite(id)) continue;
              if (entry.isIntersecting && entry.intersectionRatio >= 0.4) next.add(id);
              else next.delete(id);
            }
            return next;
          })(visibleIds);
        },
        {
          threshold: 0.4,
        },
      );
      for (const [, el] of tileRefs.current) {
        if (el) observer.observe(el);
      }
      return () => observer.disconnect();
    });
  });
  const modeByPrinter = $derived.by(() => {
    const map = new Map<number, CameraTileMode>();
    let liveBudget = Math.max(0, maxLive);
    for (const p of printers) {
      const connected = statusByPrinter.get(p.id)?.connected ?? false;
      if (!visibleIds.has(p.id) || !connected) {
        map.set(p.id, 'paused');
        continue;
      }
      if (liveBudget > 0) {
        map.set(p.id, 'live');
        liveBudget -= 1;
      } else {
        map.set(p.id, 'snapshot');
      }
    }
    return map;
  });
</script>

{#if printers.length === 0}<div
    class="rounded-lg border border-bambu-dark-tertiary bg-bambu-dark p-6 text-center text-bambu-gray"
  >
    {$t('printers.camWall.noPrinters')}
  </div>{:else}<div class="space-y-3">
    <div class="flex items-center justify-between text-xs text-bambu-gray">
      <span>
        {$t('printers.camWall.summary', {
          live: Array.from(modeByPrinter.values()).filter((m) => m === 'live').length,
          snap: Array.from(modeByPrinter.values()).filter((m) => m === 'snapshot').length,
          total: printers.length,
        })}
      </span>
      <div class="relative" bind:this={settingsRef.current}>
        <button
          type="button"
          onclick={() => (showSettings = !showSettings)}
          class="flex h-7 items-center gap-1 rounded-md border border-bambu-dark-tertiary bg-bambu-dark px-2 text-white hover:bg-bambu-dark-tertiary"
          title={$t('printers.camWall.settings.title')}
        >
          <SettingsIcon class="h-3.5 w-3.5" />
          <span>{$t('printers.camWall.settings.title')}</span>
        </button>
        {#if showSettings}<div
            class="absolute right-0 top-9 z-30 w-72 space-y-3 rounded-lg border border-bambu-dark-tertiary bg-bambu-dark-secondary p-3 shadow-xl"
          >
            <label class="block space-y-1">
              <span class="text-xs font-medium text-white">
                {$t('printers.camWall.settings.maxLive')}
              </span>
              <input
                type="number"
                min={MIN_MAX_LIVE}
                max={MAX_MAX_LIVE}
                value={maxLive}
                oninput={(e) => {
                  const n = Math.min(
                    MAX_MAX_LIVE,
                    Math.max(MIN_MAX_LIVE, Number(e.currentTarget.value) || MIN_MAX_LIVE),
                  );
                  onChangeMaxLive(n);
                }}
                class="w-full rounded-md border border-bambu-dark-tertiary bg-bambu-dark px-2 py-1 text-sm text-white"
              />
              <span class="block text-[11px] text-bambu-gray">
                {$t('printers.camWall.settings.maxLiveHint')}
              </span>
            </label>
            <label class="block space-y-1">
              <span class="text-xs font-medium text-white">
                {$t('printers.camWall.settings.snapshotInterval')}
              </span>
              <input
                type="number"
                min={MIN_SNAPSHOT_SEC}
                max={MAX_SNAPSHOT_SEC}
                value={snapshotIntervalSec}
                oninput={(e) => {
                  const n = Math.min(
                    MAX_SNAPSHOT_SEC,
                    Math.max(MIN_SNAPSHOT_SEC, Number(e.currentTarget.value) || MIN_SNAPSHOT_SEC),
                  );
                  onChangeSnapshotIntervalSec(n);
                }}
                class="w-full rounded-md border border-bambu-dark-tertiary bg-bambu-dark px-2 py-1 text-sm text-white"
              />
              <span class="block text-[11px] text-bambu-gray">
                {$t('printers.camWall.settings.snapshotIntervalHint')}
              </span>
            </label>
            <div class="space-y-1">
              <span class="block text-xs font-medium text-white">
                {$t('printers.camWall.settings.statusOverlay')}
              </span>
              <div
                role="radiogroup"
                aria-label={$t('printers.camWall.settings.statusOverlay')}
                class="flex overflow-hidden rounded-md border border-bambu-dark-tertiary"
              >
                {#each STATUS_MODES as m (m)}
                  <button
                    type="button"
                    role="radio"
                    aria-checked={statusMode === m}
                    onclick={() => onChangeStatusMode(m)}
                    class={`flex-1 px-2 py-1 text-xs ${statusMode === m ? 'bg-bambu-green text-black font-semibold' : 'bg-bambu-dark text-white hover:bg-bambu-dark-tertiary'}`}
                  >
                    {$t(`printers.camWall.statusMode.${m}`)}
                  </button>
                {/each}
              </div>
              <span class="block text-[11px] text-bambu-gray">
                {$t('printers.camWall.settings.statusOverlayHint')}
              </span>
            </div>
          </div>{/if}
      </div>
    </div>

    <div class="grid grid-cols-1 gap-3 sm:grid-cols-2 lg:grid-cols-3 xl:grid-cols-4">
      {#each printers as p (p.id)}
        {@const mode = modeByPrinter.get(p.id) ?? 'paused'}
        <div
          {@attach (el) => {
            tileRefs.current.set(p.id, el);
            return () => {
              tileRefs.current.delete(p.id);
            };
          }}
          data-printer-id={p.id}
        >
          <CameraTile
            printerId={p.id}
            printerName={p.name}
            provider={p.provider}
            cameraRotation={p.camera_rotation}
            {mode}
            snapshotIntervalMs={snapshotIntervalSec * 1000}
            connected={statusByPrinter.get(p.id)?.connected ?? false}
            {statusMode}
            printerState={statusByPrinter.get(p.id)?.state ?? null}
            progress={statusByPrinter.get(p.id)?.progress ?? null}
            remainingMin={statusByPrinter.get(p.id)?.remaining_time ?? null}
            layerNum={statusByPrinter.get(p.id)?.layer_num ?? null}
            totalLayers={statusByPrinter.get(p.id)?.total_layers ?? null}
            printName={statusByPrinter.get(p.id)?.subtask_name ??
              statusByPrinter.get(p.id)?.gcode_file ??
              null}
            hmsErrorCount={filterKnownHMSErrors(statusByPrinter.get(p.id)?.hms_errors ?? []).length}
            onClick={() => onTileClick(p.id, p.name)}
          />
        </div>
      {/each}
    </div>
  </div>{/if}
