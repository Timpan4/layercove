import { get } from 'svelte/store';
import { createSubscriber } from 'svelte/reactivity';
import {
  api,
  ApiError,
  getAuthSessionGeneration,
  getAuthToken,
  getMediaToken,
  getStreamToken,
  isMediaUrl,
  setMediaToken,
  setStreamToken,
  subscribeAuthSession,
  subscribeMediaToken,
  withMediaToken,
  type PrintQueueItem,
} from '../../../api/client';
import { reducePrinterStatus } from '../../../api/printerData';
import { queryKeys } from '../../../api/queryKeys';
import { inventoryLocationsQueryKey } from '../../../utils/inventoryQueries';
import { auth, hasPermission } from '../../auth.svelte';
import { t } from '../../i18n';
import { showToast } from '../../toast.svelte';
import { createQuery, queryClient } from './queries.svelte';
export { queryClient };

export function printerStatus(id: () => number) {
  return createQuery(() => {
    const printerId = id();
    return {
      queryKey: queryKeys.printerStatus(printerId),
      queryFn: () => api.getPrinterStatus(printerId),
      enabled: printerId > 0,
      refetchInterval: 30_000,
    };
  });
}

const watchSession = createSubscriber(subscribeAuthSession);
const watchMedia = createSubscriber(subscribeMediaToken);
export function currentMediaToken() {
  watchMedia();
  return getMediaToken();
}

export const camera = {
  get token() {
    return token ?? getStreamToken();
  },
  get waitingForToken() {
    return auth.loading || ((auth.authEnabled || getAuthToken() !== null) && !camera.token);
  },
  withToken(url: string) {
    return camera.token
      ? url + (url.includes('?') ? '&' : '?') + 'token=' + encodeURIComponent(camera.token)
      : url;
  },
};
let token = $state<string | null>(null);
const refreshInterval = 50 * 60_000;

function refreshReferenceThumbnails(token: string) {
  const tokenParam = `token=${encodeURIComponent(token)}`;
  document
    .querySelectorAll<HTMLImageElement | HTMLVideoElement>('img[src*="/api/v1/"], video[src*="/api/v1/"]')
    .forEach((el) => {
      const src = el.getAttribute('src') || '';
      if (
        !/^\/api\/v1\/printers\/\d+\/camera\/plate-detection\/references\/\d+\/thumbnail(?:[?]|$)/.test(
          src,
        ) ||
        src.includes(tokenParam)
      )
        return;
      const withoutToken = src.replace(/([?&])token=[^&]*(&|$)/, (_match, separator, next) =>
        next === '&' ? separator : '',
      );
      el.src = `${withoutToken}${withoutToken.includes('?') ? '&' : '?'}${tokenParam}`;
    });
}

export function syncMediaTokens() {
  const generation = $derived.by(() => {
    watchSession();
    return getAuthSessionGeneration();
  });
  $effect(() => {
    queryClient.mount();
    return () => queryClient.unmount();
  });
  $effect(() => {
    void generation;
    return () => queryClient.clear();
  });
  const stream = createQuery(() => ({
    queryKey: ['camera-stream-token', auth.user?.id ?? null, generation],
    queryFn: () => api.getCameraStreamToken(),
    enabled: !auth.loading && (!auth.authEnabled || (auth.user !== null && hasPermission('camera:view'))),
    staleTime: refreshInterval,
    refetchInterval: refreshInterval,
  }));
  const media = createQuery(() => ({
    queryKey: ['media-token', auth.user?.id ?? null, generation],
    queryFn: () => api.getMediaToken(),
    enabled: !auth.loading && auth.authEnabled && auth.user !== null && getAuthToken() !== null,
    staleTime: refreshInterval,
    refetchInterval: refreshInterval,
  }));
  $effect(() => {
    const credential = stream.data?.token ?? null;
    token = credential;
    setStreamToken(credential);
    if (credential) refreshReferenceThumbnails(credential);
    return () => {
      token = null;
      setStreamToken(null);
    };
  });
  $effect(() => {
    const credential = media.data?.token ?? null;
    setMediaToken(credential);
    if (credential) {
      document
        .querySelectorAll<HTMLImageElement | HTMLVideoElement>(
          'img[src], video[src]:not([data-manages-media-credential])',
        )
        .forEach((el) => {
          const src = el.getAttribute('src');
          if (
            !src ||
            (el instanceof HTMLVideoElement && !el.error && el.readyState >= HTMLMediaElement.HAVE_METADATA)
          )
            return;
          const authorized = withMediaToken(src);
          if (authorized !== src) el.setAttribute('src', authorized);
        });
    }
    return () => setMediaToken(null);
  });
  $effect(() => {
    if (!auth.authEnabled) return;
    let refreshing = false;
    let timer: number | undefined;
    function handleError(event: Event) {
      const el = event.target;
      if (!(el instanceof HTMLImageElement || el instanceof HTMLVideoElement)) return;
      if (
        refreshing ||
        isMediaUrl(el.src) ||
        !token ||
        !el.src.includes('token=' + encodeURIComponent(token))
      )
        return;
      event.stopPropagation();
      refreshing = true;
      setStreamToken(null);
      void queryClient.invalidateQueries({ queryKey: ['camera-stream-token'] });
      timer = window.setTimeout(() => {
        refreshing = false;
      }, 5000);
    }
    document.addEventListener('error', handleError, true);
    return () => {
      document.removeEventListener('error', handleError, true);
      clearTimeout(timer);
    };
  });
}

interface WebSocketMessage {
  type: string;
  message?: string;
  queue_item_id?: number;
  bytes_transferred?: number;
  total_bytes?: number;
  printer_id?: number;
  data?: Record<string, unknown>;
  status?: Record<string, unknown>;
  printer_name?: string;
  missing_slots?: Array<{ slot?: string }>;
  // Slicer Pipeline run events (#1425 PR C). ``run`` carries the full
  // PipelineRunResponse payload — typed loosely here so the WebSocket hook
  // doesn't pull the full client.ts types in.
  run?: { pipeline_id?: number | null };
}

function isMessage(value: unknown): value is WebSocketMessage {
  if (!value || typeof value !== 'object' || !('type' in value) || typeof value.type !== 'string')
    return false;
  if ('printer_id' in value && value.printer_id != null && typeof value.printer_id !== 'number') return false;
  if ('data' in value && value.data != null && (typeof value.data !== 'object' || Array.isArray(value.data)))
    return false;
  if (
    value.type === 'printer_status' &&
    'status' in value &&
    value.status != null &&
    (typeof value.status !== 'object' || Array.isArray(value.status))
  )
    return false;
  return true;
}

export function connectFleet(overlayPrinterId?: number) {
  let socket: WebSocket | undefined;
  let disposed = false;
  let ping: number | undefined;
  let reconnect: number | undefined;
  let flush: number | undefined;
  let invalidate: number | undefined;
  const warnings = new Map<number, string>();
  const pending = new Map<number, Record<string, unknown>>();
  const keys = new Set<string>();

  function throttledPrinterStatusUpdate(printerId: number, data: Record<string, unknown>) {
    pending.set(printerId, reducePrinterStatus(pending.get(printerId), data));
    if (flush !== undefined) return;
    flush = window.setTimeout(() => {
      flush = undefined;
      for (const [id, update] of pending) {
        queryClient.setQueryData(queryKeys.printerStatus(id), (old: Record<string, unknown> | undefined) =>
          reducePrinterStatus(old, update),
        );
      }
      pending.clear();
    }, 100);
  }

  function debouncedInvalidate(key: string) {
    keys.add(key);
    if (invalidate !== undefined) return;
    function next() {
      const first = keys.values().next();
      if (first.done) {
        invalidate = undefined;
        return;
      }
      keys.delete(first.value);
      void queryClient.invalidateQueries({ queryKey: [first.value] });
      invalidate = window.setTimeout(next, 500);
    }
    invalidate = window.setTimeout(next, 3000);
  }

  function handleMessage(message: WebSocketMessage) {
    if (overlayPrinterId !== undefined) {
      // Standalone overlays only receive status for their selected printer.
      // Older senders used "status" for a full snapshot instead of "data".
      const patch = message.data ?? message.status;
      if (message.type === 'printer_status' && message.printer_id === overlayPrinterId && patch) {
        throttledPrinterStatusUpdate(overlayPrinterId, patch);
      }
      return;
    }
    window.dispatchEvent(new CustomEvent('layercove:ws', { detail: message }));
    switch (message.type) {
      case 'printer_status':
        if (message.printer_id !== undefined && message.data) {
          throttledPrinterStatusUpdate(message.printer_id, message.data);
        }
        break;

      case 'print_start':
        // Refetch printer status immediately when print starts to get printable_objects_count
        if (message.printer_id !== undefined) {
          queryClient.invalidateQueries({ queryKey: queryKeys.printerStatus(message.printer_id) });
        }
        break;

      case 'missing_spool_assignment': {
        if (message.printer_id === undefined || !Array.isArray(message.missing_slots)) {
          break;
        }

        const missingSlotLabels = message.missing_slots
          .map((slot) => (slot && typeof slot.slot === 'string' ? slot.slot : 'Unknown'))
          .filter((slot) => slot.length > 0);

        if (missingSlotLabels.length === 0) {
          warnings.delete(message.printer_id);
          break;
        }

        const signature = missingSlotLabels.join('|');
        if (warnings.get(message.printer_id) === signature) {
          break;
        }
        warnings.set(message.printer_id, signature);

        const printerName = message.printer_name || `Printer ${message.printer_id}`;
        const toastMsg = get(t)('printers.toast.missingSpoolAssignment', {
          printer: printerName,
          slots: missingSlotLabels.join(', '),
        });
        showToast(toastMsg, 'warning');
        break;
      }

      case 'print_complete':
        // Don't invalidate printerStatus here - it causes re-render cascade and browser freeze
        // The printer_status websocket messages will naturally update the status
        debouncedInvalidate('archives');
        debouncedInvalidate(queryKeys.archiveStats()[0]);
        break;

      case 'archive_created':
        debouncedInvalidate('archives');
        debouncedInvalidate(queryKeys.archiveStats()[0]);
        break;

      case 'archive_updated':
        debouncedInvalidate('archives');
        break;

      case 'pong':
        // Keepalive response, ignore
        break;

      case 'plate_not_empty':
        // Plate detection found objects - print was paused
        // Dispatch event for toast notification
        window.dispatchEvent(
          new CustomEvent('plate-not-empty', {
            detail: {
              printer_id: message.printer_id,
              printer_name: message.printer_name,
              message: message.message,
            },
          }),
        );
        break;

      case 'inventory_changed':
        // Spool created/updated/deleted/archived/restored - refresh inventory across all tabs
        debouncedInvalidate('inventory-spools');
        debouncedInvalidate('spoolman-inventory-spools');
        debouncedInvalidate(inventoryLocationsQueryKey[0]);
        break;

      case 'spool_assignment_changed':
        // Spool assigned/unassigned - refresh assignment data across all tabs
        debouncedInvalidate('spool-assignments');
        debouncedInvalidate('slotPresets');
        break;

      case 'spool_auto_assigned':
        // RFID tag matched - refresh inventory and assignment data
        debouncedInvalidate('inventory-spools');
        debouncedInvalidate('spool-assignments');
        break;

      case 'spool_usage_logged':
        // Filament consumption recorded - refresh spool data
        debouncedInvalidate('inventory-spools');
        break;

      case 'unknown_tag': {
        // Unknown RFID tag detected — dispatch event for UI. The backend
        // ships the slot's current tray data alongside the event so
        // consumers don't have to look it up from the (frequently stale)
        // cached printerStatus query.
        window.dispatchEvent(new CustomEvent('unknown-tag', { detail: message }));
        break;
      }

      case 'spoolbuddy_weight':
        window.dispatchEvent(new CustomEvent('spoolbuddy-weight', { detail: message }));
        break;

      case 'spoolbuddy_tag_matched':
        window.dispatchEvent(new CustomEvent('spoolbuddy-tag-matched', { detail: message }));
        debouncedInvalidate('inventory-spools');
        break;

      case 'spoolbuddy_unknown_tag':
        window.dispatchEvent(new CustomEvent('spoolbuddy-unknown-tag', { detail: message }));
        break;

      case 'spoolbuddy_tag_removed':
        window.dispatchEvent(new CustomEvent('spoolbuddy-tag-removed', { detail: message }));
        break;

      case 'spoolbuddy_tag_written':
        window.dispatchEvent(new CustomEvent('spoolbuddy-tag-written', { detail: message }));
        debouncedInvalidate('inventory-spools');
        break;

      case 'spoolbuddy_tag_link_failed':
      case 'spoolbuddy_tag_write_failed':
        window.dispatchEvent(new CustomEvent('spoolbuddy-tag-write-failed', { detail: message }));
        break;

      case 'spoolbuddy_online':
        window.dispatchEvent(new CustomEvent('spoolbuddy-online', { detail: message }));
        debouncedInvalidate('spoolbuddy-devices');
        debouncedInvalidate('spoolbuddy-update-check');
        break;

      case 'spoolbuddy_offline':
        window.dispatchEvent(new CustomEvent('spoolbuddy-offline', { detail: message }));
        debouncedInvalidate('spoolbuddy-devices');
        break;

      case 'spoolbuddy_update':
        debouncedInvalidate('spoolbuddy-devices');
        debouncedInvalidate('spoolbuddy-update-check');
        break;

      // Dispatch toast lifecycle (#1625 follow-up — restored the upload
      // progress UI that the scheduler unification removed). Four backend
      // event types collapse to one frontend channel. No
      // `queue_item_queued` (the toast must wait for the upload to
      // actually start) and no `queue_item_dispatched` (the legacy
      // background-dispatch flow kept status='processing' from upload
      // start until printer ack — the "Awaiting printer…" subtitle is
      // derived from upload_progress_pct >= 99.9, not from a separate
      // event).
      case 'queue_item_dispatch_stage':
      case 'queue_item_uploading':
      case 'queue_item_upload_progress':
      case 'queue_item_acked':
      case 'queue_item_failed':
        window.dispatchEvent(new CustomEvent('bambuddy:dispatch-toast', { detail: message }));
        if (
          message.type === 'queue_item_upload_progress' &&
          typeof message.bytes_transferred === 'number' &&
          Number.isFinite(message.bytes_transferred) &&
          typeof message.total_bytes === 'number' &&
          Number.isFinite(message.total_bytes) &&
          message.total_bytes > 0
        ) {
          const total = message.total_bytes;
          const transferred = Math.max(0, Math.min(message.bytes_transferred, total));
          queryClient.setQueriesData<PrintQueueItem[]>({ queryKey: ['queue'] }, (items) =>
            Array.isArray(items)
              ? items.map((item) =>
                  item.id === message.queue_item_id &&
                  (item.status === 'pending' || item.status === 'printing') &&
                  item.dispatch_progress?.stage === 'uploading'
                    ? {
                        ...item,
                        dispatch_progress: {
                          ...item.dispatch_progress,
                          bytes_transferred: transferred,
                          total_bytes: total,
                        },
                      }
                    : item,
                )
              : items,
          );
        }
        if (message.type !== 'queue_item_upload_progress') {
          queryClient.invalidateQueries({ queryKey: ['queue'] });
        }
        break;
      // Slicer Pipeline runs (#1425 PR C). State transitions on the run
      // refresh both the dashboard list AND the per-pipeline "Last run"
      // chip in Settings → Pipelines.
      case 'pipeline_run_updated':
        queryClient.invalidateQueries({ queryKey: ['pipeline-runs-all'] });
        if (message.run?.pipeline_id) {
          queryClient.invalidateQueries({ queryKey: ['pipeline-runs', message.run.pipeline_id] });
        }
        break;
    }
  }

  async function connect() {
    let credential: string | undefined;
    try {
      credential = (await api.getWebSocketToken()).token;
    } catch (error) {
      // Permission failures are terminal. REST polling remains available.
      if (error instanceof ApiError && (error.status === 401 || error.status === 403)) return;
    }
    if (disposed) return;
    const url = new URL('/api/v1/ws', location.href);
    url.protocol = location.protocol === 'https:' ? 'wss:' : 'ws:';
    if (credential) url.searchParams.set('token', credential);
    const ws = new WebSocket(url);
    socket = ws;
    ws.onopen = () => {
      if (disposed) return;
      ping = window.setInterval(() => {
        if (ws.readyState === WebSocket.OPEN) ws.send(JSON.stringify({ type: 'ping' }));
      }, 30_000);
    };
    ws.onmessage = (event) => {
      if (disposed || typeof event.data !== 'string') return;
      let message: unknown;
      try {
        message = JSON.parse(event.data);
      } catch {
        return;
      }
      if (isMessage(message)) handleMessage(message);
    };
    ws.onerror = () => ws.close();
    ws.onclose = (event) => {
      clearInterval(ping);
      if (!disposed && overlayPrinterId === undefined && event.code !== 4401) {
        reconnect = window.setTimeout(() => {
          void connect();
        }, 3000);
      }
    };
  }
  void connect();
  return () => {
    disposed = true;
    clearTimeout(reconnect);
    clearTimeout(invalidate);
    clearTimeout(flush);
    clearInterval(ping);
    socket?.close();
  };
}
