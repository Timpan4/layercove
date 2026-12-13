import { flushSync } from 'svelte';
import { onTestFinished } from 'vitest';

// Give component-scoped Svelte services a lifetime for the duration of a test.
export function withEffects<T>(setup: () => T): T {
  let service!: T;
  const destroy = $effect.root(() => {
    service = setup();
  });
  onTestFinished(destroy);
  flushSync();
  return service;
}
