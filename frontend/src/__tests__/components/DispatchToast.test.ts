import { describe, it, expect, beforeEach, afterEach, vi } from 'vitest';
import { flushSync, mount, unmount } from 'svelte';
import Toasts from '../../svelte/Toasts.svelte';
import { setAuthToken } from '../../api/client';

function emit(detail: Record<string, unknown>) {
  window.dispatchEvent(new CustomEvent('bambuddy:dispatch-toast', { detail }));
  flushSync();
}

const element = (id: string) => document.querySelector<HTMLElement>(`[data-testid="${id}"]`);

describe('Dispatch toast', () => {
  beforeEach(() => {
    vi.useFakeTimers();
    const component = mount(Toasts, { target: document.body });
    flushSync();
    return () => unmount(component);
  });

  afterEach(() => {
    setAuthToken(null);
    vi.useRealTimers();
  });

  it('clears ongoing dispatch progress when the session changes', () => {
    emit({ type: 'queue_item_uploading', queue_item_id: 1, file_name: 'private.3mf' });
    expect(document.body).toHaveTextContent('private.3mf');
    setAuthToken('another-session');
    emit({ type: 'queue_item_upload_progress', queue_item_id: 1, pct: 60 });
    expect(element('dispatch-toast-wrapper')).toBeNull();
  });

  it('does NOT render on a stray progress event before any uploading event', () => {
    emit({ type: 'queue_item_upload_progress', queue_item_id: 99, bytes_transferred: 1, total_bytes: 100, pct: 1 });
    emit({ type: 'queue_item_acked', queue_item_id: 99 });
    expect(element('dispatch-toast-wrapper')).toBeNull();
  });

  it('materializes on uploading; status chip stays PROCESSING through upload', () => {

    emit({
      type: 'queue_item_uploading',
      queue_item_id: 42,
      printer_id: 1,
      printer_name: 'H2D-1',
      file_name: 'cube.3mf',
      total_bytes: 10 * 1024 * 1024,
    });
    expect(element('dispatch-toast-wrapper')).toBeInTheDocument();
    expect(document.body).toHaveTextContent('cube.3mf');
    expect(document.body).toHaveTextContent('H2D-1');
    expect(element('dispatch-toast-status-42')).toHaveTextContent(/processing/i);

    emit({ type: 'queue_item_upload_progress', queue_item_id: 42, bytes_transferred: 5 * 1024 * 1024, total_bytes: 10 * 1024 * 1024, pct: 50.0 });
    expect(document.body).toHaveTextContent(/50\.0%/);
    expect(element('dispatch-toast-status-42')).toHaveTextContent(/processing/i);
  });

  it('keeps 100% bytes uploading until the provider explicitly reports awaiting printer', () => {
    emit({
      type: 'queue_item_uploading',
      queue_item_id: 42,
      printer_id: 1,
      printer_name: 'H2D-1',
      file_name: 'cube.3mf',
      total_bytes: 100,
    });
    emit({ type: 'queue_item_upload_progress', queue_item_id: 42, bytes_transferred: 100, total_bytes: 100, pct: 100 });

    expect(element('dispatch-toast-status-42')).toHaveTextContent(/processing/i);
    expect(document.body).not.toHaveTextContent(/awaiting/i);
    emit({ type: 'queue_item_dispatch_stage', queue_item_id: 42, printer_id: 1, printer_name: 'H2D-1', file_name: 'cube.3mf', stage: 'awaiting_printer' });
    expect(document.body).toHaveTextContent(/awaiting/i);
    emit({ type: 'queue_item_upload_progress', queue_item_id: 42, bytes_transferred: 10, total_bytes: 100, pct: 10 });
    expect(document.body).toHaveTextContent(/awaiting/i);
  });

  it('acked flips chip to COMPLETED and wrapper auto-dismisses', () => {
    emit({
      type: 'queue_item_uploading',
      queue_item_id: 42,
      printer_id: 1,
      printer_name: 'H2D-1',
      file_name: 'cube.3mf',
      total_bytes: 100,
    });
    emit({ type: 'queue_item_acked', queue_item_id: 42 });
    expect(element('dispatch-toast-status-42')).toHaveTextContent(/completed/i);

    vi.advanceTimersByTime(3501);
    flushSync();
    expect(element('dispatch-toast-wrapper')).toBeNull();
  });

  it('two concurrent jobs render as rows inside ONE wrapper', () => {

    emit({ type: 'queue_item_uploading', queue_item_id: 1, printer_id: 1, printer_name: 'H2D-1', file_name: 'a.3mf', total_bytes: 1000 });
    emit({ type: 'queue_item_uploading', queue_item_id: 2, printer_id: 2, printer_name: 'H2D-2', file_name: 'b.3mf', total_bytes: 2000 });

    expect(document.querySelectorAll('[data-testid="dispatch-toast-wrapper"]')).toHaveLength(1);
    expect(element('dispatch-toast-job-1')).toBeInTheDocument();
    expect(element('dispatch-toast-job-2')).toBeInTheDocument();
  });

  it('failed shows red bar + reason; wrapper auto-dismisses', () => {
    emit({ type: 'queue_item_uploading', queue_item_id: 7, printer_id: 1, printer_name: 'H2D-1', file_name: 'job.3mf', total_bytes: 100 });
    emit({ type: 'queue_item_failed', queue_item_id: 7, reason: 'upload_failed' });
    expect(element('dispatch-toast-status-7')).toHaveTextContent(/failed/i);

    vi.advanceTimersByTime(3501);
    flushSync();
    expect(element('dispatch-toast-wrapper')).toBeNull();
  });

  it('collapse hides job rows but keeps the header visible', () => {
    emit({ type: 'queue_item_uploading', queue_item_id: 1, printer_id: 1, printer_name: 'H2D-1', file_name: 'a.3mf', total_bytes: 1000 });
    expect(element('dispatch-toast-job-1')).toBeInTheDocument();
    element('dispatch-toast-collapse')!.click();
    flushSync();
    expect(element('dispatch-toast-job-1')).toBeNull();
    expect(element('dispatch-toast-wrapper')).toBeInTheDocument();
  });

  it('dismiss button hides the wrapper immediately', () => {
    emit({ type: 'queue_item_uploading', queue_item_id: 1, printer_id: 1, printer_name: 'H2D-1', file_name: 'a.3mf', total_bytes: 1000 });
    element('dispatch-toast-dismiss')!.click();
    flushSync();
    expect(element('dispatch-toast-wrapper')).toBeNull();
  });
});
