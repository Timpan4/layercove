<script lang="ts">
  import { ArrowLeft, Box, Check, Layers3, Loader2, Printer, Redo2, Undo2 } from '@lucide/svelte';
  import { type PreviewMode, type SlicerTopBarProps } from './topBar';
  import IconButton from './IconButton.svelte';
  let {
    backLabel,
    onBack,
    mode,
    onModeChange,
    title,
    canUndo = false,
    canRedo = false,
    onUndo,
    onRedo,
    sliceState,
    onSlice,
    canSlice,
    onPrint,
    canPrint,
  }: SlicerTopBarProps = $props();
  const slicing = $derived(sliceState === 'queued' || sliceState === 'running');
</script>

<header
  class="flex h-auto shrink-0 flex-wrap items-center gap-1 rounded-md border border-white/10 bg-[#292a2e] p-1 text-white md:h-[4.5rem] md:flex-nowrap md:p-0"
>
  <button
    type="button"
    onclick={onBack}
    aria-label={backLabel}
    class="lc-pressable order-1 flex h-11 w-11 items-center justify-center rounded-md border border-white/10 bg-black/15 text-bambu-gray-light shadow-sm hover:bg-white/8 hover:text-white focus:ring-2 focus:ring-bambu-green md:order-none md:ml-2"
  >
    <ArrowLeft class="h-5 w-5" />
  </button>
  <div
    class="order-3 flex h-12 w-full items-stretch overflow-hidden rounded-md border border-white/10 bg-black/15 shadow-sm md:order-none md:ml-2 md:w-auto"
  >
    {#each ['prepare', 'preview'] as PreviewMode[] as item (item)}
      <button
        type="button"
        onclick={() => onModeChange(item)}
        class={`lc-pressable flex min-w-0 flex-1 items-center justify-center gap-2 border-r border-white/10 px-4 text-sm font-semibold capitalize outline-none last:border-r-0 focus:ring-2 focus:ring-inset focus:ring-bambu-green md:min-w-30 ${mode === item ? 'bg-bambu-green text-white' : 'text-bambu-gray-light hover:bg-white/5 hover:text-white'}`}
      >
        {#if item === 'prepare'}
          <Box class="h-5 w-5" />
        {:else}
          <Layers3 class="h-5 w-5" />
        {/if}
        {item}
      </button>
    {/each}
  </div>
  <div class="order-2 min-w-0 flex-1 px-3 text-center md:order-none">
    <p class="truncate text-xs font-semibold text-white">{title}</p>
  </div>
  <div
    class="order-4 flex w-full items-center justify-end gap-1 rounded-md border border-white/10 bg-black/15 p-1 shadow-lg shadow-black/20 md:order-none md:mr-2 md:w-auto"
  >
    <IconButton label="Undo" onClick={onUndo} disabled={!canUndo}>
      <Undo2 class="h-4 w-4" />
    </IconButton><IconButton label="Redo" onClick={onRedo} disabled={!canRedo}>
      <Redo2 class="h-4 w-4" />
    </IconButton>
    <button
      type="button"
      onclick={onSlice}
      disabled={!canSlice || slicing}
      class="lc-pressable flex min-h-10 min-w-32 items-center justify-center gap-2 rounded-sm bg-bambu-green px-4 text-sm font-semibold text-black outline-none focus:ring-2 focus:ring-white disabled:cursor-not-allowed disabled:opacity-50"
    >
      {#if slicing}
        <Loader2 class="h-4 w-4 animate-spin" />
      {:else}
        {#if sliceState === 'complete'}
          <Check class="h-4 w-4" />
        {/if}
      {/if}
      {slicing ? 'Slicing…' : sliceState === 'complete' ? 'Slice again' : 'Slice plate'}
    </button>
    {#if onPrint}
      <button
        type="button"
        onclick={onPrint}
        disabled={!canPrint}
        class="lc-pressable flex min-h-10 min-w-28 items-center justify-center gap-2 rounded-sm border border-white/10 bg-white/8 px-4 text-sm font-semibold text-white outline-none hover:bg-white/15 focus:ring-2 focus:ring-bambu-green disabled:cursor-not-allowed disabled:opacity-30"
      >
        <Printer class="h-4 w-4" />Print
      </button>
    {/if}
  </div>
</header>
