<script lang="ts">
  import { ArrowLeft, Box, Layers3, Redo2, Undo2 } from '@lucide/svelte';
  import type { SlicerTopBarProps } from './topBar';
  let props: SlicerTopBarProps = $props();
</script>

<header>
  <div>
    <button type="button" onclick={props.onBack} aria-label={props.backLabel}><ArrowLeft /></button>
    <strong title={props.title}>{props.title}</strong>
  </div>
  <div class="modes">
    {#each ['prepare', 'preview'] as const as item}
      <button type="button" aria-pressed={props.mode === item} onclick={() => props.onModeChange(item)}>
        {#if item === 'prepare'}<Box />Prepare{:else}<Layers3 />Preview{/if}
      </button>
    {/each}
  </div>
  <div class="history">
    <button type="button" aria-label="Undo" disabled={!props.canUndo} onclick={props.onUndo}>
      <Undo2 />
    </button>
    <button type="button" aria-label="Redo" disabled={!props.canRedo} onclick={props.onRedo}>
      <Redo2 />
    </button>
  </div>
</header>

<style>
  header {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto 1fr;
    align-items: center;
    padding: 6px 10px;
    border-bottom: 1px solid var(--edge);
    font-size: 14px;
    flex: none;
  }
  div,
  button {
    display: flex;
    align-items: center;
    gap: 7px;
    min-width: 0;
  }
  button {
    min-width: 42px;
    height: 42px;
    justify-content: center;
    border-radius: 8px;
    color: #c2cbd3;
  }
  button:disabled {
    opacity: 0.4;
  }
  button:hover:enabled {
    background: #ffffff0d;
  }
  button :global(svg) {
    width: 18px;
  }
  strong {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-weight: 600;
  }
  .history {
    justify-self: end;
    gap: 0;
  }
  .modes {
    background: #101419;
    border-radius: 10px;
    padding: 3px;
    gap: 2px;
  }
  .modes button {
    font-size: 13px;
    padding: 0 12px;
    height: 36px;
  }
  .modes button[aria-pressed='true'] {
    background: #323b43;
    color: white;
  }
  .modes button[aria-pressed='true'] :global(svg) {
    color: var(--mint);
  }
  @container studio (max-width: 700px) {
    header {
      grid-template-columns: minmax(0, 1fr) auto;
      padding: 3px 6px;
    }
    .modes {
      position: absolute;
      z-index: 3;
      top: 59px;
      left: 50%;
      transform: translateX(-50%);
    }
    .modes :global(svg) {
      display: none;
    }
  }
</style>
