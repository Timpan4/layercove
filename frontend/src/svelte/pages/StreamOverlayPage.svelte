<script lang="ts">
  import { queryKeys } from '../../api/queryKeys';
  import { Layers, Clock, Timer, Printer } from '@lucide/svelte';
  import { api, type PrinterStatus } from '../../api/client';
  import { formatDuration, formatETA, type TimeFormat } from '../../utils/date';
  import { createQuery } from './fleet/queries.svelte';
  import { camera, connectFleet } from './fleet/live.svelte';
  import { t } from '../i18n';
  import { url } from '../router';
  import { onDestroy } from 'svelte';
  import { inlineStyles } from './fleet/dom';

  type TFunction = (key: string, options?: Record<string, unknown>) => string;
  type OverlaySize = 'small' | 'medium' | 'large';
  interface OverlayConfig {
    size: OverlaySize;
    fps: number;
    showCamera: boolean;
    showProgress: boolean;
    showLayers: boolean;
    showEta: boolean;
    showFilename: boolean;
    showStatus: boolean;
    showPrinter: boolean;
  }
  function formatPrintName(
    name: string | null,
    gcodeFile: string | null | undefined,
    t: (key: string, fallback: string, opts?: Record<string, unknown>) => string,
  ): string {
    if (!name) return '';
    if (!gcodeFile) return name;
    const match = gcodeFile.match(/plate_(\d+)\.gcode/);
    if (match && parseInt(match[1], 10) > 1) {
      return `${name} — ${t('printers.plateNumber', 'Plate {{number}}', {
        number: match[1],
      })}`;
    }
    return name;
  }
  function parseConfig(params: URLSearchParams): OverlayConfig {
    const show = params.get('show')?.split(',') || ['progress', 'layers', 'eta', 'filename', 'status'];
    const fpsParam = parseInt(params.get('fps') || '15', 10);
    const fps = Math.min(Math.max(isNaN(fpsParam) ? 15 : fpsParam, 1), 30);
    const cameraParam = params.get('camera');
    const showCamera = cameraParam !== 'false' && cameraParam !== '0';
    return {
      size: (params.get('size') as OverlaySize) || 'medium',
      fps,
      showCamera,
      showProgress: show.includes('progress'),
      showLayers: show.includes('layers'),
      showEta: show.includes('eta'),
      showFilename: show.includes('filename'),
      showStatus: show.includes('status'),
      showPrinter: show.includes('printer'),
    };
  }
  function getStatusText(status: PrinterStatus, t: TFunction): string {
    if (status.stg_cur_name) return status.stg_cur_name;
    switch (status.state) {
      case 'RUNNING':
        return t('streamOverlay.status.printing');
      case 'PAUSE':
        return t('streamOverlay.status.paused');
      case 'FINISH':
        return t('streamOverlay.status.finished');
      case 'FAILED':
        return t('streamOverlay.status.failed');
      case 'IDLE':
        return t('streamOverlay.status.idle');
      default:
        return status.state || t('streamOverlay.status.unknown');
    }
  }
  function getSizeClasses(size: OverlaySize) {
    switch (size) {
      case 'small':
        return {
          container: 'p-3',
          text: 'text-sm',
          textLarge: 'text-lg',
          progressHeight: 'h-2',
          icon: 'w-3 h-3',
          gap: 'gap-2',
          logoHeight: 'h-12',
        };
      case 'large':
        return {
          container: 'p-6',
          text: 'text-xl',
          textLarge: 'text-3xl',
          progressHeight: 'h-4',
          icon: 'w-6 h-6',
          gap: 'gap-4',
          logoHeight: 'h-24',
        };
      case 'medium':
      default:
        return {
          container: 'p-4',
          text: 'text-base',
          textLarge: 'text-xl',
          progressHeight: 'h-3',
          icon: 'w-4 h-4',
          gap: 'gap-3',
          logoHeight: 'h-16',
        };
    }
  }
  const printerId = $derived($url.pathname.split('/')[2]);
  const searchParams = $derived($url.searchParams);
  const id = $derived(parseInt(printerId || '0', 10));
  let imageKey = $state.raw(Date.now());
  const waitingForToken = $derived(camera.waitingForToken);
  const withToken = camera.withToken;
  const config = $derived.by(() => parseConfig(searchParams));
  const sizes = $derived(getSizeClasses(config.size));
  const printerQuery = createQuery(() => ({
    queryKey: ['printer', id],
    queryFn: () => api.getPrinter(id),
    enabled: id > 0,
  }));
  const { data: printer } = $derived(printerQuery.current);
  const statusQuery = createQuery(() => ({
    queryKey: queryKeys.printerStatus(id),
    queryFn: () => api.getPrinterStatus(id),
    enabled: id > 0,
    refetchInterval: 2000,
  }));
  const { data: status } = $derived(statusQuery.current);
  const settingsQuery = createQuery(() => ({
    queryKey: ['settings'],
    queryFn: api.getSettings,
  }));
  const { data: settings } = $derived(settingsQuery.current);
  const timeFormat: TimeFormat = $derived(settings?.time_format || 'system');
  $effect(() => (id > 0 ? connectFleet(id) : undefined));

  let retry: number | undefined;
  const handleStreamError = () => {
    clearTimeout(retry);
    retry = window.setTimeout(() => {
      imageKey = Date.now();
    }, 3000);
  };
  onDestroy(() => clearTimeout(retry));
  const isPrinting = $derived(status?.state === 'RUNNING' || status?.state === 'PAUSE');
  const progress = $derived(status?.progress || 0);
  const streamUrl = $derived(
    waitingForToken
      ? undefined
      : withToken(`/api/v1/printers/${id}/camera/stream?fps=${config.fps}&t=${imageKey}`),
  );
</script>

<svelte:head>
  <title>{printer ? `${printer.name} - ${$t('streamOverlay.title')}` : $t('streamOverlay.title')}</title>
</svelte:head>

{#if !id}<div class="min-h-screen bg-black flex items-center justify-center">
    <p class="text-white">{$t('streamOverlay.invalidPrinterId')}</p>
  </div>{:else}{#if !status}<div class="min-h-screen bg-black flex items-center justify-center">
      {#if statusQuery.current.isError}
        <p role="alert" class="text-gray-400">{$t('slicerCatalog.printerUnavailable')}</p>
      {:else}
        <p class="text-gray-400">{$t('common.loading')}</p>
      {/if}
    </div>{:else}<div class="min-h-screen bg-black relative overflow-hidden">
      {#if config.showCamera}{#key imageKey}<img
            src={streamUrl}
            alt={$t('streamOverlay.cameraStream')}
            class="absolute inset-0 w-full h-full object-contain"
            style={inlineStyles(
              printer?.camera_rotation
                ? {
                    transform: `rotate(${printer.camera_rotation}deg)`,
                  }
                : undefined,
            )}
            onerror={handleStreamError}
          />{/key}{/if}

      <a
        href="https://github.com/Timpan4/layercove"
        target="_blank"
        rel="noopener noreferrer"
        class="absolute top-4 right-4 z-10"
      >
        <img
          src="/img/layercove-wordmark-light.svg"
          alt="LayerCove"
          class={`${sizes.logoHeight} object-contain drop-shadow-lg hover:scale-105 transition-transform`}
        />
      </a>

      <div
        class="absolute bottom-0 left-0 right-0 z-10 bg-gradient-to-t from-black/80 via-black/60 to-transparent"
      >
        <div class={`${sizes.container}`}>
          {#if config.showPrinter && printer}<div class={`flex items-center ${sizes.gap} mb-2`}>
              <Printer class={`${sizes.icon} text-white/70`} />
              <span class={`${sizes.text} text-white font-medium`}>{printer.name}</span>
            </div>{/if}

          {#if config.showFilename && status.current_print}<div
              class={`${sizes.textLarge} text-white font-semibold mb-2 truncate drop-shadow-md`}
            >
              {formatPrintName(
                status.current_print.replace(/\.gcode\.3mf$|\.3mf$|\.gcode$/i, ''),
                status.gcode_file,
                $t,
              )}
            </div>{/if}

          {#if config.showStatus}<div class={`${sizes.text} text-white/70 mb-2`}>
              {getStatusText(status, $t)}
            </div>{/if}

          {#if config.showProgress && isPrinting}<div class="mb-3">
              <div class={`flex items-center justify-between mb-1 ${sizes.text}`}>
                <span class="text-white/70">{$t('streamOverlay.progress')}</span>
                <span class="text-white font-bold">{Math.round(progress)}%</span>
              </div>
              <div class={`w-full bg-white/20 rounded-full ${sizes.progressHeight}`}>
                <div
                  class={`bg-bambu-green ${sizes.progressHeight} rounded-full transition-all duration-500`}
                  style={inlineStyles({
                    width: `${progress}%`,
                  })}
                ></div>
              </div>
            </div>{/if}

          {#if isPrinting && (config.showLayers || config.showEta)}<div
              class={`flex items-center ${sizes.gap} flex-wrap`}
            >
              {#if config.showLayers && status.layer_num != null && status.total_layers != null && status.total_layers > 0}<div
                  class={`flex items-center ${sizes.gap} text-white/70`}
                >
                  <Layers class={sizes.icon} />
                  <span class={sizes.text}>
                    <span class="text-white">{status.layer_num}</span>
                    <span class="mx-1">/</span>
                    <span>{status.total_layers}</span>
                  </span>
                </div>{/if}

              {#if config.showEta && status.remaining_time != null && status.remaining_time > 0}
                <div class={`flex items-center ${sizes.gap} text-white/70`}>
                  <Timer class={sizes.icon} />
                  <span class={`${sizes.text} text-white`}>
                    {formatDuration(status.remaining_time * 60)}
                  </span>
                </div>

                <div class={`flex items-center ${sizes.gap} text-white/70`}>
                  <Clock class={sizes.icon} />
                  <span class={`${sizes.text} text-white`}>
                    {$t('streamOverlay.eta')}
                    {formatETA(status.remaining_time, timeFormat, $t)}
                  </span>
                </div>
              {/if}
            </div>{/if}

          {#if !isPrinting}<div class={`${sizes.text} text-white/70 py-2`}>
              {status.connected ? $t('streamOverlay.printerIdle') : $t('streamOverlay.printerOffline')}
            </div>{/if}
        </div>
      </div>
    </div>{/if}{/if}
