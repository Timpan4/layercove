Use the shared inventory query client in Svelte components that need to refresh
inventory data or share a cache. The observers unsubscribe on component teardown.

```ts
import { createQuery, createMutation, queryClient } from './query.svelte';

const locations = createQuery(() => ({
  queryKey: ['inventory-locations'],
  queryFn: api.getLocations,
  enabled: open,
}));
const { data = [], isLoading } = $derived(locations.current);
const remove = createMutation({
  mutationFn: (id: number) => api.deleteLocation(id),
  onSuccess: () => queryClient.invalidateQueries({ queryKey: ['inventory-locations'] }),
});
```

Use `remove.mutate(id)` with an `onError` handler or render `remove.error`.
Use `await remove.mutateAsync(id)` inside a try/catch for dependent steps.

The kiosk frame calls `onMount(connectKiosk)` from `./kiosk.svelte`. Pages
and frame share `kiosk.selectedPrinterId`, `kiosk.alert`,
`kiosk.displayBrightness`, and `kiosk.sbState`.
