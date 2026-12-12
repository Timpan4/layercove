import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { api, setAuthToken, type SliceJobState } from '../../api/client';
import { sliceAlerts, useSliceJobTracker } from '../../svelte/pages/dispatch/sliceJobTracker.svelte';
import { listenToasts, toasts } from '../../svelte/toast.svelte';

function job(status: SliceJobState['status'], fields: Partial<SliceJobState> = {}): SliceJobState {
  return {
    job_id: 7, kind: 'archive', source_id: 1, source_name: 'part.3mf', status,
    schema_hash: null, request_fingerprint: null, created_at: '', started_at: null,
    completed_at: null, progress: null, provenance: null, ...fields,
  };
}

describe('background slicing', () => {
  beforeEach(() => {
    vi.useFakeTimers();
    setAuthToken('first-session');
    return listenToasts();
  });

  afterEach(() => {
    setAuthToken(null);
    vi.restoreAllMocks();
    vi.useRealTimers();
  });

  it('clears alerts, finished results, pending polls and progress on a session change', async () => {
    vi.spyOn(api, 'getSliceJob').mockImplementation(async id =>
      id === 7 ? job('failed', { error_detail: 'No preset' }) : job('running', { job_id: id }));
    const tracker = useSliceJobTracker();
    tracker.trackJob(7, 'archive', 'broken.3mf');
    tracker.trackJob(8, 'libraryFile', 'private.3mf');
    await vi.advanceTimersByTimeAsync(2000);
    expect(sliceAlerts).toEqual([{ name: 'broken.3mf', detail: 'No preset', warning: false }]);
    expect(tracker.jobStates[7].status).toBe('failed');
    expect(tracker.jobStates[8].status).toBe('running');
    expect(toasts[0].message).toContain('private.3mf');

    setAuthToken('second-session');
    await vi.advanceTimersByTimeAsync(0); // Flush jsdom's queued storage event.
    expect(tracker.activeJobs).toHaveLength(0);
    expect(tracker.jobStates).toEqual({});
    expect(sliceAlerts).toHaveLength(0);
    expect(toasts).toHaveLength(0);
    expect(vi.getTimerCount()).toBe(0);
  });

  it('ignores a late poll even when the new session reuses the same job ID', async () => {
    const pending = Promise.withResolvers<SliceJobState>();
    vi.spyOn(api, 'getSliceJob').mockReturnValueOnce(pending.promise).mockResolvedValue(job('running'));
    const first = useSliceJobTracker();
    first.trackJob(7, 'archive', 'old.3mf');
    await vi.advanceTimersByTimeAsync(1500);
    setAuthToken('second-session');
    const next = useSliceJobTracker();
    next.trackJob(7, 'archive', 'new.3mf');
    pending.resolve(job('failed', { error_detail: 'Private error' }));
    await vi.advanceTimersByTimeAsync(2000);
    expect(sliceAlerts).toEqual([]);
    expect(next.jobStates[7].status).toBe('running');
    expect(next.activeJobs).toHaveLength(1);
    expect(toasts).toHaveLength(1);
    expect(toasts[0].message).toContain('new.3mf');
  });

  it('does not resume tracking when an enqueue resolves after logout', async () => {
    const first = useSliceJobTracker();
    setAuthToken(null);
    first.trackJob(7, 'archive', 'old.3mf');
    await vi.advanceTimersByTimeAsync(0);
    expect(first.activeJobs).toEqual([]);
    expect(toasts).toEqual([]);
    expect(vi.getTimerCount()).toBe(0);
  });

  it.each([false, true])('shows stage, elapsed time and completion with multi-plate=%s', async multi => {
    const progress = {
      stage: 'Slicing', total_percent: 36.6, plate_percent: 80, plate_count: 1, plate_index: 1, updated_at: 0,
      ...(multi ? { multi_plate_index: 2, multi_plate_count: 5 } : {}),
    };
    vi.spyOn(api, 'getSliceJob').mockResolvedValueOnce(job('running', { progress }))
      .mockResolvedValue(job('completed', { result: {
        archive_id: 1, name: 'part.3mf', print_time_seconds: 1, filament_used_g: 1, filament_used_mm: 100,
        used_embedded_settings: true, embedded_settings_mismatch: multi,
      } }));
    const tracker = useSliceJobTracker();
    tracker.trackJob(7, 'archive', 'test%20part.3mf');
    expect(toasts[0].message).toBe('Queued: test part.3mf — 0s');
    await vi.advanceTimersByTimeAsync(2000);
    expect(toasts[0].message).toBe((multi ? 'Plate 2 of 5 • ' : '') + 'test part.3mf — Slicing (37%) — 2s');
    await vi.advanceTimersByTimeAsync(1000);
    expect(tracker.activeJobs).toHaveLength(0);
    expect(toasts).toMatchObject([{ type: 'success', message: 'Sliced test part.3mf' }]);
    expect(sliceAlerts).toHaveLength(multi ? 1 : 0);
    if (multi) expect(sliceAlerts[0].warning).toBe(true);
    await vi.advanceTimersByTimeAsync(3000);
    expect(toasts).toHaveLength(0);
    expect(vi.getTimerCount()).toBe(0);
  });

  it('keeps elapsed time through a temporary error and stops when the job disappears', async () => {
    vi.spyOn(api, 'getSliceJob').mockResolvedValueOnce(job('running'))
      .mockRejectedValueOnce(new Error('offline')).mockRejectedValue({ status: 404 });
    const tracker = useSliceJobTracker();
    tracker.trackJob(7, 'archive', 'part.3mf');
    await vi.advanceTimersByTimeAsync(4000);
    expect(toasts[0].message).toBe('Slicing part.3mf — 4s');
    await vi.advanceTimersByTimeAsync(500);
    expect(toasts).toHaveLength(0);
    expect(tracker.activeJobs).toHaveLength(0);
    expect(tracker.jobStates[7]).toBeUndefined();
    expect(vi.getTimerCount()).toBe(0);
  });
});
