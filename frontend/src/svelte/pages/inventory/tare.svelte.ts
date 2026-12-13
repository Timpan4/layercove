import { onDestroy } from 'svelte';
import { spoolbuddyApi, type SpoolBuddyDevice } from '../../../api/client';
import { queryClient } from './query.svelte';

// A successful POST only queues the command. The device reports its result
// by advancing last_calibrated_at. Each wizard is keyed by device ID.
export function createTare(
  device: () => SpoolBuddyDevice,
  completed: (zero: number | null) => void,
  failed: (timeout: boolean) => void,
) {
  let pending = $state.raw<{ id: string; snapshot: string | null; zero: number | null } | null>(null);
  let sending = $state(false);
  let active = true;
  onDestroy(() => {
    active = false;
  });
  $effect(() => {
    if (!pending) return;
    const poll = setInterval(() => {
      void queryClient.invalidateQueries({ queryKey: ['spoolbuddy-devices'] });
    }, 1000);
    const timeout = setTimeout(() => {
      pending = null;
      failed(true);
    }, 15000);
    return () => {
      clearInterval(poll);
      clearTimeout(timeout);
    };
  });
  $effect(() => {
    if (!pending) return;
    const current = device();
    if (pending.id !== current.device_id) {
      pending = null;
      return;
    }
    const timestamp = current.last_calibrated_at;
    if (timestamp && (!pending.snapshot || Date.parse(timestamp) > Date.parse(pending.snapshot))) {
      const zero = pending.zero;
      pending = null;
      completed(zero);
    }
  });
  return {
    get busy() {
      return sending || pending !== null;
    },
    async start(zero: number | null) {
      if (sending || pending) return;
      const { device_id: id, last_calibrated_at: snapshot } = device();
      sending = true;
      try {
        await spoolbuddyApi.tare(id);
        if (active && device().device_id === id) pending = { id, snapshot, zero };
      } catch {
        if (active && device().device_id === id) failed(false);
      } finally {
        sending = false;
      }
    },
  };
}
