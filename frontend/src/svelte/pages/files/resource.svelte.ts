// Keep a request local to its owning component. A superseded or unmounted
// request must never replace a newer folder, plate or search result.
export function resource<T>(fetch: () => Promise<T> | undefined) {
  let data = $state.raw<T>();
  let error = $state.raw<unknown>();
  let loading = $state(true);
  let revision = $state(0);

  $effect(() => {
    void revision;
    let active = true;
    const request = fetch();
    loading = Boolean(request);
    error = undefined;
    if (!request) data = undefined;
    else
      request.then(
        (result) => {
          if (active) {
            data = result;
            loading = false;
          }
        },
        (reason) => {
          if (active) {
            error = reason;
            data = undefined;
            loading = false;
          }
        },
      );
    return () => {
      active = false;
    };
  });

  return {
    get data() {
      return data;
    },
    get error() {
      return error;
    },
    get loading() {
      return loading;
    },
    refresh() {
      revision += 1;
    },
  };
}
