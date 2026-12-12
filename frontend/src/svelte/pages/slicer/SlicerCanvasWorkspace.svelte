<script lang="ts">
  import { Grid3X3, RotateCcw, Sparkles } from '@lucide/svelte';
  import { type SlicerCanvasWorkspaceProps, tools } from './canvas';
  let props: SlicerCanvasWorkspaceProps = $props();
  const editable = $derived(
    Boolean(props.supportsObjectState !== false && props.selectedObject && !props.selectedObject.locked),
  );
</script>

<section
  aria-label="Slicer canvas"
  class="flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden rounded-md border border-white/10 bg-[#515258]"
>
  <div
    class="flex h-14 shrink-0 items-center gap-2 overflow-x-auto border-b border-white/10 bg-[#35363a] p-2"
  >
    {#if props.supportsObjectState !== false}
      <div class="flex items-center rounded-md border border-white/10 bg-black/15 p-0.5 shadow-sm">
        {#each tools as { id, label, icon: Icon } (id)}
          <button
            type="button"
            aria-label={label}
            onclick={() => props.onToolChange(id)}
            disabled={!props.selectedObject}
            class={`lc-pressable flex min-h-10 min-w-10 items-center justify-center text-bambu-gray-light hover:bg-white/8 disabled:opacity-30 ${props.tool === id ? 'bg-bambu-green/20 text-bambu-green' : ''}`}
          >
            <Icon class="h-5 w-5" />
          </button>
        {/each}
        <button
          type="button"
          aria-label="Lay on face"
          onclick={props.onLayFlat}
          disabled={!editable}
          class="lc-pressable flex min-h-10 min-w-10 items-center justify-center text-bambu-gray-light hover:bg-white/8 disabled:opacity-30"
        >
          <RotateCcw class="h-5 w-5" />
        </button><button
          type="button"
          aria-label="Arrange objects"
          onclick={props.onArrange}
          disabled={!props.selectedObject}
          class="lc-pressable flex min-h-10 min-w-10 items-center justify-center text-bambu-gray-light hover:bg-white/8 disabled:opacity-30"
        >
          <Grid3X3 class="h-5 w-5" />
        </button>
      </div>
    {/if}
    <div class="ml-auto"><Sparkles class="h-5 w-5 text-bambu-gray" aria-hidden="true" /></div>
  </div>
  <div class="relative min-h-0 flex-1 overflow-hidden bg-[#515258]">
    {#if props.mode === 'prepare'}{@render props.modelViewer?.()}{:else}
      {@render props.gcodeViewer?.()}
    {/if}
    {#if props.mode === 'prepare' && editable}
      <section
        class="absolute left-3 top-3 z-20 w-64 rounded-md border border-white/15 bg-[#292a2e]/95 p-3 shadow-xl shadow-black/30"
      >
        <h3 class="mb-3 text-xs font-semibold text-white">
          {props.tool === 'rotate' ? 'Rotate' : props.tool === 'scale' ? 'Scale' : 'Move'}
        </h3>
        {#each ['x', 'y', 'z'] as const as axis (axis)}
          <label class="mb-2 flex min-h-9 items-center gap-2 text-[11px] capitalize text-bambu-gray-light">
            <span class="w-5 font-semibold">{axis}</span><input
              type="number"
              value={props.transform[axis]}
              oninput={(event) => props.onTransformChange(axis, Number(event.currentTarget.value))}
              class="min-h-8 min-w-0 flex-1 rounded-sm border border-white/10 bg-[#35363b] px-2 text-right text-xs text-white outline-none focus:border-bambu-green"
            />
          </label>
        {/each}
      </section>
    {/if}
    {@render props.children?.()}
  </div>
  <div
    class="flex h-13 shrink-0 items-center gap-1 overflow-x-auto border-t border-white/10 bg-[#35363a] px-2"
  >
    {#each props.plates as plate (plate.index)}
      <button
        type="button"
        onclick={() => props.onPlateChange(plate.index)}
        class={`lc-pressable flex min-h-9 shrink-0 items-center gap-2 rounded-sm border px-3 text-xs outline-none focus:ring-2 focus:ring-bambu-green ${props.selectedPlate === plate.index ? 'border-bambu-green bg-bambu-green/15 text-white' : 'border-white/10 bg-black/10 text-bambu-gray-light'}`}
      >
        {plate.name}
        <span class="text-bambu-gray">{plate.objectCount}</span>
      </button>
    {/each}
  </div>
</section>
