import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { api, ApiError } from '../../api/client';
import { queryKeys } from '../../api/queryKeys';
import { connectFleet, queryClient } from '../../svelte/pages/fleet/live.svelte';
import { listenToasts, toasts } from '../../svelte/toast.svelte';

const sockets: Socket[] = [];
class Socket {
  url: URL;
  onmessage?: (event: MessageEvent) => void;
  onclose?: (event: CloseEvent) => void;
  constructor(url: URL) {
    this.url = url;
    sockets.push(this);
  }
  receive(message: object | string) {
    this.onmessage?.(new MessageEvent('message', {
      data: typeof message === 'string' ? message : JSON.stringify(message),
    }));
  }
  close(code = 1000) {
    this.onclose?.(new CloseEvent('close', { code }));
  }
}

let disconnect: (() => void) | undefined;

beforeEach(() => {
  vi.useFakeTimers();
  vi.stubGlobal('WebSocket', Socket);
  vi.spyOn(api, 'getWebSocketToken').mockResolvedValue({ token: 'socket-session' });
  return listenToasts();
});

afterEach(() => {
  disconnect?.();
  disconnect = undefined;
  sockets.length = 0;
  queryClient.clear();
  vi.useRealTimers();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

async function connected() {
  disconnect = connectFleet();
  await vi.advanceTimersByTimeAsync(0);
  expect(sockets).toHaveLength(1);
  expect(sockets[0].url.href).toBe('ws://localhost:3000/api/v1/ws?token=socket-session');
  return sockets[0];
}

it('merges partial status frames into the REST cache and keeps the last known Wi-Fi reading', async () => {
  const ws = await connected();
  const key = queryKeys.printerStatus(42);
  queryClient.setQueryData(key, { name: 'Desk', wifi_signal: -52 });
  ws.receive('not JSON');
  ws.receive({ type: 'printer_status', printer_id: 42, data: { state: 'RUNNING', progress: 10 } });
  ws.receive({ type: 'printer_status', printer_id: 42, data: { wifi_signal: null, progress: 20 } });
  await vi.advanceTimersByTimeAsync(100);
  expect(queryClient.getQueryData(key)).toEqual({ name: 'Desk', wifi_signal: -52, state: 'RUNNING', progress: 20 });
});

it('updates uploading jobs immediately without reviving a job already waiting for confirmation', async () => {
  const ws = await connected();
  queryClient.setQueryData(['queue'], [
    { id: 7, status: 'pending', dispatch_progress: { stage: 'uploading' } },
    { id: 8, status: 'printing', dispatch_progress: { stage: 'awaiting_printer' } },
  ]);
  ws.receive({ type: 'queue_item_uploading', queue_item_id: 7, file_name: 'cube.3mf' });
  for (const id of [7, 8]) {
    ws.receive({ type: 'queue_item_upload_progress', queue_item_id: id, bytes_transferred: 50, total_bytes: 100, pct: 50 });
  }
  expect(queryClient.getQueryData(['queue'])).toEqual([
    { id: 7, status: 'pending', dispatch_progress: { stage: 'uploading', bytes_transferred: 50, total_bytes: 100 } },
    { id: 8, status: 'printing', dispatch_progress: { stage: 'awaiting_printer' } },
  ]);
  expect(toasts[0].dispatchData?.jobs).toMatchObject([{ jobId: 7, uploadProgressPct: 50 }]);
});

it.each([
  ['print_complete', ['archives', 'archiveStats']],
  ['archive_created', ['archives', 'archiveStats']],
  ['archive_updated', ['archives']],
  ['inventory_changed', ['inventory-spools', 'spoolman-inventory-spools', 'inventory-locations']],
] as const)('invalidates affected queries on %s', async (type, keys) => {
  const ws = await connected();
  for (const key of keys) queryClient.setQueryData([key], ['cached']);
  ws.receive({ type });
  await vi.advanceTimersByTimeAsync(5000);
  for (const key of keys) expect(queryClient.getQueryState([key])?.isInvalidated).toBe(true);
});

it('reconnects on temporary failure but stops after an authorization close', async () => {
  const ws = await connected();
  ws.close(1006);
  await vi.advanceTimersByTimeAsync(3000);
  expect(sockets).toHaveLength(2);
  sockets[1].close(4401);
  await vi.advanceTimersByTimeAsync(10_000);
  expect(sockets).toHaveLength(2);
});

it('stays disconnected after a forbidden token request', async () => {
  vi.mocked(api.getWebSocketToken).mockRejectedValue(new ApiError('Forbidden', 403));
  disconnect = connectFleet();
  await vi.advanceTimersByTimeAsync(10_000);
  expect(api.getWebSocketToken).toHaveBeenCalledOnce();
  expect(sockets).toHaveLength(0);
});

it('discards queued updates and ignores late messages after disconnecting', async () => {
  const ws = await connected();
  ws.receive({ type: 'printer_status', printer_id: 42, data: { state: 'IDLE' } });
  disconnect?.();
  ws.receive({ type: 'queue_item_uploading', queue_item_id: 1, file_name: 'old.3mf' });
  await vi.advanceTimersByTimeAsync(10_000);
  expect(queryClient.getQueryData(queryKeys.printerStatus(42))).toBeUndefined();
  expect(toasts).toHaveLength(0);
  expect(sockets).toHaveLength(1);
});
