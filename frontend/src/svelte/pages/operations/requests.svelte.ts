import { showToast } from '../../toast.svelte';

// Track the filter values read by load(). A later request always wins, even
// when a poll or a previous filter's response arrives out of order.
export function resource<T>(load: () => Promise<T>, enabled = () => true, interval = 0) {
  let data = $state.raw<T>();
  let error = $state.raw<Error>();
  let fetching = $state(true);
  let generation = 0;
  let timer: ReturnType<typeof setTimeout> | undefined;
  let active = false;

  async function refresh() {
    if (!active) return;
    clearTimeout(timer);
    const current = ++generation;
    fetching = true;
    try {
      const result = await load();
      if (current === generation) {
        data = result;
        error = undefined;
      }
    } catch (reason) {
      if (current === generation) error = reason instanceof Error ? reason : new Error(String(reason));
    } finally {
      if (current === generation) {
        fetching = false;
        if (interval > 0) timer = setTimeout(refresh, interval);
      }
    }
  }

  $effect(() => {
    active = enabled();
    data = undefined;
    error = undefined;
    if (active) void refresh();
    else fetching = false;

    return () => {
      active = false;
      generation++;
      clearTimeout(timer);
    };
  });

  return {
    refresh,
    get data() {
      return data;
    },
    get error() {
      return error;
    },
    get isLoading() {
      return fetching && data === undefined;
    },
    get isFetching() {
      return fetching;
    },
    get isError() {
      return error !== undefined;
    },
  };
}

export function action<Result, Input = void>(options: {
  mutationFn: (input: Input) => Promise<Result>;
  onSuccess: (result: Result) => void;
  onError?: (error: Error, input: Input) => void;
}) {
  let pending = $state(0);
  async function mutate(input: Input) {
    pending++;
    try {
      options.onSuccess(await options.mutationFn(input));
    } catch (reason) {
      const error = reason instanceof Error ? reason : new Error(String(reason));
      if (options.onError) options.onError(error, input);
      else showToast(error.message, 'error');
    } finally {
      pending--;
    }
  }

  return {
    mutate,
    get isPending() {
      return pending > 0;
    },
  };
}
