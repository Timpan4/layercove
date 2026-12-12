<script lang="ts">
  import { Plus } from '@lucide/svelte';
  import { type PrintersPagePrototypeProps } from './PrintersPagePrototypeData';
  import SearchField from './SearchField.svelte';
  import FilterCluster from './FilterCluster.svelte';
  import ReadOnlyAction from './ReadOnlyAction.svelte';
  import Summary from './Summary.svelte';
  import PrinterSnapshotCard from './PrinterSnapshotCard.svelte';
  import EmptyState from './EmptyState.svelte';
  import FocusDetail from './FocusDetail.svelte';
  import { untrack } from 'svelte';

  let props: PrintersPagePrototypeProps & {
    onAction: () => void;
  } = $props();
  let selectedId = $state.raw<number | null>(untrack(() => props.printers[0]?.printer.id ?? null));
  const selected = $derived(
    props.printers.find((item) => item.printer.id === selectedId) ?? props.printers[0],
  );
  $effect(() => {
    void [props.printers, selectedId];
    return untrack(() => {
      if (!props.printers.length) {
        if (selectedId !== null) selectedId = null;
        return;
      }
      if (!props.printers.some((item) => item.printer.id === selectedId))
        selectedId = props.printers[0].printer.id;
    });
  });
</script>

<div class="relative mx-auto max-w-[118rem] p-4 pb-28 md:p-8 md:pb-28">
  <div class="lc-ambient" aria-hidden="true"></div>
  <header class="relative mb-6 flex flex-col justify-between gap-5 lg:flex-row lg:items-end">
    <div>
      <p class="mb-2 text-xs font-semibold uppercase tracking-[0.16em] text-bambu-green">Priority first</p>
      <h1 class="text-3xl font-semibold tracking-[-0.035em] text-white md:text-[2.5rem] md:leading-none">
        Focus banner
      </h1>
      <div class="mt-3"><Summary printers={props.printers} /></div>
    </div>
    <ReadOnlyAction onAction={props.onAddPrinter ?? props.onAction} primary disabled={!props.canAdd}>
      <Plus class="h-4 w-4" />Add printer
    </ReadOnlyAction>
  </header>
  <div
    class="lc-glass sticky top-3 z-20 mb-5 flex flex-col gap-3 rounded-2xl border border-white/10 p-3 shadow-[0_18px_50px_rgba(0,0,0,0.28)] xl:flex-row xl:items-center"
  >
    <SearchField
      value={props.search}
      onChange={props.onSearchChange}
      className="min-w-0 flex-1 xl:max-w-xl"
    /><FilterCluster {...props} />
  </div>

  {#if props.printers.length && selected}<div class="space-y-5">
      <FocusDetail item={selected} onAction={props.onAction} />
      <section>
        <div class="mb-3 flex items-center justify-between">
          <h2 class="text-lg font-semibold tracking-[-0.02em] text-white">Fleet</h2>
          <span class="text-xs text-bambu-gray">Select next focus</span>
        </div>
        <div class="grid grid-cols-1 gap-4 lg:grid-cols-2 2xl:grid-cols-3">
          {#each props.printers as item (item.printer.id)}
            <PrinterSnapshotCard
              {item}
              onAction={props.onAction}
              onInspect={() => (selectedId = item.printer.id)}
              selected={item.printer.id === selected.printer.id}
            />
          {/each}
        </div>
      </section>
    </div>{:else}<EmptyState isLoading={props.isLoading} />{/if}
</div>
