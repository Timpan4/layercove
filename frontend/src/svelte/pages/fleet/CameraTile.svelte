<script lang="ts">
  import { AlertTriangle, VideoOff, WifiOff } from '@lucide/svelte';
  import { api, getAuthToken } from '../../../api/client';
  import { formatDuration } from '../../../utils/date';
  import {
    type CameraTileMode,
    type CameraTileProps,
    LIVE_FPS,
    classifyState,
    BUCKET_CHIP_CLASS,
  } from './CameraTileData';
  import { createQuery } from './queries.svelte';
  import { cameraSessionFor } from './camera.svelte';
  import { t } from '../../i18n';
  import { untrack } from 'svelte';
  import { inlineStyles } from './dom';

  let {
    printerId,
    printerName,
    provider = 'bambu',
    cameraRotation = 0,
    mode,
    snapshotIntervalMs,
    connected,
    onClick,
    statusMode = 'off',
    printerState = null,
    progress = null,
    remainingMin = null,
    layerNum = null,
    totalLayers = null,
    printName = null,
    hmsErrorCount = 0,
  }: CameraTileProps = $props();
  let bust = $state.raw(0);
  let errored = $state.raw(false);
  const lastModeRef: { current: CameraTileMode } = { current: untrack(() => mode) };
  const tokenGraceTimerRef: { current: ReturnType<typeof setTimeout> | null } = { current: null };
  const camerasQuery = createQuery(() => ({
    queryKey: ['printerCameras', printerId],
    queryFn: () => api.listPrinterCameras(printerId),
    enabled: provider === 'moonraker' && connected,
    staleTime: 30_000,
  }));
  const { data: cameras = [] } = $derived(camerasQuery.current);
  const cameraSession = cameraSessionFor(() => ({
    printerId,
    provider,
    cameras,
  }));
  const selectedCameraId = $derived(cameraSession.selectedCameraId);
  const setSelectedCameraId = $derived(cameraSession.setSelectedCameraId);
  const selectedCamera = $derived(cameraSession.selectedCamera);
  $effect(() => {
    void [connected, mode, printerId];
    return untrack(() => {
      if (tokenGraceTimerRef.current !== null) {
        clearTimeout(tokenGraceTimerRef.current);
        tokenGraceTimerRef.current = null;
      }
      const wasLive = lastModeRef.current === 'live';
      const isLive = mode === 'live';
      lastModeRef.current = mode;
      if (wasLive && !isLive) {
        const headers: Record<string, string> = {};
        const token = getAuthToken();
        if (token) headers['Authorization'] = `Bearer ${token}`;
        fetch(`/api/v1/printers/${printerId}/camera/stop`, {
          method: 'POST',
          keepalive: true,
          headers,
        }).catch(() => {});
      }
      errored = false;
      bust = bust + 1;
    });
  });
  $effect(() => {
    void [printerId];
    return untrack(() => {
      return () => {
        if (tokenGraceTimerRef.current !== null) {
          clearTimeout(tokenGraceTimerRef.current);
        }
        if (lastModeRef.current === 'live') {
          const headers: Record<string, string> = {};
          const token = getAuthToken();
          if (token) headers['Authorization'] = `Bearer ${token}`;
          fetch(`/api/v1/printers/${printerId}/camera/stop`, {
            method: 'POST',
            keepalive: true,
            headers,
          }).catch(() => {});
        }
      };
    });
  });
  $effect(() => {
    void [mode, snapshotIntervalMs];
    return untrack(() => {
      if (mode !== 'snapshot') return;
      const interval = setInterval(() => (bust = bust + 1), snapshotIntervalMs);
      return () => clearInterval(interval);
    });
  });
  const liveUrl = $derived(cameraSession.streamUrl(LIVE_FPS, bust));
  const snapshotUrl = $derived(cameraSession.snapshotUrl(bust));
  const handleClick = () => {
    if (onClick) onClick();
  };
  const handleMediaError = () => {
    if (getAuthToken() && cameraSession.waitingForToken) {
      if (tokenGraceTimerRef.current === null) {
        tokenGraceTimerRef.current = setTimeout(() => {
          tokenGraceTimerRef.current = null;
          errored = true;
        }, 5000);
      }
      return;
    }
    if (tokenGraceTimerRef.current !== null) {
      clearTimeout(tokenGraceTimerRef.current);
      tokenGraceTimerRef.current = null;
    }
    errored = true;
  };
  const handleMediaLoad = () => {
    errored = false;
    if (tokenGraceTimerRef.current !== null) {
      clearTimeout(tokenGraceTimerRef.current);
      tokenGraceTimerRef.current = null;
    }
  };
  const effectiveRotation = $derived(selectedCamera?.rotation ?? cameraRotation);
  const transform = $derived(effectiveRotation ? `rotate(${effectiveRotation}deg)` : undefined);
  const bucket = $derived(classifyState(printerState, hmsErrorCount));
  const showChip = $derived(connected && statusMode !== 'off' && bucket !== 'idle');
  const isPrintingOrPaused = $derived(bucket === 'printing' || bucket === 'paused');
  const showInfoStrip = $derived(connected && statusMode === 'full' && isPrintingOrPaused);
  const fileLabel = $derived(printName ?? null);
  const progressPct = $derived(progress != null ? Math.round(progress) : null);
  const hasLayers = $derived(layerNum != null && totalLayers != null && totalLayers > 0);
  const hasRemaining = $derived(remainingMin != null && remainingMin > 0);
  const MediaShell = $derived(onClick ? 'button' : 'div');
</script>

<div class="relative">
  <svelte:element
    this={MediaShell}
    {...onClick
      ? {
          type: 'button' as const,
          onclick: handleClick,
        }
      : {}}
    class="group relative aspect-video w-full overflow-hidden rounded-lg border border-bambu-dark-tertiary bg-black text-left focus:outline-none focus:ring-2 focus:ring-bambu-green"
    title={printerName}
  >
    {#if !connected || mode === 'paused'}<div
        class="absolute inset-0 flex items-center justify-center bg-bambu-dark/60"
      >
        {#if connected}<VideoOff class="h-8 w-8 text-bambu-gray/70" aria-hidden="true" />{:else}<WifiOff
            class="h-8 w-8 text-bambu-gray/70"
            aria-hidden="true"
          />{/if}
      </div>{:else}{#if errored}<div
          class="absolute inset-0 flex flex-col items-center justify-center gap-1 bg-black/80 text-bambu-gray"
        >
          <VideoOff class="h-7 w-7" aria-hidden="true" />
          <span class="text-xs">{$t('printers.camWall.noSignal')}</span>
        </div>{/if}{#if !errored || mode === 'snapshot'}{#key `${mode}-${bust}`}<img
            src={(mode === 'live' ? liveUrl : snapshotUrl) || undefined}
            alt={printerName}
            draggable={false}
            loading="lazy"
            class:invisible={errored}
            class="h-full w-full select-none object-contain"
            style={inlineStyles({
              transform,
            })}
            onerror={handleMediaError}
            onload={handleMediaLoad}
          />{/key}{/if}{/if}

    {#if showChip}<span
        class={`absolute left-2 top-2 flex items-center gap-1 rounded px-1.5 py-0.5 text-[10px] font-semibold uppercase tracking-wide ${BUCKET_CHIP_CLASS[bucket]}`}
      >
        {#if hmsErrorCount > 0}<AlertTriangle class="h-3 w-3" aria-hidden="true" />{/if}
        <span>{$t(`printers.status.${bucket}`)}</span>
      </span>{/if}

    <span
      class={`absolute right-2 top-2 rounded px-1.5 py-0.5 text-[10px] font-semibold uppercase tracking-wide ${mode === 'live' ? 'bg-red-500/80 text-white' : mode === 'snapshot' ? 'bg-amber-500/70 text-black' : 'bg-bambu-dark-tertiary/70 text-bambu-gray'}`}
    >
      {mode === 'live'
        ? $t('printers.camWall.live')
        : mode === 'snapshot'
          ? $t('printers.camWall.snap')
          : $t('printers.camWall.off')}
    </span>

    <div
      class="absolute inset-x-0 bottom-0 bg-gradient-to-t from-black/85 via-black/55 to-transparent px-2 pb-1.5 pt-3 text-white"
    >
      {#if showInfoStrip}<div class="mb-0.5 space-y-0.5 text-[11px] leading-tight text-white/90">
          {#if fileLabel}<div class="truncate" title={fileLabel}>
              {fileLabel}
            </div>{/if}
          <div class="flex flex-wrap items-center gap-x-2 gap-y-0.5 text-bambu-gray">
            {#if progressPct != null}<span class="font-semibold text-white">{progressPct}%</span>{/if}
            {#if hasLayers}<span>
                {$t('printers.camWall.layer', {
                  cur: layerNum,
                  total: totalLayers,
                })}
              </span>{/if}
            {#if hasRemaining}<span>
                {$t('printers.camWall.timeLeft', {
                  time: formatDuration((remainingMin ?? 0) * 60),
                })}
              </span>{/if}
          </div>
        </div>{/if}
      <span class="block truncate text-xs font-medium">{printerName}</span>
    </div>
  </svelte:element>
  {#if provider === 'moonraker' && cameras.length > 1}<div
      class="absolute right-2 top-9 z-10 flex w-20 flex-col gap-1"
    >
      {#each cameras.slice(0, 3) as camera (camera.id)}
        <button
          type="button"
          disabled={!camera.enabled ||
            !camera.available ||
            (!camera.supported_live && !camera.snapshot_available)}
          onclick={() => {
            setSelectedCameraId(camera.id);
            errored = false;
            bust = bust + 1;
          }}
          class={`relative h-10 overflow-hidden rounded border text-[10px] ${camera.id === selectedCameraId ? 'border-bambu-green' : 'border-bambu-dark-tertiary'} disabled:opacity-40`}
          title={camera.name}
        >
          {#if camera.snapshot_available}<img
              src={cameraSession.snapshotUrl(bust, camera.id) || undefined}
              alt=""
              loading="lazy"
            class:invisible={errored}
              class="h-full w-full object-cover"
            />{:else}<span class="flex h-full items-center justify-center bg-black/70 px-1 text-white">
              {camera.name}
            </span>{/if}
        </button>
      {/each}
      {#if cameras.length > 3}<select
          aria-label={$t('camera.moonraker.moreCameras')}
          value={selectedCameraId && cameras.slice(3).some((camera) => camera.id === selectedCameraId)
            ? selectedCameraId
            : ''}
          onchange={(event) => {
            setSelectedCameraId(Number(event.currentTarget.value));
            errored = false;
            bust = bust + 1;
          }}
          class="rounded border border-bambu-dark-tertiary bg-black/80 px-1 py-1 text-[10px] text-white"
        >
          <option value="">
            {$t('common.more', {
              count: cameras.length - 3,
            })}
          </option>
          {#each cameras.slice(3) as camera (camera.id)}
            <option value={camera.id} disabled={!camera.enabled || !camera.available}>
              {camera.name}
            </option>
          {/each}
        </select>{/if}
    </div>{/if}
</div>
