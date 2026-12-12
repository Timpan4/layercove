import { api, getAuthSessionGeneration, subscribeAuthSession, type SliceJobState } from '../../../api/client';
import i18n from '../../../i18n';
import { dismissToast, showPersistentToast, showToast } from '../../toast.svelte';
import type { TrackedJob } from './types';

const activeJobs = $state<(TrackedJob & { stop: () => void })[]>([]);
export const jobStates = $state<Record<number, SliceJobState>>({});
export const sliceAlerts = $state<{ name: string; detail: string; warning: boolean }[]>([]);

// Keep tracking through route changes, but never into a new user's session.
function clearJobs() {
  for (const job of activeJobs) job.stop();
  activeJobs.length = 0;
  sliceAlerts.length = 0;
  for (const key of Object.keys(jobStates)) delete jobStates[Number(key)];
}
const unsubscribe = subscribeAuthSession(clearJobs);
import.meta.hot?.dispose(() => {
  unsubscribe();
  clearJobs();
});

function elapsed(start: number) {
  const seconds = Math.max(0, Math.floor((Date.now() - start) / 1000));
  const minutes = Math.floor(seconds / 60);
  if (!minutes) return `${seconds}s`;
  if (minutes < 60) return `${minutes}m ${seconds % 60}s`;
  return `${Math.floor(minutes / 60)}h ${minutes % 60}m`;
}

function filename(name: string) {
  try {
    return decodeURIComponent(name);
  } catch {
    return name;
  }
}

// Owned by the application, so closing the source modal or navigating keeps
// progress alive. A job schedules its next poll only after its last one settles.
function trackJob(id: number, kind: TrackedJob['kind'], sourceName: string) {
  if (activeJobs.some(job => job.id === id)) return;
  activeJobs.push({ id, kind, sourceName, stop });
  const toastId = `slice-job-${id}`;
  const start = Date.now();
  const name = filename(sourceName);
  let progress: SliceJobState['progress'];
  function tick() {
    const running = jobStates[id]?.status === 'running';
    const values = { name, elapsed: elapsed(start) };
    let message = i18n.t(running ? 'slice.runningToast' : 'slice.queuedToast', values);
    if (running && progress?.stage && progress.total_percent > 0) {
      const { multi_plate_index: plateIndex, multi_plate_count: plateCount } = progress;
      message = i18n.t(
        typeof plateIndex === 'number' && plateCount && plateCount > 1
          ? 'slice.runningWithProgressMultiPlate' : 'slice.runningWithProgress',
        { ...values, plateIndex, plateCount, stage: progress.stage, percent: Math.min(100, Math.round(progress.total_percent)) }
      );
    }
    showPersistentToast(toastId, message, 'loading');
  }
  tick();
  const timer = setInterval(tick, 1000);
  let stopped = false;
  let nextPoll = setTimeout(poll, 1500);

  function stop() {
    stopped = true;
    clearTimeout(nextPoll);
    clearInterval(timer);
    dismissToast(toastId);
  }

  function finish(state?: SliceJobState) {
    stop();
    activeJobs.splice(activeJobs.findIndex(job => job.id === id), 1);
    if (!state) {
      delete jobStates[id];
      return;
    }
    if (state.status === 'completed') {
      if (state.result?.embedded_settings_mismatch) {
        sliceAlerts.push({ name, detail: i18n.t('slice.embeddedSettingsMismatch'), warning: true });
      }
      showToast(i18n.t('slice.completedToast', { name }), 'success');
    } else if (state.status === 'failed') {
      sliceAlerts.push({ name, detail: state.error_detail || i18n.t('slice.failed'), warning: false });
    }
    window.dispatchEvent(new CustomEvent('layercove:slice-finished', { detail: { id, kind, state } }));
  }

  async function poll() {
    let state: SliceJobState;
    try {
      state = await api.getSliceJob(id);
    } catch (error) {
      if (stopped) return;
      if (error && typeof error === 'object' && 'status' in error && error.status === 404) {
        finish();
        return;
      }
      // A temporary connection failure does not mean the backend stopped slicing.
      nextPoll = setTimeout(poll, 1500);
      return;
    }
    if (stopped) return;
    jobStates[id] = state;
    if (state.progress) progress = state.progress;
    if (['completed', 'failed', 'cancelled'].includes(state.status)) finish(state);
    else nextPoll = setTimeout(poll, 1500);
  }
}

export function useSliceJobTracker(): {
  isCurrentSession: () => boolean;
  trackJob: typeof trackJob;
  activeJobs: TrackedJob[];
  jobStates: Readonly<Record<number, SliceJobState>>;
} {
  // Bind the submitting component to its session before awaiting enqueue.
  // A response can arrive after clearJobs() has run and the component has unmounted.
  const generation = getAuthSessionGeneration();
  const isCurrentSession = () => generation === getAuthSessionGeneration();
  return {
    isCurrentSession,
    trackJob(id, kind, sourceName) {
      if (isCurrentSession()) trackJob(id, kind, sourceName);
    },
    activeJobs,
    jobStates,
  };
}
