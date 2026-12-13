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
  let selectedId = $state.raw<number | null>(null);
  const selected = $derived(props.printers.find((item) => item.printer.id === selectedId));
  $effect(() => {
    void [props.printers, selectedId];
    return untrack(() => {
      if (selectedId !== null && !props.printers.some((item) => item.printer.id === selectedId))
        selectedId = null;
    });
  });
</script>

<div class="relative mx-auto max-w-[118rem] p-4 pb-28 md:p-8 md:pb-28">
  <div class="lc-ambient" aria-hidden="true"></div>
  <header class="relative mb-6 flex flex-col justify-between gap-5 lg:flex-row lg:items-end">
    <div>
      <p class="mb-2 text-xs font-semibold uppercase tracking-[0.16em] text-bambu-green">
        Uninterrupted fleet
      </p>
      <h1 class="text-3xl font-semibold tracking-[-0.035em] text-white md:text-[2.5rem] md:leading-none">
        Command drawer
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

  {#if props.printers.length}
    <div class="grid grid-cols-1 gap-4 lg:grid-cols-2 2xl:grid-cols-3">
      {#each props.printers as item (item.printer.id)}
        <PrinterSnapshotCard
          {item}
          onAction={props.onAction}
          onInspect={() => (selectedId = item.printer.id)}
          selected={item.printer.id === selectedId}
        />
      {/each}
    </div>
    {#if selected}<div
        class="mt-4 xl:fixed xl:bottom-20 xl:right-4 xl:top-4 xl:z-40 xl:mt-0 xl:w-[min(44rem,46vw)] xl:overflow-y-auto xl:rounded-[1.75rem] xl:shadow-[0_30px_100px_rgba(0,0,0,0.55)]"
      >
        <FocusDetail item={selected} onAction={props.onAction} onClose={() => (selectedId = null)} compact />
      </div>{/if}
  {:else}<EmptyState isLoading={props.isLoading} />{/if}
</div>
