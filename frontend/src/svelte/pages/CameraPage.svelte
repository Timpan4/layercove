<script lang="ts">
  import { queryKeys } from '../../api/queryKeys';
  import {
    RefreshCw,
    AlertTriangle,
    Camera,
    Maximize,
    Minimize,
    WifiOff,
    ZoomIn,
    ZoomOut,
    Stethoscope,
  } from '@lucide/svelte';
  import { api, getAuthToken } from '../../api/client';
  import ChamberLight from './fleet/ChamberLight.svelte';
  import SkipObjectsModal from './fleet/SkipObjectsModal.svelte';
  import SkipObjectsIcon from './fleet/SkipObjectsIcon.svelte';
  import CameraDiagnoseModal from './fleet/CameraDiagnoseModal.svelte';
  import { createQuery, createMutation, queryClient } from './fleet/queries.svelte';
  import { cameraSessionFor } from './fleet/camera.svelte';
  import { t } from '../i18n';
  import { url } from '../router';
  import { hasPermission } from '../auth.svelte';
  import { showToast } from '../toast.svelte';
  import { untrack, onMount } from 'svelte';
  import { inlineStyles } from './fleet/dom';

  const MAX_RECONNECT_ATTEMPTS = 5;
  const INITIAL_RECONNECT_DELAY = 2000;
  const MAX_RECONNECT_DELAY = 30000;
  const STALL_CHECK_INTERVAL = 5000;
  const printerId = $derived($url.pathname.split('/')[2]);
  const id = $derived(parseInt(printerId || '0', 10));
  const searchParams = $derived($url.searchParams);
  const fpsParam = $derived(parseInt(searchParams.get('fps') || '15', 10));
  const fps = $derived(Math.min(Math.max(isNaN(fpsParam) ? 15 : fpsParam, 1), 30));
  let streamMode = $state.raw<'stream' | 'snapshot'>('stream');
  let showSkipObjectsModal = $state.raw(false);
  let showDiagnoseModal = $state.raw(false);
  let streamError = $state.raw(false);
  let streamLoading = $state.raw(true);
  let imageKey = $state.raw(Date.now());
  let transitioning = $state.raw(false);
  let isFullscreen = $state.raw(false);
  let reconnectAttempts = $state.raw(0);
  let isReconnecting = $state.raw(false);
  let reconnectCountdown = $state.raw(0);
  let zoomLevel = $state.raw(1);
  let panOffset = $state.raw({
    x: 0,
    y: 0,
  });
  let isPanning = $state.raw(false);
  let panStart = $state.raw({
    x: 0,
    y: 0,
  });
  let lastTouchDistance = $state.raw<number | null>(null);
  let lastTouchCenter = $state.raw<{
    x: number;
    y: number;
  } | null>(null);
  const imgRef: { current: HTMLImageElement | null } = { current: null };
  const containerRef: { current: HTMLDivElement | null } = { current: null };
  const reconnectTimerRef: { current: NodeJS.Timeout | null } = { current: null };
  const countdownIntervalRef: { current: NodeJS.Timeout | null } = { current: null };
  const stallCheckIntervalRef: { current: NodeJS.Timeout | null } = { current: null };
  const printerQuery = createQuery(() => ({
    queryKey: ['printer', id],
    queryFn: () => api.getPrinter(id),
    enabled: id > 0,
  }));
  const { data: printer } = $derived(printerQuery.current);
  const camerasQuery = createQuery(() => ({
    queryKey: ['printerCameras', id],
    queryFn: () => api.listPrinterCameras(id),
    enabled: id > 0 && printer?.provider === 'moonraker',
    staleTime: 30_000,
  }));
  const { data: cameras = [] } = $derived(camerasQuery.current);
  const cameraSession = cameraSessionFor(() => ({
    printerId: id,
    provider: printer?.provider,
    cameras,
  }));
  const selectedCameraId = $derived(cameraSession.selectedCameraId);
  const setSelectedCameraId = $derived(cameraSession.setSelectedCameraId);
  const statusQuery = createQuery(() => ({
    queryKey: queryKeys.printerStatus(id),
    queryFn: () => api.getPrinterStatus(id),
    refetchInterval: 30000,
    enabled: id > 0,
  }));
  const { data: status } = $derived(statusQuery.current);
  const chamberLightMutation = createMutation({
    mutationFn: (on: boolean) => api.setChamberLight(id, on),
    onMutate: async (on) => {
      await queryClient.cancelQueries({
        queryKey: queryKeys.printerStatus(id),
      });
      const previousStatus = queryClient.getQueryData(queryKeys.printerStatus(id));
      queryClient.setQueryData(queryKeys.printerStatus(id), (old: typeof status) => ({
        ...old,
        chamber_light: on,
      }));
      return {
        previousStatus,
      };
    },
    onSuccess: (_, on) => {
      showToast(`Chamber light ${on ? 'on' : 'off'}`);
    },
    onError: (error: Error, _, context) => {
      if (context?.previousStatus) {
        queryClient.setQueryData(queryKeys.printerStatus(id), context.previousStatus);
      }
      showToast(error.message || $t('printers.toast.failedToControlChamberLight'), 'error');
    },
  });
  const isPrintingWithObjects = $derived(
    (status?.state === 'RUNNING' || status?.state === 'PAUSE') && (status?.printable_objects_count ?? 0) >= 2,
  );
  $effect(() => {
    void [printer];
    return untrack(() => {
      if (printer) {
        document.title = `${printer.name} - Camera`;
      }
      return () => {
        document.title = 'Bambuddy';
      };
    });
  });
  const stopSentRef = { current: false };
  $effect(() => {
    void [id];
    return untrack(() => {
      const stopUrl = `/api/v1/printers/${id}/camera/stop`;
      stopSentRef.current = false;
      const sendStopOnce = () => {
        if (id > 0 && !stopSentRef.current) {
          stopSentRef.current = true;
          const headers: Record<string, string> = {};
          const token = getAuthToken();
          if (token) headers['Authorization'] = `Bearer ${token}`;
          fetch(stopUrl, {
            method: 'POST',
            keepalive: true,
            headers,
          }).catch(() => {});
        }
      };
      const handleBeforeUnload = () => {
        sendStopOnce();
      };
      window.addEventListener('beforeunload', handleBeforeUnload);
      const imgElement = imgRef.current;
      return () => {
        window.removeEventListener('beforeunload', handleBeforeUnload);
        if (imgElement) {
          imgElement.src = '';
        }
        sendStopOnce();
      };
    });
  });
  $effect(() => {
    void [streamMode, streamLoading, imageKey, transitioning];
    return untrack(() => {
      if (streamLoading && !transitioning) {
        const timeout = streamMode === 'stream' ? 3000 : 20000;
        const timer = setTimeout(() => {
          streamLoading = false;
        }, timeout);
        return () => clearTimeout(timer);
      }
    });
  });
  $effect(() => {
    void [streamMode, transitioning];
    return untrack(() => {
      const handleFullscreenChange = () => {
        const nowFullscreen = !!document.fullscreenElement;
        isFullscreen = nowFullscreen;
        zoomLevel = 1;
        panOffset = {
          x: 0,
          y: 0,
        };
        if (streamMode === 'stream' && !transitioning) {
          if (imgRef.current) {
            imgRef.current.src = '';
          }
          setTimeout(() => {
            streamLoading = true;
            imageKey = Date.now();
          }, 200);
        }
      };
      document.addEventListener('fullscreenchange', handleFullscreenChange);
      return () => document.removeEventListener('fullscreenchange', handleFullscreenChange);
    });
  });
  onMount(() => {
    let saveTimeout: NodeJS.Timeout;
    const saveWindowState = () => {
      clearTimeout(saveTimeout);
      saveTimeout = setTimeout(() => {
        localStorage.setItem(
          'cameraWindowState',
          JSON.stringify({
            width: window.outerWidth,
            height: window.outerHeight,
            left: window.screenX,
            top: window.screenY,
          }),
        );
      }, 500);
    };
    window.addEventListener('resize', saveWindowState);
    return () => {
      clearTimeout(saveTimeout);
      window.removeEventListener('resize', saveWindowState);
    };
  });
  onMount(() => {
    return () => {
      if (reconnectTimerRef.current) {
        clearTimeout(reconnectTimerRef.current);
      }
      if (countdownIntervalRef.current) {
        clearInterval(countdownIntervalRef.current);
      }
      if (stallCheckIntervalRef.current) {
        clearInterval(stallCheckIntervalRef.current);
      }
    };
  });
  const attemptReconnect = () => {
    if (reconnectAttempts >= MAX_RECONNECT_ATTEMPTS) {
      isReconnecting = false;
      streamError = true;
      return;
    }
    const delay = Math.min(INITIAL_RECONNECT_DELAY * Math.pow(2, reconnectAttempts), MAX_RECONNECT_DELAY);
    isReconnecting = true;
    reconnectCountdown = Math.ceil(delay / 1000);
    countdownIntervalRef.current = setInterval(() => {
      reconnectCountdown = ((prev: typeof reconnectCountdown) => {
        if (prev <= 1) {
          if (countdownIntervalRef.current) {
            clearInterval(countdownIntervalRef.current);
          }
          return 0;
        }
        return prev - 1;
      })(reconnectCountdown);
    }, 1000);
    reconnectTimerRef.current = setTimeout(() => {
      reconnectAttempts = reconnectAttempts + 1;
      isReconnecting = false;
      streamLoading = true;
      streamError = false;
      if (imgRef.current) {
        imgRef.current.src = '';
      }
      imageKey = Date.now();
    }, delay);
  };
  $effect(() => {
    void [streamMode, streamLoading, streamError, isReconnecting, transitioning, id, attemptReconnect];
    return untrack(() => {
      if (streamMode !== 'stream' || streamLoading || isReconnecting || transitioning) {
        if (stallCheckIntervalRef.current) {
          clearInterval(stallCheckIntervalRef.current);
          stallCheckIntervalRef.current = null;
        }
        return;
      }
      const probeId = id;
      let disposed = false;
      let probing = false;
      stallCheckIntervalRef.current = setInterval(async () => {
        if (probing || disposed) return;
        probing = true;
        try {
          const status = await api.getCameraStatus(probeId);
          if (disposed || probeId !== id || isReconnecting) return;
          if (status.stalled || (!status.active && !streamError)) {
            console.log(
              `Stream issue detected: stalled=${status.stalled}, active=${status.active}, reconnecting...`,
            );
            if (stallCheckIntervalRef.current) {
              clearInterval(stallCheckIntervalRef.current);
              stallCheckIntervalRef.current = null;
            }
            streamLoading = false;
            attemptReconnect();
          }
        } catch {
          // A failed probe is inconclusive. Retry on the next interval.
        } finally {
          probing = false;
        }
      }, STALL_CHECK_INTERVAL);
      return () => {
        disposed = true;
        if (stallCheckIntervalRef.current) {
          clearInterval(stallCheckIntervalRef.current);
          stallCheckIntervalRef.current = null;
        }
      };
    });
  });
  const handleStreamError = () => {
    streamLoading = false;
    if (streamMode === 'stream' && reconnectAttempts < MAX_RECONNECT_ATTEMPTS) {
      attemptReconnect();
    } else {
      streamError = true;
    }
  };
  const handleStreamLoad = () => {
    streamLoading = false;
    streamError = false;
    reconnectAttempts = 0;
    isReconnecting = false;
    if (reconnectTimerRef.current) {
      clearTimeout(reconnectTimerRef.current);
    }
    if (countdownIntervalRef.current) {
      clearInterval(countdownIntervalRef.current);
    }
    if (imgRef.current && !localStorage.getItem('cameraWindowState')) {
      const img = imgRef.current;
      const videoWidth = img.naturalWidth;
      const videoHeight = img.naturalHeight;
      if (videoWidth > 0 && videoHeight > 0) {
        const headerHeight = 45;
        const padding = 16;
        const chromeWidth = window.outerWidth - window.innerWidth;
        const chromeHeight = window.outerHeight - window.innerHeight;
        const targetWidth = videoWidth + padding + chromeWidth;
        const targetHeight = videoHeight + headerHeight + padding + chromeHeight;
        try {
          window.resizeTo(targetWidth, targetHeight);
        } catch {}
      }
    }
  };
  const stopStream = () => {
    if (id > 0) {
      const headers: Record<string, string> = {};
      const token = getAuthToken();
      if (token) headers['Authorization'] = `Bearer ${token}`;
      fetch(`/api/v1/printers/${id}/camera/stop`, {
        method: 'POST',
        headers,
      }).catch(() => {});
    }
  };
  const switchToMode = (newMode: 'stream' | 'snapshot') => {
    if (streamMode === newMode || transitioning) return;
    transitioning = true;
    streamLoading = true;
    streamError = false;
    reconnectAttempts = 0;
    isReconnecting = false;
    zoomLevel = 1;
    panOffset = {
      x: 0,
      y: 0,
    };
    if (reconnectTimerRef.current) {
      clearTimeout(reconnectTimerRef.current);
    }
    if (countdownIntervalRef.current) {
      clearInterval(countdownIntervalRef.current);
    }
    if (imgRef.current) {
      imgRef.current.src = '';
    }
    if (streamMode === 'stream') {
      stopStream();
    }
    setTimeout(() => {
      streamMode = newMode;
      imageKey = Date.now();
      transitioning = false;
    }, 100);
  };
  const refresh = () => {
    if (transitioning) return;
    transitioning = true;
    streamLoading = true;
    streamError = false;
    reconnectAttempts = 0;
    isReconnecting = false;
    if (reconnectTimerRef.current) {
      clearTimeout(reconnectTimerRef.current);
    }
    if (countdownIntervalRef.current) {
      clearInterval(countdownIntervalRef.current);
    }
    if (imgRef.current) {
      imgRef.current.src = '';
    }
    if (streamMode === 'stream') {
      stopStream();
    }
    setTimeout(() => {
      imageKey = Date.now();
      transitioning = false;
    }, 100);
  };
  const toggleFullscreen = () => {
    if (!containerRef.current) return;
    if (document.fullscreenElement) {
      document.exitFullscreen();
    } else {
      containerRef.current.requestFullscreen();
    }
  };
  const handleZoomIn = () => {
    zoomLevel = Math.min(zoomLevel + 0.5, 4);
  };
  const handleZoomOut = () => {
    zoomLevel = ((prev: typeof zoomLevel) => {
      const newZoom = Math.max(prev - 0.5, 1);
      if (newZoom === 1)
        panOffset = {
          x: 0,
          y: 0,
        };
      return newZoom;
    })(zoomLevel);
  };
  const handleWheel = (e: WheelEvent) => {
    e.preventDefault();
    if (e.deltaY < 0) {
      handleZoomIn();
    } else {
      handleZoomOut();
    }
  };
  const handleImageMouseDown = (e: MouseEvent) => {
    if (zoomLevel > 1) {
      e.preventDefault();
      isPanning = true;
      panStart = {
        x: e.clientX - panOffset.x,
        y: e.clientY - panOffset.y,
      };
    }
  };
  const getMaxPan = () => {
    if (!containerRef.current) {
      return {
        x: 300,
        y: 200,
      };
    }
    const container = containerRef.current.getBoundingClientRect();
    const maxX = (container.width * (zoomLevel - 1)) / 2;
    const maxY = (container.height * (zoomLevel - 1)) / 2;
    return {
      x: Math.max(50, maxX),
      y: Math.max(50, maxY),
    };
  };
  const handleImageMouseMove = (e: MouseEvent) => {
    if (isPanning && zoomLevel > 1) {
      const newX = e.clientX - panStart.x;
      const newY = e.clientY - panStart.y;
      const maxPan = getMaxPan();
      panOffset = {
        x: Math.max(-maxPan.x, Math.min(maxPan.x, newX)),
        y: Math.max(-maxPan.y, Math.min(maxPan.y, newY)),
      };
    }
  };
  const handleImageMouseUp = () => {
    isPanning = false;
  };
  const getTouchDistance = (touches: TouchList) => {
    if (touches.length < 2) return 0;
    const dx = touches[0].clientX - touches[1].clientX;
    const dy = touches[0].clientY - touches[1].clientY;
    return Math.sqrt(dx * dx + dy * dy);
  };
  const getTouchCenter = (touches: TouchList) => {
    if (touches.length < 2) {
      return {
        x: touches[0].clientX,
        y: touches[0].clientY,
      };
    }
    return {
      x: (touches[0].clientX + touches[1].clientX) / 2,
      y: (touches[0].clientY + touches[1].clientY) / 2,
    };
  };
  const handleTouchStart = (e: TouchEvent) => {
    if (e.touches.length === 2) {
      e.preventDefault();
      lastTouchDistance = getTouchDistance(e.touches);
      lastTouchCenter = getTouchCenter(e.touches);
    } else if (e.touches.length === 1 && zoomLevel > 1) {
      e.preventDefault();
      isPanning = true;
      panStart = {
        x: e.touches[0].clientX - panOffset.x,
        y: e.touches[0].clientY - panOffset.y,
      };
    }
  };
  const handleTouchMove = (e: TouchEvent) => {
    if (e.touches.length === 2 && lastTouchDistance !== null) {
      e.preventDefault();
      const newDistance = getTouchDistance(e.touches);
      const scale = newDistance / lastTouchDistance;
      zoomLevel = ((prev: typeof zoomLevel) => {
        const newZoom = Math.max(1, Math.min(4, prev * scale));
        if (newZoom === 1) {
          panOffset = {
            x: 0,
            y: 0,
          };
        }
        return newZoom;
      })(zoomLevel);
      lastTouchDistance = newDistance;
      const newCenter = getTouchCenter(e.touches);
      if (lastTouchCenter) {
        const maxPan = getMaxPan();
        panOffset = {
          x: Math.max(-maxPan.x, Math.min(maxPan.x, panOffset.x + (newCenter.x - lastTouchCenter.x))),
          y: Math.max(-maxPan.y, Math.min(maxPan.y, panOffset.y + (newCenter.y - lastTouchCenter.y))),
        };
      }
      lastTouchCenter = newCenter;
    } else if (e.touches.length === 1 && isPanning && zoomLevel > 1) {
      e.preventDefault();
      const newX = e.touches[0].clientX - panStart.x;
      const newY = e.touches[0].clientY - panStart.y;
      const maxPan = getMaxPan();
      panOffset = {
        x: Math.max(-maxPan.x, Math.min(maxPan.x, newX)),
        y: Math.max(-maxPan.y, Math.min(maxPan.y, newY)),
      };
    }
  };
  const handleTouchEnd = (e: TouchEvent) => {
    if (e.touches.length < 2) {
      lastTouchDistance = null;
      lastTouchCenter = null;
    }
    if (e.touches.length === 0) {
      isPanning = false;
    }
  };
  const resetZoom = () => {
    zoomLevel = 1;
    panOffset = {
      x: 0,
      y: 0,
    };
  };
  const currentUrl = $derived(
    transitioning
      ? ''
      : streamMode === 'stream'
        ? cameraSession.streamUrl(fps, imageKey)
        : cameraSession.snapshotUrl(imageKey),
  );
  const isDisabled = $derived(streamLoading || transitioning || isReconnecting);
</script>

{#if !id}<div class="min-h-screen bg-black flex items-center justify-center">
    <p class="text-white">{$t('camera.invalidPrinterId')}</p>
  </div>{:else}<div bind:this={containerRef.current} class="min-h-screen bg-black flex flex-col">
    <div
      class="flex items-center justify-between px-4 py-2 bg-bambu-dark-secondary border-b border-bambu-dark-tertiary"
    >
      <h1 class="text-sm font-medium text-white flex items-center gap-2">
        <Camera class="w-4 h-4" />
        {printer?.name || `Printer ${id}`}
      </h1>
      <div class="flex items-center gap-2">
        {#if printer?.provider === 'moonraker' && cameras.length > 1}<div class="flex items-center gap-1">
            {#each cameras.slice(0, 3) as camera (camera.id)}
              <button
                type="button"
                disabled={!camera.enabled ||
                  !camera.available ||
                  (!camera.supported_live && !camera.snapshot_available)}
                onclick={() => {
                  setSelectedCameraId(camera.id);
                  streamError = false;
                  streamLoading = true;
                  imageKey = Date.now();
                }}
                class={`rounded px-2 py-1 text-xs ${camera.id === selectedCameraId ? 'bg-bambu-green text-white' : 'bg-bambu-dark text-bambu-gray'} disabled:opacity-40`}
                title={camera.name}
              >
                {camera.name}
              </button>
            {/each}
            {#if cameras.length > 3}<select
                aria-label={$t('camera.moonraker.moreCameras')}
                value={cameras.slice(3).some((camera) => camera.id === selectedCameraId)
                  ? (selectedCameraId ?? '')
                  : ''}
                onchange={(event) => {
                  setSelectedCameraId(Number(event.currentTarget.value));
                  streamError = false;
                  streamLoading = true;
                  imageKey = Date.now();
                }}
                class="rounded bg-bambu-dark px-2 py-1 text-xs text-white"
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

        <div role="group" aria-label={$t('camera.mode')} class="flex bg-bambu-dark rounded p-0.5">
          <button
            onclick={() => switchToMode('stream')}
            aria-pressed={streamMode === 'stream'}
            disabled={isDisabled}
            class={`px-3 py-1 text-xs rounded transition-colors ${streamMode === 'stream' ? 'bg-bambu-green text-white' : 'text-bambu-gray hover:text-white disabled:opacity-50'}`}
          >
            {$t('camera.live')}
          </button>
          <button
            onclick={() => switchToMode('snapshot')}
            aria-pressed={streamMode === 'snapshot'}
            disabled={isDisabled}
            class={`px-3 py-1 text-xs rounded transition-colors ${streamMode === 'snapshot' ? 'bg-bambu-green text-white' : 'text-bambu-gray hover:text-white disabled:opacity-50'}`}
          >
            {$t('camera.snapshot')}
          </button>
        </div>
        <button
          onclick={() => chamberLightMutation.mutate(!status?.chamber_light)}
          disabled={!status?.connected ||
            chamberLightMutation.isPending ||
            !hasPermission('printers:control')}
          class={`p-1.5 rounded disabled:opacity-50 ${status?.chamber_light ? 'bg-yellow-500/20 hover:bg-yellow-500/30' : 'hover:bg-bambu-dark-tertiary'}`}
          title={!hasPermission('printers:control')
            ? $t('printers.permission.noControl')
            : $t('camera.chamberLight')}
        >
          <ChamberLight on={status?.chamber_light ?? false} className="w-4 h-4" />
        </button>
        <button
          onclick={() => (showSkipObjectsModal = true)}
          disabled={!isPrintingWithObjects || !hasPermission('printers:control')}
          class={`p-1.5 rounded disabled:opacity-50 ${isPrintingWithObjects && hasPermission('printers:control') ? 'hover:bg-bambu-dark-tertiary' : ''}`}
          title={!hasPermission('printers:control')
            ? $t('printers.permission.noControl')
            : !isPrintingWithObjects
              ? $t('printers.skipObjects.onlyWhilePrinting')
              : $t('printers.skipObjects.tooltip')}
        >
          <SkipObjectsIcon className="w-4 h-4 text-bambu-gray" />
        </button>
        <button
          onclick={refresh}
          disabled={isDisabled}
          class="p-1.5 hover:bg-bambu-dark-tertiary rounded disabled:opacity-50"
          title={streamMode === 'stream' ? $t('camera.restartStream') : $t('camera.refreshSnapshot')}
        >
          <RefreshCw class={`w-4 h-4 text-bambu-gray ${isDisabled ? 'animate-spin' : ''}`} />
        </button>
        <button
          onclick={() => (showDiagnoseModal = true)}
          class="p-1.5 hover:bg-bambu-dark-tertiary rounded"
          title={$t('camera.diagnose.button')}
        >
          <Stethoscope class="w-4 h-4 text-bambu-gray" />
        </button>
        <button
          onclick={toggleFullscreen}
          class="p-1.5 hover:bg-bambu-dark-tertiary rounded"
          title={isFullscreen ? $t('camera.exitFullscreen') : $t('camera.fullscreen')}
        >
          {#if isFullscreen}<Minimize class="w-4 h-4 text-bambu-gray" />{:else}<Maximize
              class="w-4 h-4 text-bambu-gray"
            />{/if}
        </button>
      </div>
    </div>

    <div
      onmousedown={(event) => {
        if (event.target instanceof HTMLImageElement) handleImageMouseDown(event);
      }}
      role="presentation"
      class="flex-1 flex items-center justify-center p-2 overflow-hidden"
      onwheel={handleWheel}
      onmousemove={handleImageMouseMove}
      onmouseup={handleImageMouseUp}
      onmouseleave={handleImageMouseUp}
      ontouchstart={handleTouchStart}
      ontouchmove={handleTouchMove}
      ontouchend={handleTouchEnd}
      style={inlineStyles({
        touchAction: 'none',
      })}
    >
      <div class="relative w-full h-full flex items-center justify-center">
        {#if (streamLoading || transitioning) && !isReconnecting}<div
            class="absolute inset-0 flex items-center justify-center bg-black/50 z-10"
          >
            <div class="text-center">
              <RefreshCw class="w-8 h-8 text-bambu-gray animate-spin mx-auto mb-2" />
              <p class="text-sm text-bambu-gray">
                {streamMode === 'stream' ? $t('camera.connectingToCamera') : $t('camera.capturingSnapshot')}
              </p>
            </div>
          </div>{/if}
        {#if isReconnecting}<div class="absolute inset-0 flex items-center justify-center bg-black/80 z-10">
            <div class="text-center p-4">
              <WifiOff class="w-10 h-10 text-orange-400 mx-auto mb-3" />
              <p class="text-white mb-2">{$t('camera.connectionLost')}</p>
              <p class="text-sm text-bambu-gray mb-3">
                {$t('camera.reconnecting', {
                  countdown: reconnectCountdown,
                  attempt: Math.min(reconnectAttempts + 1, MAX_RECONNECT_ATTEMPTS),
                  max: MAX_RECONNECT_ATTEMPTS,
                })}
              </p>
              <button
                onclick={refresh}
                class="px-4 py-2 bg-bambu-green text-white text-sm rounded hover:bg-bambu-green/80 transition-colors"
              >
                {$t('camera.reconnectNow')}
              </button>
            </div>
          </div>{/if}
        {#if streamError && !isReconnecting}<div
            class="absolute inset-0 flex items-center justify-center bg-black z-10"
          >
            <div class="text-center p-4">
              <AlertTriangle class="w-12 h-12 text-orange-400 mx-auto mb-3" />
              <p class="text-white mb-2">{$t('camera.cameraUnavailable')}</p>
              <p class="text-xs text-bambu-gray mb-4 max-w-md">
                {$t('camera.cameraUnavailableDesc')}
              </p>
              <div class="flex gap-2 justify-center">
                <button
                  onclick={refresh}
                  class="px-4 py-2 bg-bambu-green text-white rounded hover:bg-bambu-green/80 transition-colors"
                >
                  {$t('camera.retry')}
                </button>
                <button
                  onclick={() => (showDiagnoseModal = true)}
                  class="px-4 py-2 bg-bambu-dark border border-bambu-dark-tertiary text-bambu-gray hover:text-white rounded transition-colors"
                >
                  {$t('camera.diagnose.button')}
                </button>
              </div>
            </div>
          </div>{/if}
        {#key imageKey}<img
            bind:this={imgRef.current}
            src={currentUrl}
            alt={$t('camera.cameraStream')}
            class="max-w-full max-h-full object-contain select-none"
            style={inlineStyles({
              transform: `scale(${zoomLevel}) translate(${panOffset.x / zoomLevel}px, ${panOffset.y / zoomLevel}px) rotate(${printer?.camera_rotation || 0}deg)`,
              ...(printer?.camera_rotation === 90 || printer?.camera_rotation === 270
                ? {
                    maxWidth: '100vh',
                    maxHeight: '100vw',
                  }
                : {}),
              cursor: zoomLevel > 1 ? (isPanning ? 'grabbing' : 'grab') : 'default',
            })}
            onerror={currentUrl ? handleStreamError : undefined}
            onload={currentUrl ? handleStreamLoad : undefined}
            draggable={false}
          />{/key}

        <div class="absolute bottom-4 left-4 flex items-center gap-1.5 bg-black/60 rounded-lg px-2 py-1.5">
          <button
            onclick={handleZoomOut}
            disabled={zoomLevel <= 1}
            class="p-1.5 hover:bg-white/10 rounded disabled:opacity-30"
            title={$t('camera.zoomOut')}
          >
            <ZoomOut class="w-4 h-4 text-white" />
          </button>
          <button
            onclick={resetZoom}
            class="px-2 py-1 text-sm text-white hover:bg-white/10 rounded min-w-[48px]"
            title={$t('camera.resetZoom')}
          >
            {Math.round(zoomLevel * 100)}%
          </button>
          <button
            onclick={handleZoomIn}
            disabled={zoomLevel >= 4}
            class="p-1.5 hover:bg-white/10 rounded disabled:opacity-30"
            title={$t('camera.zoomIn')}
          >
            <ZoomIn class="w-4 h-4 text-white" />
          </button>
        </div>
      </div>
    </div>

    <SkipObjectsModal
      printerId={id}
      isOpen={showSkipObjectsModal}
      onClose={() => (showSkipObjectsModal = false)}
    />

    {#if showDiagnoseModal}<CameraDiagnoseModal
        printerId={id}
        printerName={printer?.name || null}
        onClose={() => (showDiagnoseModal = false)}
      />{/if}
  </div>{/if}
