import { onDestroy } from 'svelte';

/** Replace a pending notification or dismissal and stop it on route changes. */
export function createTimer() {
  let handle: ReturnType<typeof setTimeout> | undefined;
  let active = true;
  function cancel() {
    clearTimeout(handle);
    handle = undefined;
  }
  onDestroy(() => {
    active = false;
    cancel();
  });
  return {
    cancel,
    schedule(callback: () => void, delay: number) {
      cancel();
      if (active) handle = setTimeout(callback, delay);
    },
  };
}
