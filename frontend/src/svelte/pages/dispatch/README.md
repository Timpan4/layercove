# Shared dispatch components

Import `PrintModal` and `CatalogSliceSelector` as default exports from
`./dispatch/PrintModal.svelte` and `./dispatch/CatalogSliceSelector.svelte`
from a route under `pages/`. The props in `types.ts` match the previous
components. Mount PrintModal for one archive or library file at a time.
Pass `mode="edit-queue-item"` and `queueItem` for updates. On success
the modal calls `onSuccess?.()` and `onClose()`. Refresh the owning list
in the success callback. If at least one operation succeeds, the modal
also emits `layercove:queue-updated` on `window`, including partial batches.

Create a selection once during component setup. Use getters for changing
inputs and read the returned object's properties reactively.

```svelte
<script lang="ts">
  import CatalogSliceSelector from './dispatch/CatalogSliceSelector.svelte';
  import { useCatalogSliceSelection } from './dispatch/catalogSliceSelection.svelte';
  import { useSliceJobTracker } from './dispatch/sliceJobTracker.svelte';

  const { trackJob, jobStates } = useSliceJobTracker();

  // filamentSlots and embeddedProcess come from the current source.
  const selection = useCatalogSliceSelection({
    get filamentSlots() { return filamentSlots },
    get embeddedProcess() { return embeddedProcess }
  });
</script>

<CatalogSliceSelector {selection} {filamentSlots} disabled={submitting} />
```

Only submit when `selection.resolvedSelection` is non-null.
`CatalogSliceSelectionState`, `ResolvedCatalogSliceSelection` and
`CatalogFilamentSlot` are exported by `catalogSliceSelection.svelte.ts`.

Call `trackJob(id, source.kind, sourceName)` after enqueue. The source kind
is either `libraryFile` or `archive`.
Read `jobStates[id]` for progress and terminal results. Get the tracker during
component setup so an enqueue response from a previous session is ignored.
Polling survives navigation and stops when the auth session changes. Listen
for `window` event `layercove:slice-finished` to refresh files, stats and
archives. The shell mounts
`<SliceJobAlerts />` from `./pages/dispatch/SliceJobAlerts.svelte` once for
persistent errors and embedded-settings warnings.
