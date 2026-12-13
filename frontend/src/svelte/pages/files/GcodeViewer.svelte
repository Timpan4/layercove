<script lang="ts">
  import { Loader2, Layers, ChevronLeft, ChevronRight, FileWarning } from '@lucide/svelte';
  import { WebGLPreview } from 'gcode-preview';
  import { getAuthToken } from '../../../api/client';
  interface GcodeViewerProps {
    gcodeUrl: string;
    buildVolume?: { x: number; y: number; z: number; origin?: [number, number] };
    showBuildPlate?: boolean;
    filamentColors?: string[];
    className?: string;
  }
  let {
    gcodeUrl,
    buildVolume = { x: 256, y: 256, z: 256 },
    showBuildPlate = true,
    filamentColors,
    className = '',
  }: GcodeViewerProps = $props();
  let canvasRef = $state<HTMLCanvasElement | null>(null);
  let previewRef: WebGLPreview | null = null;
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

    // Set canvas size before creating preview
    const rect = canvas.parentElement?.getBoundingClientRect();
    if (rect) {
      canvas.width = rect.width;
      canvas.height = rect.height;
    }

    // Use extrusionColor as array for multi-tool support
    // Index in array = tool number
    const hasMultiColor = filamentColors && filamentColors.length > 1;
    const primaryColor = filamentColors?.[0] || '#00ae42';

    // Create preview
    let preview: WebGLPreview;
    try {
      preview = new WebGLPreview({
        canvas,
        ...(showBuildPlate ? { buildVolume } : {}),
        backgroundColor: 0x1a1a1a,
        // Pass full color array - library uses index as tool number
        extrusionColor: hasMultiColor ? filamentColors : primaryColor,
        disableGradient: true,
        lineHeight: 0.2,
        lineWidth: 2,
        renderTravel: false,
        renderExtrusion: true,
      });
    } catch (err) {
      error = err instanceof Error ? err.message : String(err);
      loading = false;
      return;
    }

    // gcode-preview centers a zero-origin bed. Translate only rendered layer
    // groups for nonzero machine origins, including subsequent layer-slider renders.
    const render = preview.render.bind(preview);
    preview.render = () => {
      render();
      for (const group of preview.scene.children) {
        if (group.name === 'allLayers') {
          group.position.x -= buildVolume.origin?.[0] ?? 0;
          group.position.z += buildVolume.origin?.[1] ?? 0;
        }
      }
      preview.renderer.render(preview.scene, preview.camera);
    };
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
            if (data.detail?.includes('sliced')) {
              notSliced = true;
              throw new Error('not_sliced');
            }
          }
          throw new Error('Failed to load G-code');
        }
        return response.text();
      })
      .then((gcode) => {
        if (abort.signal.aborted) return;
        // The gcode-preview library only supports T0-T7
        // We need to remap higher tool numbers to fit within this range
        // First, find all unique tool numbers used
        const toolNumbers = new Set<number>();
        const toolRegex = /^(\s*)T(\d+)(\s*;.*)?$/gim;
        let match;
        while ((match = toolRegex.exec(gcode)) !== null) {
          const toolNum = parseInt(match[2], 10);
          if (toolNum <= 15) {
            // Valid tool, not a special command
            toolNumbers.add(toolNum);
          }
        }

        // Create a mapping from original tool numbers to 0-7 range
        const toolMapping = new Map<number, number>();
        const sortedTools = Array.from(toolNumbers).sort((a, b) => a - b);
        sortedTools.forEach((tool, index) => {
          toolMapping.set(tool, index % 8); // Map to 0-7
        });

        // Build remapped color array based on the mapping
        const remappedColors: string[] = [];
        sortedTools.forEach((originalTool, index) => {
          const color = filamentColors?.[originalTool] || '#00ae42';
          remappedColors[index % 8] = color;
        });

        // Process gcode: filter special commands and remap tool numbers
        const cleanedGcode = gcode
          .split('\n')
          .map((line) => {
            const match = line.match(/^(\s*)T(\d+)(\s*;.*)?$/i);
            if (match) {
              const toolNum = parseInt(match[2], 10);
              if (toolNum > 15) {
                // Filter out Bambu special commands (T255, T1000, T65535, etc.)
                return `; FILTERED: ${line.trim()}`;
              }
              // Remap tool number to 0-7 range
              const mappedTool = toolMapping.get(toolNum) ?? 0;
              return `${match[1]}T${mappedTool}${match[3] || ''}`;
            }
            return line;
          })
          .join('\n');

        // Update colors for the preview using the remapped array
        if (remappedColors.length > 0) {
          (preview as unknown as { extrusionColor: string[] }).extrusionColor = remappedColors;
        }

        preview.processGCode(cleanedGcode);

        const layers = preview.layers?.length || 0;
        totalLayers = layers;
        currentLayer = layers;

        preview.render();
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
    const handleResize = () => {
      if (canvas.parentElement && previewRef) {
        const newRect = canvas.parentElement.getBoundingClientRect();
        if (newRect.width === 0 || newRect.height === 0) return;
        canvas.width = newRect.width;
        canvas.height = newRect.height;
        previewRef.resize();
      }
    };

    const resizeObserver = new ResizeObserver(handleResize);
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
        previewRef.endLayer = newLayer;
        previewRef.render();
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

  {#if !loading && !error && !notSliced && totalLayers > 0}<div class="mt-4 px-2">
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
</div>
