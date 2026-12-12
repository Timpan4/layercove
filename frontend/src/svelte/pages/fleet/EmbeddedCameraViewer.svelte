<script lang="ts">
  import { queryKeys } from '../../../api/queryKeys';
  import {
    X,
    RefreshCw,
    AlertTriangle,
    Maximize2,
    Minimize2,
    GripVertical,
    WifiOff,
    ZoomIn,
    ZoomOut,
    Fullscreen,
    Minimize,
    Stethoscope,
  } from '@lucide/svelte';
  import { api, getAuthToken } from '../../../api/client';
  import ChamberLight from './ChamberLight.svelte';
  import SkipObjectsModal from './SkipObjectsModal.svelte';
  import SkipObjectsIcon from './SkipObjectsIcon.svelte';
  import CameraDiagnoseModal from './CameraDiagnoseModal.svelte';
  import { createQuery, createMutation, queryClient } from './queries.svelte';
  import { cameraSessionFor } from './camera.svelte';
  import { t } from '../../i18n';
  import { hasPermission } from '../../auth.svelte';
  import { showToast } from '../../toast.svelte';
  import { untrack, onMount } from 'svelte';
  import { inlineStyles } from './dom';

  interface EmbeddedCameraViewerProps {
    printerId: number;
    printerName: string;
    viewerIndex?: number;
    onClose: () => void;
  }
  const STORAGE_KEY_PREFIX = 'embeddedCameraState_';
  const MAX_RECONNECT_ATTEMPTS = 5;
  const INITIAL_RECONNECT_DELAY = 2000;
  const MAX_RECONNECT_DELAY = 30000;
  const STALL_CHECK_INTERVAL = 5000;
  interface CameraState {
    x: number;
    y: number;
    width: number;
    height: number;
  }
  const DEFAULT_STATE: CameraState = {
    x: window.innerWidth - 420,
    y: 20,
    width: 400,
    height: 300,
  };
  let { printerId, printerName, viewerIndex = 0, onClose }: EmbeddedCameraViewerProps = $props();
  const storageKey = $derived(`${STORAGE_KEY_PREFIX}${printerId}`);
  const loadState = (): CameraState => {
    try {
      const saved = localStorage.getItem(storageKey);
      if (saved) {
        const state = JSON.parse(saved);
        return {
          x: Math.min(Math.max(0, state.x), window.innerWidth - 100),
          y: Math.min(Math.max(0, state.y), window.innerHeight - 100),
          width: Math.max(200, Math.min(state.width, window.innerWidth - 20)),
          height: Math.max(150, Math.min(state.height, window.innerHeight - 20)),
        };
      }
    } catch {}
    const offset = viewerIndex * 30;
    return {
      ...DEFAULT_STATE,
      x: Math.max(0, DEFAULT_STATE.x - offset),
      y: Math.max(0, DEFAULT_STATE.y + offset),
    };
  };
  let viewerState = $state.raw<CameraState>(untrack(loadState));
  let isDragging = $state.raw(false);
  let isResizing = $state.raw(false);
  let dragOffset = $state.raw({
    x: 0,
    y: 0,
  });
  let isMinimized = $state.raw(false);
  let isFullscreen = $state.raw(false);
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
  let streamError = $state.raw(false);
  let streamLoading = $state.raw(true);
  let imageKey = $state.raw(Date.now());
  let reconnectAttempts = $state.raw(0);
  let isReconnecting = $state.raw(false);
  let reconnectCountdown = $state.raw(0);
  const containerRef: { current: HTMLDivElement | null } = { current: null };
  const imgRef: { current: HTMLImageElement | null } = { current: null };
  const reconnectTimerRef: { current: NodeJS.Timeout | null } = { current: null };
  const countdownIntervalRef: { current: NodeJS.Timeout | null } = { current: null };
  const stallCheckIntervalRef: { current: NodeJS.Timeout | null } = { current: null };
  let showSkipObjectsModal = $state.raw(false);
  let showDiagnoseModal = $state.raw(false);
  const printerQuery = createQuery(() => ({
    queryKey: ['printer', printerId],
    queryFn: () => api.getPrinter(printerId),
    enabled: printerId > 0,
  }));
  const { data: printer } = $derived(printerQuery.current);
  const camerasQuery = createQuery(() => ({
    queryKey: ['printerCameras', printerId],
    queryFn: () => api.listPrinterCameras(printerId),
    enabled: printer?.provider === 'moonraker',
    staleTime: 30_000,
  }));
  const { data: cameras = [] } = $derived(camerasQuery.current);
  const cameraSession = cameraSessionFor(() => ({
    printerId,
    provider: printer?.provider,
    cameras,
  }));
  const selectedCameraId = $derived(cameraSession.selectedCameraId);
  const setSelectedCameraId = $derived(cameraSession.setSelectedCameraId);
  const statusQuery = createQuery(() => ({
    queryKey: queryKeys.printerStatus(printerId),
    queryFn: () => api.getPrinterStatus(printerId),
    refetchInterval: 30000,
    enabled: printerId > 0,
  }));
  const { data: status } = $derived(statusQuery.current);
  const chamberLightMutation = createMutation({
    mutationFn: (on: boolean) => api.setChamberLight(printerId, on),
    onMutate: async (on) => {
      await queryClient.cancelQueries({
        queryKey: queryKeys.printerStatus(printerId),
      });
      const previousStatus = queryClient.getQueryData(queryKeys.printerStatus(printerId));
      queryClient.setQueryData(queryKeys.printerStatus(printerId), (old: typeof status) => ({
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
        queryClient.setQueryData(queryKeys.printerStatus(printerId), context.previousStatus);
      }
      showToast(error.message || $t('printers.toast.failedToControlChamberLight'), 'error');
    },
  });
  const isPrintingWithObjects = $derived(
    (status?.state === 'RUNNING' || status?.state === 'PAUSE') && (status?.printable_objects_count ?? 0) >= 2,
  );
  $effect(() => {
    void [viewerState, storageKey];
    return untrack(() => {
      const saveTimeout = setTimeout(() => {
        localStorage.setItem(storageKey, JSON.stringify(viewerState));
      }, 500);
      return () => clearTimeout(saveTimeout);
    });
  });
  const stopSentRef = { current: false };
  $effect(() => {
    void [printerId];
    return untrack(() => {
      stopSentRef.current = false;
      const stopUrl = `/api/v1/printers/${printerId}/camera/stop`;
      const sendStopOnce = () => {
        if (printerId > 0 && !stopSentRef.current) {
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
      const imgElement = imgRef.current;
      return () => {
        if (imgElement) {
          imgElement.src = '';
        }
        sendStopOnce();
        if (reconnectTimerRef.current) clearTimeout(reconnectTimerRef.current);
        if (countdownIntervalRef.current) clearInterval(countdownIntervalRef.current);
        if (stallCheckIntervalRef.current) clearInterval(stallCheckIntervalRef.current);
      };
    });
  });
  $effect(() => {
    void [streamLoading, imageKey];
    return untrack(() => {
      if (streamLoading) {
        const timer = setTimeout(() => (streamLoading = false), 3000);
        return () => clearTimeout(timer);
      }
    });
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
          if (countdownIntervalRef.current) clearInterval(countdownIntervalRef.current);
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
      if (imgRef.current) imgRef.current.src = '';
      imageKey = Date.now();
    }, delay);
  };
  $effect(() => {
    void [streamLoading, streamError, isReconnecting, isMinimized, printerId, attemptReconnect];
    return untrack(() => {
      if (streamLoading || isReconnecting || isMinimized) {
        if (stallCheckIntervalRef.current) {
          clearInterval(stallCheckIntervalRef.current);
          stallCheckIntervalRef.current = null;
        }
        return;
      }
      const probeId = printerId;
      let disposed = false;
      let probing = false;
      stallCheckIntervalRef.current = setInterval(async () => {
        if (probing || disposed) return;
        probing = true;
        try {
          const status = await api.getCameraStatus(probeId);
          if (disposed || probeId !== printerId || isReconnecting) return;
          if (status.stalled || (!status.active && !streamError)) {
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
  onMount(() => {
    const handleFullscreenChange = () => {
      const nowFullscreen = !!document.fullscreenElement;
      isFullscreen = nowFullscreen;
      if (!nowFullscreen) {
        zoomLevel = 1;
        panOffset = {
          x: 0,
          y: 0,
        };
      }
    };
    document.addEventListener('fullscreenchange', handleFullscreenChange);
    return () => document.removeEventListener('fullscreenchange', handleFullscreenChange);
  });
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
    if (!containerRef.current || !imgRef.current) {
      return {
        x: 200,
        y: 150,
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
  const handleStreamError = () => {
    streamLoading = false;
    if (reconnectAttempts < MAX_RECONNECT_ATTEMPTS) {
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
    if (reconnectTimerRef.current) clearTimeout(reconnectTimerRef.current);
    if (countdownIntervalRef.current) clearInterval(countdownIntervalRef.current);
  };
  const refresh = () => {
    streamLoading = true;
    streamError = false;
    reconnectAttempts = 0;
    isReconnecting = false;
    if (reconnectTimerRef.current) clearTimeout(reconnectTimerRef.current);
    if (countdownIntervalRef.current) clearInterval(countdownIntervalRef.current);
    const stopHeaders: Record<string, string> = {};
    const stopToken = getAuthToken();
    if (stopToken) stopHeaders['Authorization'] = `Bearer ${stopToken}`;
    fetch(`/api/v1/printers/${printerId}/camera/stop`, {
      method: 'POST',
      headers: stopHeaders,
    }).catch(() => {});
    if (imgRef.current) imgRef.current.src = '';
    setTimeout(() => (imageKey = Date.now()), 100);
  };
  const handleMouseDown = (e: MouseEvent) => {
    if ((e.target as HTMLElement).closest('.no-drag')) return;
    isDragging = true;
    dragOffset = {
      x: e.clientX - viewerState.x,
      y: e.clientY - viewerState.y,
    };
  };
  const handleDragTouchStart = (e: TouchEvent) => {
    if ((e.target as HTMLElement).closest('.no-drag')) return;
    const touch = e.touches[0];
    isDragging = true;
    dragOffset = {
      x: touch.clientX - viewerState.x,
      y: touch.clientY - viewerState.y,
    };
  };
  const handleResizeMouseDown = (e: MouseEvent) => {
    e.stopPropagation();
    isResizing = true;
  };
  const handleResizeTouchStart = (e: TouchEvent) => {
    e.stopPropagation();
    isResizing = true;
  };
  $effect(() => {
    void [isDragging, isResizing, dragOffset];
    return untrack(() => {
      const handleMouseMove = (e: MouseEvent) => {
        if (isDragging) {
          viewerState = {
            ...viewerState,
            x: Math.max(0, Math.min(e.clientX - dragOffset.x, window.innerWidth - viewerState.width)),
            y: Math.max(0, Math.min(e.clientY - dragOffset.y, window.innerHeight - viewerState.height)),
          };
        } else if (isResizing && containerRef.current) {
          const rect = containerRef.current.getBoundingClientRect();
          viewerState = {
            ...viewerState,
            width: Math.max(200, Math.min(e.clientX - rect.left, window.innerWidth - viewerState.x - 10)),
            height: Math.max(150, Math.min(e.clientY - rect.top, window.innerHeight - viewerState.y - 10)),
          };
        }
      };
      const handleTouchMove = (e: TouchEvent) => {
        if (!isDragging && !isResizing) return;
        e.preventDefault();
        const touch = e.touches[0];
        if (isDragging) {
          viewerState = {
            ...viewerState,
            x: Math.max(0, Math.min(touch.clientX - dragOffset.x, window.innerWidth - viewerState.width)),
            y: Math.max(0, Math.min(touch.clientY - dragOffset.y, window.innerHeight - viewerState.height)),
          };
        } else if (isResizing && containerRef.current) {
          const rect = containerRef.current.getBoundingClientRect();
          viewerState = {
            ...viewerState,
            width: Math.max(200, Math.min(touch.clientX - rect.left, window.innerWidth - viewerState.x - 10)),
            height: Math.max(
              150,
              Math.min(touch.clientY - rect.top, window.innerHeight - viewerState.y - 10),
            ),
          };
        }
      };
      const handleMouseUp = () => {
        isDragging = false;
        isResizing = false;
      };
      if (isDragging || isResizing) {
        document.addEventListener('mousemove', handleMouseMove);
        document.addEventListener('mouseup', handleMouseUp);
        document.addEventListener('touchmove', handleTouchMove, {
          passive: false,
        });
        document.addEventListener('touchend', handleMouseUp);
        document.addEventListener('touchcancel', handleMouseUp);
        return () => {
          document.removeEventListener('mousemove', handleMouseMove);
          document.removeEventListener('mouseup', handleMouseUp);
          document.removeEventListener('touchmove', handleTouchMove);
          document.removeEventListener('touchend', handleMouseUp);
          document.removeEventListener('touchcancel', handleMouseUp);
        };
      }
    });
  });
  const streamUrl = $derived(cameraSession.streamUrl(15, imageKey));
</script>

<div
  bind:this={containerRef.current}
  class={`${isFullscreen ? 'fixed inset-0 z-[100]' : 'fixed z-40 rounded-lg shadow-2xl border border-bambu-dark-tertiary'} bg-bambu-dark-secondary overflow-hidden`}
  style={inlineStyles(
    isFullscreen
      ? undefined
      : {
          left: viewerState.x,
          top: viewerState.y,
          width: isMinimized ? 200 : viewerState.width,
          height: isMinimized ? 40 : viewerState.height,
          cursor: isDragging ? 'grabbing' : 'default',
        },
  )}
>
  <div
    role="presentation"
    class="flex items-center justify-between px-3 py-2 bg-bambu-dark border-b border-bambu-dark-tertiary cursor-grab active:cursor-grabbing"
    onmousedown={handleMouseDown}
    ontouchstart={handleDragTouchStart}
  >
    <div class="flex items-center gap-2 text-sm text-white truncate">
      <GripVertical class="w-4 h-4 text-bambu-gray flex-shrink-0" />
      <span class="truncate">{printer?.name || printerName}</span>
      {#if printer?.provider === 'moonraker' && cameras.length > 1}<select
          aria-label={$t('printers.camera')}
          value={selectedCameraId ?? ''}
          onmousedown={(event) => event.stopPropagation()}
          onchange={(event) => {
            setSelectedCameraId(Number(event.currentTarget.value));
            streamError = false;
            streamLoading = true;
            imageKey = Date.now();
          }}
          class="max-w-28 rounded bg-bambu-dark-secondary px-1 py-0.5 text-xs text-white"
        >
          {#each cameras as camera (camera.id)}
            <option
              value={camera.id}
              disabled={!camera.enabled ||
                !camera.available ||
                (!camera.supported_live && !camera.snapshot_available)}
            >
              {camera.name}
            </option>
          {/each}
        </select>{/if}
    </div>
    <div class="flex items-center gap-1 no-drag">
      <button
        onclick={() => chamberLightMutation.mutate(!status?.chamber_light)}
        disabled={!status?.connected || chamberLightMutation.isPending || !hasPermission('printers:control')}
        class={`p-1 rounded disabled:opacity-50 ${status?.chamber_light ? 'bg-yellow-500/20 hover:bg-yellow-500/30' : 'hover:bg-bambu-dark-tertiary'}`}
        title={!hasPermission('printers:control')
          ? $t('printers.permission.noControl')
          : $t('camera.chamberLight')}
      >
        <ChamberLight on={status?.chamber_light ?? false} className="w-3.5 h-3.5" />
      </button>
      <button
        onclick={() => (showSkipObjectsModal = true)}
        disabled={!isPrintingWithObjects || !hasPermission('printers:control')}
        class={`p-1 rounded disabled:opacity-50 ${isPrintingWithObjects && hasPermission('printers:control') ? 'hover:bg-bambu-dark-tertiary' : ''}`}
        title={!hasPermission('printers:control')
          ? $t('printers.permission.noControl')
          : !isPrintingWithObjects
            ? $t('printers.skipObjects.onlyWhilePrinting')
            : $t('printers.skipObjects.tooltip')}
      >
        <SkipObjectsIcon className="w-3.5 h-3.5 text-bambu-gray" />
      </button>
      <button
        onclick={refresh}
        disabled={streamLoading || isReconnecting}
        class="p-1 hover:bg-bambu-dark-tertiary rounded disabled:opacity-50"
        title="Refresh stream"
      >
        <RefreshCw class={`w-3.5 h-3.5 text-bambu-gray ${streamLoading ? 'animate-spin' : ''}`} />
      </button>
      <button
        onclick={() => (showDiagnoseModal = true)}
        class="p-1 hover:bg-bambu-dark-tertiary rounded"
        title={$t('camera.diagnose.button')}
      >
        <Stethoscope class="w-3.5 h-3.5 text-bambu-gray" />
      </button>
      <button
        onclick={toggleFullscreen}
        class="p-1 hover:bg-bambu-dark-tertiary rounded"
        title={isFullscreen ? 'Exit fullscreen' : 'Fullscreen'}
      >
        {#if isFullscreen}<Minimize class="w-3.5 h-3.5 text-bambu-gray" />{:else}<Fullscreen
            class="w-3.5 h-3.5 text-bambu-gray"
          />{/if}
      </button>
      <button
        onclick={() => (isMinimized = !isMinimized)}
        class="p-1 hover:bg-bambu-dark-tertiary rounded"
        title={isMinimized ? 'Expand' : 'Minimize'}
      >
        {#if isMinimized}<Maximize2 class="w-3.5 h-3.5 text-bambu-gray" />{:else}<Minimize2
            class="w-3.5 h-3.5 text-bambu-gray"
          />{/if}
      </button>
      <button onclick={onClose} class="p-1 hover:bg-red-500/20 rounded" title="Close">
        <X class="w-3.5 h-3.5 text-bambu-gray hover:text-red-600 dark:hover:text-red-400" />
      </button>
    </div>
  </div>

  {#if !isMinimized}<div
      onmousedown={(event) => {
        if (event.target instanceof HTMLImageElement) handleImageMouseDown(event);
      }}
      role="presentation"
      class={`relative w-full bg-black flex items-center justify-center overflow-hidden ${isFullscreen ? 'h-[calc(100%-40px)]' : 'h-[calc(100%-40px)]'}`}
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
      {#if streamLoading && !isReconnecting}<div
          class="absolute inset-0 flex items-center justify-center bg-black/50 z-10"
        >
          <RefreshCw class="w-6 h-6 text-bambu-gray animate-spin" />
        </div>{/if}
      {#if isReconnecting}<div class="absolute inset-0 flex items-center justify-center bg-black/80 z-10">
          <div class="text-center p-2">
            <WifiOff class="w-6 h-6 text-orange-400 mx-auto mb-2" />
            <p class="text-xs text-bambu-gray">
              Reconnecting in {reconnectCountdown}s...
            </p>
          </div>
        </div>{/if}
      {#if streamError && !isReconnecting}<div
          class="absolute inset-0 flex items-center justify-center bg-black z-10"
        >
          <div class="text-center p-2">
            <AlertTriangle class="w-6 h-6 text-orange-400 mx-auto mb-2" />
            <p class="text-xs text-bambu-gray mb-2">{$t('camera.unavailable')}</p>
            <div class="flex gap-2 justify-center">
              <button
                onclick={refresh}
                class="px-2 py-1 text-xs bg-bambu-green text-white rounded hover:bg-bambu-green/80"
              >
                {$t('camera.retry')}
              </button>
              <button
                onclick={() => (showDiagnoseModal = true)}
                class="px-2 py-1 text-xs bg-bambu-dark border border-bambu-dark-tertiary text-bambu-gray hover:text-white rounded transition-colors"
              >
                {$t('camera.diagnose.button')}
              </button>
            </div>
          </div>
        </div>{/if}
      {#key imageKey}<img
          bind:this={imgRef.current}
          src={streamUrl}
          alt="Camera stream"
          class="max-w-full max-h-full object-contain select-none"
          style={inlineStyles({
            transform: `scale(${zoomLevel}) translate(${panOffset.x / zoomLevel}px, ${panOffset.y / zoomLevel}px) rotate(${printer?.camera_rotation || 0}deg)`,
            ...(printer?.camera_rotation === 90 || printer?.camera_rotation === 270
              ? {
                  maxWidth: '100%',
                  maxHeight: '100%',
                }
              : {}),
            cursor: zoomLevel > 1 ? (isPanning ? 'grabbing' : 'grab') : 'default',
          })}
          onerror={handleStreamError}
          onload={handleStreamLoad}
          draggable={false}
        />{/key}

      <div class="absolute bottom-2 left-2 flex items-center gap-1 bg-black/60 rounded px-1.5 py-1 no-drag">
        <button
          onclick={handleZoomOut}
          disabled={zoomLevel <= 1}
          class="p-1 hover:bg-white/10 rounded disabled:opacity-30"
          title="Zoom out"
        >
          <ZoomOut class="w-3.5 h-3.5 text-white" />
        </button>
        <button
          onclick={resetZoom}
          class="px-1.5 py-0.5 text-xs text-white hover:bg-white/10 rounded min-w-[32px]"
          title="Reset zoom"
        >
          {Math.round(zoomLevel * 100)}%
        </button>
        <button
          onclick={handleZoomIn}
          disabled={zoomLevel >= 4}
          class="p-1 hover:bg-white/10 rounded disabled:opacity-30"
          title="Zoom in"
        >
          <ZoomIn class="w-3.5 h-3.5 text-white" />
        </button>
      </div>

      {#if !isFullscreen}<div
          role="presentation"
          class="absolute bottom-0 right-0 w-6 h-6 cursor-se-resize no-drag hover:bg-white/10 rounded-tl transition-colors"
          onmousedown={handleResizeMouseDown}
          ontouchstart={handleResizeTouchStart}
          title="Drag to resize"
        >
          <svg
            class="w-6 h-6 text-bambu-gray/70 hover:text-bambu-gray"
            viewBox="0 0 24 24"
            fill="currentColor"
          >
            <path
              d="M22 22H20V20H22V22ZM22 18H20V16H22V18ZM18 22H16V20H18V22ZM22 14H20V12H22V14ZM18 18H16V16H18V18ZM14 22H12V20H14V22ZM22 10H20V8H22V10ZM18 14H16V12H18V14ZM14 18H12V16H14V18ZM10 22H8V20H10V22Z"
            />
          </svg>
        </div>{/if}
    </div>{/if}

  <SkipObjectsModal
    {printerId}
    isOpen={showSkipObjectsModal}
    onClose={() => (showSkipObjectsModal = false)}
  />

  {#if showDiagnoseModal}<CameraDiagnoseModal
      {printerId}
      printerName={printer?.name || null}
      onClose={() => (showDiagnoseModal = false)}
    />{/if}
</div>
