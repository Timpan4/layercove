import {
  QueryObserver,
  MutationObserver,
  type QueryObserverOptions,
  type MutationObserverOptions,
  type MutateOptions,
} from '@tanstack/query-core';
import { untrack } from 'svelte';
import { queryClient } from '../fleet/queries.svelte';

export { queryClient };

/** Read the key and enablement reactively, keeping polling and cache lifetimes
 * tied to the component. An in-flight result belongs to its original key. */
export function createQuery<T, E = Error, R = T>(options: () => QueryObserverOptions<T, E, R>) {
  const observer = new QueryObserver(queryClient, untrack(options));
  let current = $state.raw(observer.getCurrentResult());
  $effect.pre(() => {
    const next = options();
    untrack(() => {
      observer.setOptions(next);
      current = observer.getCurrentResult();
    });
  });
  $effect(() =>
    untrack(() =>
      observer.subscribe((result) => {
        current = result;
      }),
    ),
  );
  return {
    get current() {
      return current;
    },
  };
}

export function createMutation<T, V = void>(options: MutationObserverOptions<T, Error, V>) {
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
    get data() {
      return current.data;
    },
    get variables() {
      return current.variables;
    },
    get isSuccess() {
      return current.isSuccess;
    },
    mutate(variables: V, callbacks?: MutateOptions<T, Error, V>) {
      // The observer exposes the rejection in current.error and calls onError.
      void observer.mutate(variables, callbacks).catch(() => undefined);
    },
    mutateAsync: observer.mutate,
    reset: observer.reset,
  };
}
