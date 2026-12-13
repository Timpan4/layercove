<script lang="ts">
  import { Grid3X3, RotateCcw, X } from '@lucide/svelte';
  import { type SlicerCanvasWorkspaceProps, tools } from './canvas';
  let props: SlicerCanvasWorkspaceProps = $props();
  let expanded = $state(false);
  const editable = $derived(
    Boolean(props.supportsObjectState !== false && props.selectedObject && !props.selectedObject.locked),
  );
</script>

<section inert={props.inert} aria-label="Slicer canvas" class="workspace">
  {#if props.mode === 'prepare' && props.supportsObjectState !== false && props.selectedObject}
    <div class="rail">
      <div class="flex flex-col">
        {#each tools as { id, label, icon: Icon } (id)}
          <button
            type="button"
            aria-label={label}
            aria-pressed={expanded && props.tool === id}
            onclick={() => {
              expanded = !expanded || props.tool !== id;
              props.onToolChange(id);
            }}
            disabled={!props.selectedObject}
            class={`lc-pressable flex min-h-10 min-w-10 items-center justify-center text-bambu-gray-light hover:bg-white/8 disabled:opacity-30 ${expanded && props.tool === id ? 'bg-emerald-300/10 text-emerald-300' : ''}`}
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
    </div>
  {/if}
  <div class="relative min-h-0 flex-1 overflow-hidden">
    {#if props.mode === 'prepare'}{@render props.modelViewer?.()}{:else}
      {@render props.gcodeViewer?.()}
    {/if}
    {#if props.mode === 'prepare' && editable && expanded && !props.inert}
      <section
        class="transform-panel absolute left-16 z-20 w-[min(16rem,calc(100%-5rem))] rounded-md border border-white/15 bg-[#292a2e]/95 p-3 shadow-xl shadow-black/30"
      >
        <button
          type="button"
          aria-label="Close transform"
          class="absolute right-1 top-1 p-2"
          onclick={() => (expanded = false)}
        >
          <X size={16} />
        </button>
        <h3 class="mb-3 text-xs font-semibold text-white">
          {props.tool === 'rotate' ? 'Rotate' : props.tool === 'scale' ? 'Scale' : 'Move'}
        </h3>
        {#each ['x', 'y', 'z'] as const as axis (axis)}
          <label class="mb-2 flex min-h-9 items-center gap-2 text-[11px] capitalize text-bambu-gray-light">
            <span class="w-5 font-semibold">{axis}</span><input
              type="number"
              step="any"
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
  {#if props.plates.length}
    <div
      class="mx-auto my-2 flex max-w-[96%] shrink-0 items-center gap-1 overflow-x-auto rounded-xl border border-white/10 bg-[#181e24] p-1"
    >
      {#each props.plates as plate (plate.index)}
        <button
          type="button"
          aria-pressed={props.selectedPlate === plate.index}
          onclick={() => props.onPlateChange(plate.index)}
          class={`lc-pressable flex min-h-9 shrink-0 items-center gap-2 rounded-sm border px-3 text-xs outline-none focus:ring-2 focus:ring-bambu-green ${props.selectedPlate === plate.index ? 'border-transparent bg-emerald-300/15 text-emerald-200' : 'border-white/10 bg-black/10 text-bambu-gray-light'}`}
        >
          {plate.name}
          <span class="text-bambu-gray">{plate.objectCount}</span>
        </button>
      {/each}
    </div>
  {/if}
</section>

<style>
  .workspace {
    isolation: isolate;
    display: flex;
    flex: 1;
    min-height: 0;
    min-width: 0;
    flex-direction: column;
    position: relative;
    background: radial-gradient(ellipse at 50% 35%, #3b454e, #232b33 78%);
  }
  .rail {
    display: flex;
    position: absolute;
    flex-direction: column;
    top: 12px;
    left: 10px;
    z-index: 2;
    border-radius: 12px;
    padding: 3px;
    background: #181e24ed;
    border: 1px solid var(--edge);
  }
  .rail button {
    min-width: 40px;
  }
  .transform-panel {
    top: min(4rem, 12%);
    max-height: 86%;
    overflow-y: auto;
    overscroll-behavior: contain;
  }
  @media (max-height: 540px) {
    .transform-panel {
      inset: 3px 6px auto auto;
      max-height: calc(100% - 6px);
    }
    .rail {
      flex-direction: row;
      top: auto;
      bottom: 62px;
    }
    .rail div {
      flex-direction: row;
    }
  }
</style>
