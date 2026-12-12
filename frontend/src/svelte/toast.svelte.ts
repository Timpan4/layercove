import i18n from '../i18n';
import { subscribeAuthSession } from '../api/client';

type ToastType = 'success' | 'error' | 'warning' | 'info' | 'loading';

type DispatchJobStatus = 'processing' | 'completed' | 'failed';

interface DispatchToastJob {
  jobId: number;
  sourceName: string;
  printerName: string;
  status: DispatchJobStatus;
  stage?: 'preparing' | 'uploading' | 'awaiting_printer';
  uploadBytes?: number;
  uploadTotalBytes?: number;
  uploadProgressPct?: number;
  failReason?: string;
}

interface DispatchToastData {
  total: number;
  processing: number;
  completed: number;
  failed: number;
  jobs: DispatchToastJob[];
}

interface ToastAction {
  label: string;
  href: string;
  onClick?: () => void;
}

type ShowPersistentToast = (
  id: string,
  message: string,
  type?: ToastType,
  options?: { action?: ToastAction },
) => void;

interface Toast {
  id: string;
  message: string;
  type: ToastType;
  action?: ToastAction;
  dispatchData?: DispatchToastData;
}

const DISPATCH_TOAST_ID = 'background-dispatch';
const DISPATCH_TERMINAL_DISMISS_MS = 3500;

interface DispatchEventDetail {
  type: string;
  stage?: 'preparing' | 'awaiting_printer';
  queue_item_id: number;
  printer_id?: number | null;
  printer_name?: string | null;
  file_name?: string;
  total_bytes?: number;
  bytes_transferred?: number;
  pct?: number;
  reason?: string;
}

function recomputeAggregate(jobs: DispatchToastJob[]): DispatchToastData {
  return {
    total: jobs.length,
    processing: jobs.filter((j) => j.status === 'processing').length,
    completed: jobs.filter((j) => j.status === 'completed').length,
    failed: jobs.filter((j) => j.status === 'failed').length,
    jobs,
  };
}

export const toasts = $state<Toast[]>([]);
const timers = new Map<string, number>();
let serial = 0;

export function dismissToast(id: string) {
  clearTimeout(timers.get(id));
  timers.delete(id);
  const index = toasts.findIndex((toast) => toast.id === id);
  if (index >= 0) toasts.splice(index, 1);
}

function put(toast: Toast, delay?: number) {
  clearTimeout(timers.get(toast.id));
  timers.delete(toast.id);
  const index = toasts.findIndex((item) => item.id === toast.id);
  if (index >= 0) toasts[index] = toast;
  else toasts.push(toast);
  if (delay)
    timers.set(
      toast.id,
      window.setTimeout(() => dismissToast(toast.id), delay),
    );
}

export function showToast(message: string, type: ToastType = 'success') {
  put({ id: 'notice-' + ++serial, message, type }, 3000);
}

export const showPersistentToast: ShowPersistentToast = (id, message, type = 'info', options) => {
  put({ id, message, type, action: options?.action });
};

function dispatch(event: Event) {
  if (!(event instanceof CustomEvent)) return;
  const detail: DispatchEventDetail = event.detail;
  if (typeof detail?.queue_item_id !== 'number') return;
  const jobId = detail.queue_item_id;
  const existing = toasts.find((toastItem) => toastItem.id === DISPATCH_TOAST_ID);
  const existingJobs = existing?.dispatchData?.jobs ?? [];
  const existingJobIndex = existingJobs.findIndex((j) => j.jobId === jobId);
  const existingJob = existingJobIndex >= 0 ? existingJobs[existingJobIndex] : undefined;

  let nextJob: DispatchToastJob | null = null;
  const sourceName = detail.file_name || existingJob?.sourceName || i18n.t('dispatchToast.untitled');
  const printerName =
    detail.printer_name ||
    existingJob?.printerName ||
    (detail.printer_id ? `Printer ${detail.printer_id}` : '');

  switch (detail.type) {
    case 'queue_item_dispatch_stage':
      if (detail.stage !== 'preparing' && detail.stage !== 'awaiting_printer') return;
      if (detail.stage === 'awaiting_printer' && existingJob?.status === 'completed') return;
      nextJob = {
        ...existingJob,
        jobId,
        sourceName,
        printerName,
        status: 'processing',
        stage: detail.stage,
      };
      break;
    case 'queue_item_uploading':
      // Materialization point — job appears here, never on queue-add.
      nextJob = {
        jobId,
        sourceName,
        printerName,
        status: 'processing',
        stage: 'uploading',
        uploadBytes: 0,
        uploadTotalBytes: detail.total_bytes,
        uploadProgressPct: 0,
      };
      break;
    case 'queue_item_upload_progress':
      if (!existingJob || existingJob.status !== 'processing' || existingJob.stage !== 'uploading') return;
      nextJob = {
        ...existingJob,
        uploadBytes: detail.bytes_transferred,
        uploadTotalBytes: detail.total_bytes ?? existingJob.uploadTotalBytes,
        uploadProgressPct: detail.pct,
      };
      break;
    case 'queue_item_acked':
      if (!existingJob) return;
      nextJob = {
        ...existingJob,
        status: 'completed',
        uploadProgressPct: 100,
      };
      break;
    case 'queue_item_failed':
      if (!existingJob) return;
      nextJob = {
        ...existingJob,
        status: 'failed',
        failReason: detail.reason,
      };
      break;
    default:
      return;
  }

  // Compose the updated jobs list
  let updatedJobs: DispatchToastJob[];
  if (existingJob) {
    updatedJobs = [...existingJobs];
    updatedJobs[existingJobIndex] = nextJob;
  } else {
    updatedJobs = [...existingJobs, nextJob];
  }

  const dispatchData = recomputeAggregate(updatedJobs);

  const toastShape: Toast = {
    id: DISPATCH_TOAST_ID,
    message: i18n.t('dispatchToast.startingPrints'),
    type: 'loading',
    dispatchData,
  };
  put(toastShape, dispatchData.processing ? undefined : DISPATCH_TERMINAL_DISMISS_MS);
}

function clearToasts() {
  for (const id of timers.values()) clearTimeout(id);
  timers.clear();
  toasts.length = 0;
}

export function listenToasts() {
  const unsubscribe = subscribeAuthSession(clearToasts);
  window.addEventListener('bambuddy:dispatch-toast', dispatch);
  return () => {
    window.removeEventListener('bambuddy:dispatch-toast', dispatch);
    unsubscribe();
    clearToasts();
  };
}
