<script lang="ts">
  import { backdrop } from './dom';

  import { X, Loader2, FileText, CheckSquare, Box } from '@lucide/svelte';
  import { api } from '../../../api/client';
  import Button from '../../Button.svelte';
  import ModelViewer from '../files/ModelViewer.svelte';
  import GcodeViewer from '../files/GcodeViewer.svelte';
  import { type PlateMetadata } from '../../../types/plates';
  import { type PrinterViewerTab, type PrinterFileViewerModalProps } from './FileManagerModalData';
  import { untrack } from 'svelte';

  let { printerId, filePath, filename, onClose }: PrinterFileViewerModalProps = $props();
  let activeTab = $state.raw<PrinterViewerTab | null>(null);
  let plates = $state.raw<PlateMetadata[]>([]);
  let platesLoading = $state.raw(false);
  let selectedPlateId = $state.raw<number | null>(null);
  const ext = $derived(filename.toLowerCase().split('.').pop() || '');
  const hasModel = $derived(ext === '3mf' || ext === 'stl');
  const hasGcode = $derived(ext === 'gcode' || ext === '3mf');
  $effect(() => {
    void [hasModel, hasGcode];
    return untrack(() => {
      activeTab = hasModel ? '3d' : hasGcode ? 'gcode' : null;
    });
  });
  $effect(() => {
    void [filePath, hasModel, printerId];
    return untrack(() => {
      plates = [];
      selectedPlateId = null;
      if (!hasModel) return;
      platesLoading = true;
      api
        .getPrinterFilePlates(printerId, filePath)
        .then((data) => (plates = data.plates || []))
        .catch(() => (plates = []))
        .finally(() => (platesLoading = false));
    });
  });
  const hasMultiplePlates = $derived(plates.length > 1);
  const selectedPlate = $derived(
    selectedPlateId == null ? null : (plates.find((plate) => plate.index === selectedPlateId) ?? null),
  );
</script>

<div class="fixed inset-0 bg-black/70 flex items-center justify-center z-50 p-6" use:backdrop={onClose}>
  <div
    role="dialog"
    aria-modal="true"
    tabindex="-1"
    class="bg-bambu-dark-secondary rounded-xl border border-bambu-dark-tertiary w-full max-w-4xl h-[80vh] flex flex-col"
  >
    <div class="flex items-center justify-between px-6 py-4 border-b border-bambu-dark-tertiary">
      <h2 class="text-lg font-semibold text-white truncate flex-1 mr-4">{filename}</h2>
      <Button variant="ghost" size="sm" onclick={onClose}>
        <X class="w-5 h-5" />
      </Button>
    </div>

    <div class="flex border-b border-bambu-dark-tertiary">
      <button
        onclick={() => hasModel && (activeTab = '3d')}
        disabled={!hasModel}
        class={`flex items-center gap-2 px-6 py-3 text-sm font-medium transition-colors ${activeTab === '3d' ? 'text-bambu-green border-b-2 border-bambu-green' : hasModel ? 'text-bambu-gray hover:text-white' : 'text-bambu-gray/30 cursor-not-allowed'}`}
      >
        <Box class="w-4 h-4" />
        3D Model
        {#if !hasModel}<span class="text-xs">(not available)</span>{/if}
      </button>
      <button
        onclick={() => hasGcode && (activeTab = 'gcode')}
        disabled={!hasGcode}
        class={`flex items-center gap-2 px-6 py-3 text-sm font-medium transition-colors ${activeTab === 'gcode' ? 'text-bambu-green border-b-2 border-bambu-green' : hasGcode ? 'text-bambu-gray hover:text-white' : 'text-bambu-gray/30 cursor-not-allowed'}`}
      >
        <FileText class="w-4 h-4" />
        G-code Preview
        {#if !hasGcode}<span class="text-xs">(not sliced)</span>{/if}
      </button>
    </div>

    <div class="flex-1 overflow-hidden p-4">
      {#if activeTab === '3d' && hasModel}<div class="w-full h-full flex flex-col gap-3">
          {#if hasMultiplePlates}<div class="rounded-lg border border-bambu-dark-tertiary bg-bambu-dark p-3">
              <div class="flex items-center gap-2 text-sm text-bambu-gray mb-2">
                <Box class="w-4 h-4" />
                Plates
                {#if platesLoading}<Loader2 class="w-3 h-3 animate-spin" />{/if}
              </div>
              <div class="grid grid-cols-2 md:grid-cols-3 gap-2">
                <button
                  type="button"
                  onclick={() => (selectedPlateId = null)}
                  class={`flex items-center gap-2 rounded-lg border p-2 text-left transition-colors ${selectedPlateId == null ? 'border-bambu-green bg-bambu-green/10' : 'border-bambu-dark-tertiary bg-bambu-dark-secondary hover:border-bambu-gray'}`}
                >
                  <div class="w-10 h-10 rounded bg-bambu-dark-tertiary flex items-center justify-center">
                    <Box class="w-5 h-5 text-bambu-gray" />
                  </div>
                  <div class="min-w-0 flex-1">
                    <p class="text-sm text-white font-medium truncate">All Plates</p>
                    <p class="text-xs text-bambu-gray truncate">
                      {plates.length} plate{plates.length !== 1 ? 's' : ''}
                    </p>
                  </div>
                  {#if selectedPlateId == null}<CheckSquare
                      class="w-4 h-4 text-bambu-green flex-shrink-0"
                    />{/if}
                </button>
                {#each plates as plate (plate.index)}
                  <button
                    type="button"
                    onclick={() => (selectedPlateId = plate.index)}
                    class={`flex items-center gap-2 rounded-lg border p-2 text-left transition-colors ${selectedPlateId === plate.index ? 'border-bambu-green bg-bambu-green/10' : 'border-bambu-dark-tertiary bg-bambu-dark-secondary hover:border-bambu-gray'}`}
                  >
                    {#if plate.has_thumbnail}<img
                        src={api.getPrinterFilePlateThumbnail(printerId, plate.index, filePath)}
                        alt={`Plate ${plate.index}`}
                        class="w-10 h-10 rounded object-cover bg-bambu-dark-tertiary"
                      />{:else}<div
                        class="w-10 h-10 rounded bg-bambu-dark-tertiary flex items-center justify-center"
                      >
                        <Box class="w-5 h-5 text-bambu-gray" />
                      </div>{/if}
                    <div class="min-w-0 flex-1">
                      <p class="text-sm text-white font-medium truncate">
                        {plate.name || `Plate ${plate.index}`}
                      </p>
                      <p class="text-xs text-bambu-gray truncate">
                        {plate.objects.length > 0
                          ? plate.objects.slice(0, 2).join(', ') + (plate.objects.length > 2 ? '…' : '')
                          : `${plate.filaments.length} filament${plate.filaments.length !== 1 ? 's' : ''}`}
                      </p>
                    </div>
                    {#if selectedPlateId === plate.index}<CheckSquare
                        class="w-4 h-4 text-bambu-green flex-shrink-0"
                      />{/if}
                  </button>
                {/each}
              </div>
              {#if selectedPlate}<div class="mt-3 text-xs text-bambu-gray flex flex-wrap gap-x-4 gap-y-1">
                  <span>Plate {selectedPlate.index}</span>
                  {#if selectedPlate.print_time_seconds != null}<span>
                      ETA {Math.round(selectedPlate.print_time_seconds / 60)} min
                    </span>{/if}
                  {#if selectedPlate.filament_used_grams != null}<span>
                      {selectedPlate.filament_used_grams.toFixed(1)} g
                    </span>{/if}
                  {#if selectedPlate.filaments.length > 0}<span>
                      {selectedPlate.filaments.length} filament{selectedPlate.filaments.length !== 1
                        ? 's'
                        : ''}
                    </span>{/if}
                </div>{/if}
            </div>{/if}
          <div class="flex-1">
            <ModelViewer
              url={api.getPrinterFileDownloadUrl(printerId, filePath)}
              fileType={ext}
              {selectedPlateId}
              className="w-full h-full"
            />
          </div>
        </div>{:else}{#if activeTab === 'gcode' && hasGcode}<GcodeViewer
            gcodeUrl={api.getPrinterFileGcodeUrl(printerId, filePath)}
            className="w-full h-full"
          />{:else}<div class="w-full h-full flex items-center justify-center text-bambu-gray">
            No preview available for this file
          </div>{/if}{/if}
    </div>
  </div>
</div>
