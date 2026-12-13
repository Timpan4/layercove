<script lang="ts">
  import { Loader2, Layers, ChevronLeft, ChevronRight, FileWarning } from '@lucide/svelte';
  import { createToolpathPreview, type BuildVolume } from '../../../components/toolpathPreview';
  import { getAuthToken } from '../../../api/client';
  interface GcodeViewerProps {
    studio?: boolean;
    gcodeUrl: string;
    buildVolume?: BuildVolume;
    showBuildPlate?: boolean;
    filamentColors?: string[];
    className?: string;
  }
  let {
    studio = false,
    gcodeUrl,
    buildVolume = { x: 256, y: 256, z: 256 },
    showBuildPlate = true,
    filamentColors,
    className = '',
  }: GcodeViewerProps = $props();
  let canvasRef = $state<HTMLCanvasElement | null>(null);
  let previewRef: ReturnType<typeof createToolpathPreview> | null = null;
  let renderTimeoutRef: number | null = null;
  let loading = $state(true);
  let error = $state<string | null>(null);
  let notSliced = $state(false);
  let currentLayer = $state(0);
  let totalLayers = $state(0);
  $effect(() => {
    if (!canvasRef) return;
    loading = true;
    notSliced = false;
    error = null;
    const canvas = canvasRef;

    const colors = filamentColors?.slice();
    let preview: ReturnType<typeof createToolpathPreview>;
    try {
      preview = createToolpathPreview(canvas, showBuildPlate ? buildVolume : undefined);
      preview.resize();
    } catch (err) {
      error = err instanceof Error ? err.message : String(err);
      loading = false;
      return;
    }

    previewRef = preview;
    const abort = new AbortController();

    // Fetch and process gcode
    const headers: HeadersInit = {};
    const token = getAuthToken();
    if (token) {
      headers['Authorization'] = `Bearer ${token}`;
    }

    fetch(gcodeUrl, { headers, signal: abort.signal })
      .then(async (response) => {
        if (!response.ok) {
          if (response.status === 404) {
            const data = await response.json().catch(() => ({}));
            if (abort.signal.aborted) return;
            if (data.detail?.includes('sliced')) {
              notSliced = true;
              throw new Error('not_sliced');
            }
          }
          throw new Error('Failed to load G-code');
        }
        const layers = await preview.load(response, abort.signal, colors);
        if (abort.signal.aborted) return;
        totalLayers = layers;
        currentLayer = layers;
        loading = false;
      })
      .catch((err) => {
        if (abort.signal.aborted) return;
        if (!notSliced) {
          error = err.message;
        }
        loading = false;
      });

    // Follow the container as the workbench switches between canvas and settings.
    const resizeObserver = new ResizeObserver(preview.resize);
    if (canvas.parentElement) resizeObserver.observe(canvas.parentElement);

    return () => {
      abort.abort();
      resizeObserver.disconnect();
      if (renderTimeoutRef) {
        cancelAnimationFrame(renderTimeoutRef);
      }
      if (previewRef) {
        previewRef.dispose();
        previewRef = null;
      }
    };
  });
  function handleLayerChange(layer: number) {
    if (!previewRef) return;
    const newLayer = Math.max(1, Math.min(layer, totalLayers));
    currentLayer = newLayer;

    if (renderTimeoutRef) {
      cancelAnimationFrame(renderTimeoutRef);
    }

    renderTimeoutRef = requestAnimationFrame(() => {
      if (previewRef) {
        previewRef.showLayers(newLayer);
      }
    });
  }
</script>

<div class={`relative flex flex-col h-full ${className}`}>
  <div class="flex-1 relative bg-bambu-dark rounded-lg overflow-hidden">
    <canvas bind:this={canvasRef} class="w-full h-full"></canvas>

    {#if loading}<div class="absolute inset-0 flex items-center justify-center bg-bambu-dark/80">
        <div class="text-center">
          <Loader2 class="w-8 h-8 animate-spin text-bambu-green mx-auto mb-2" />
          <p class="text-bambu-gray text-sm">Loading G-code...</p>
        </div>
      </div>{/if}

    {#if notSliced}<div class="absolute inset-0 flex items-center justify-center bg-bambu-dark/80">
        <div class="text-center max-w-sm px-4">
          <FileWarning class="w-12 h-12 text-bambu-gray mx-auto mb-3" />
          <p class="text-white font-medium mb-2">G-code not available</p>
          <p class="text-bambu-gray text-sm">
            This file hasn't been sliced yet. G-code preview is only available after slicing in Bambu Studio
            or Orca Slicer.
          </p>
        </div>
      </div>{/if}

    {#if error && !notSliced}<div class="absolute inset-0 flex items-center justify-center bg-bambu-dark/80">
        <div class="text-center text-red-400">
          <p class="text-sm">{error}</p>
        </div>
      </div>{/if}
  </div>

  {#if !loading && !error && !notSliced && totalLayers > 0}
    {#if studio}
      <div class="layers">
        <span>{currentLayer} / {totalLayers}</span>
        <input aria-label="Layer" type="range" min="1" max={totalLayers} value={currentLayer}
          oninput={event => handleLayerChange(event.currentTarget.valueAsNumber)} />
        <button type="button" onclick={() => handleLayerChange(1)}>First layer</button>
        <button type="button" onclick={() => handleLayerChange(totalLayers)}>All</button>
      </div>
    {:else}<div class="mt-4 px-2">
      <div class="flex items-center gap-3">
        <Layers class="w-4 h-4 text-bambu-gray flex-shrink-0" />

        <button
          onclick={() => handleLayerChange(currentLayer - 1)}
          disabled={currentLayer <= 1}
          class="p-1 rounded hover:bg-bambu-dark-tertiary disabled:opacity-30 disabled:cursor-not-allowed"
        >
          <ChevronLeft class="w-4 h-4" />
        </button>

        <input
          type="range"
          min={1}
          max={totalLayers}
          value={currentLayer}
          oninput={(event) => handleLayerChange(event.currentTarget.valueAsNumber)}
          class="flex-1 h-2 bg-bambu-dark-tertiary rounded-lg appearance-none cursor-pointer accent-bambu-green"
        />

        <button
          onclick={() => handleLayerChange(currentLayer + 1)}
          disabled={currentLayer >= totalLayers}
          class="p-1 rounded hover:bg-bambu-dark-tertiary disabled:opacity-30 disabled:cursor-not-allowed"
        >
          <ChevronRight class="w-4 h-4" />
        </button>

        <span class="text-sm text-bambu-gray min-w-[80px] text-right">
          {currentLayer} / {totalLayers}
        </span>
      </div>
    </div>{/if}
  {/if}
</div>
<style>
  .layers { position:absolute; right:10px; top:50%; transform:translateY(-50%); display:flex;
    flex-direction:column; align-items:center; padding:10px 6px 0; background:#181e24ed; border-radius:12px;
    font-size:11px; gap:5px; max-height:80%; overflow:auto }
  .layers input { writing-mode:vertical-lr; direction:rtl; height:170px; min-height:50px; width:32px; accent-color:var(--mint) }
  .layers button { min-height:36px; color:var(--mint) }
</style>
