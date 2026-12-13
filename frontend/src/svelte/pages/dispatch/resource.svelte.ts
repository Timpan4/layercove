// Component-scoped reads. Changing the key immediately hides stale data and
// invalidates pending responses, including an in-flight interval refresh.
export function resource<K, T>(key: () => K | null, read: (key: K) => Promise<T>, interval?: number) {
  const current = $derived(key());
  let result = $state.raw<{ key: K; data?: T; error?: Error }>();
  let generation = 0;
  let timer: ReturnType<typeof setTimeout> | undefined;

  async function refresh() {
    clearTimeout(timer);
    const token = ++generation;
    const target = current;
    if (target === null) return;
    try {
      const data = await read(target);
      if (token === generation) result = { key: target, data };
    } catch (error) {
      if (token === generation) result = { key: target, error: error instanceof Error ? error : new Error(String(error)) };
    } finally {
      if (interval && token === generation) timer = setTimeout(refresh, interval);
    }
  }

  $effect(() => {
    void refresh();
    return () => {
      generation++;
      clearTimeout(timer);
    };
  });

  return {
    get data() { return result?.key === current ? result?.data : undefined; },
    get error() { return result?.key === current ? result?.error : undefined; },
    get loading() { return current !== null && result?.key !== current; },
    refresh,
  };
}
