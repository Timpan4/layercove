import {
  QueryClient,
  QueryObserver,
  MutationObserver,
  type QueryObserverOptions,
  type MutationObserverOptions,
  type MutateOptions,
} from '@tanstack/query-core';
import { untrack } from 'svelte';

export const queryClient = new QueryClient({
  defaultOptions: { queries: { staleTime: 60_000, retry: 1 } },
});

// Each observer owns its polling interval. The cache and in-flight requests
// are shared, including updates from the socket while a card is off screen.
export function createQuery<T>(options: () => QueryObserverOptions<T>) {
  const observer = new QueryObserver(queryClient, untrack(options));
  let current = $state.raw(observer.getCurrentResult());
  $effect(() => {
    const next = options();
    untrack(() => {
      observer.setOptions(next);
      current = observer.getCurrentResult();
    });
  });
  $effect(() =>
    observer.subscribe((result) => {
      current = result;
    }),
  );
  return {
    get current() {
      return current;
    },
    get data() {
      return current.data;
    },
  };
}

export function createQueries<T>(options: () => QueryObserverOptions<T>[]) {
  // Consumers index the results alongside their input rows during render,
  // before subscriptions start and after filters or the printer list change.
  const observers = $derived.by(() => {
    const entries = options();
    return untrack(() => entries.map((entry) => new QueryObserver(queryClient, entry)));
  });
  let revision = $state(0);
  $effect(() => {
    const active = observers;
    return untrack(() => {
      const stops = active.map((observer) =>
        observer.subscribe(() => {
          revision++;
        }),
      );
      return () => stops.forEach((stop) => stop());
    });
  });
  const current = $derived.by(() => {
    void revision;
    return observers.map((observer) => observer.getCurrentResult());
  });
  return {
    get current() {
      return current;
    },
  };
}

export function createMutation<T, V = void, C = unknown>(options: MutationObserverOptions<T, Error, V, C>) {
  const observer = new MutationObserver(queryClient, options);
  let current = $state.raw(observer.getCurrentResult());
  $effect(() =>
    observer.subscribe((result) => {
      current = result;
    }),
  );
  return {
    get isPending() {
      return current.isPending;
    },
    get isError() {
      return current.isError;
    },
    get error() {
      return current.error;
    },
    get variables() {
      return current.variables;
    },
    get data() {
      return current.data;
    },
    mutate(variables: V, callbacks?: MutateOptions<T, Error, V, C>) {
      // The observer records the rejection and invokes the supplied error handlers.
      void observer.mutate(variables, callbacks).catch(() => {});
    },
  };
}
