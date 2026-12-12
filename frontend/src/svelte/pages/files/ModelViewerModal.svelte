<script lang="ts">
  import {
    X,
    ExternalLink,
    Box,
    Code2,
    Cog,
    Loader2,
    Layers,
    Check,
    Maximize2,
    Minimize2,
  } from '@lucide/svelte';
  import { t } from '../../i18n';
  import Button from '../../Button.svelte';
  import { dialog } from './dialog';
  import { api, withMediaToken } from '../../../api/client';
  import { openInSlicer } from '../../../utils/slicer';
  import type {
    PlateMetadata,
    ArchivePlatesResponse,
    LibraryFilePlatesResponse,
  } from '../../../types/plates';
  import { resource } from './resource.svelte';

  type ViewTab = '3d' | 'gcode';

  interface ModelViewerModalProps {
    archiveId?: number;
    libraryFileId?: number;
    title: string;
    fileType?: string;
    onClose: () => void;
    // When the slicer API is enabled, use the caller's in-app slicing action.
    onSliceWithBambuddy?: () => void;
    sliceActionLabel?: string;
  }

  interface Capabilities {
    has_model: boolean;
    has_gcode: boolean;
    has_source: boolean;
    build_volume: { x: number; y: number; z: number };
    filament_colors: string[];
  }
  let {
    archiveId,
    libraryFileId,
    title,
    fileType,
    onClose,
    onSliceWithBambuddy,
    sliceActionLabel,
  }: ModelViewerModalProps = $props();
  const settingsQuery = resource(api.getSettings);
  const settings = $derived(settingsQuery.data);
  const preferredSlicer = $derived(settings?.open_in_slicer || settings?.preferred_slicer || 'bambu_studio');
  const isLibrary = $derived(libraryFileId != null);
  const format = $derived(fileType?.toLowerCase() ?? '');
  const isProject = $derived(format === '3mf' || format === 'gcode.3mf');
  const archiveCaps = resource(() =>
    archiveId && !isLibrary ? api.getArchiveCapabilities(archiveId) : undefined,
  );
  const capabilities = $derived.by((): Capabilities | null => {
    if (!isLibrary && !archiveId) return null;
    if (!isLibrary && archiveCaps.data) return archiveCaps.data;
    // Archive capability failures fall back to a model-only preview.
    return {
      has_model: !isLibrary || isProject || format === 'stl',
      has_gcode: isLibrary && (isProject || format === 'gcode'),
      has_source: false,
      build_volume: { x: 256, y: 256, z: 256 },
      filament_colors: [],
    };
  });
  const loading = $derived(!isLibrary && archiveCaps.loading);
  let activeTab = $derived<ViewTab | null>(
    capabilities?.has_model ? '3d' : capabilities?.has_gcode ? 'gcode' : null,
  );
  const plateList = resource<ArchivePlatesResponse | LibraryFilePlatesResponse>(() =>
    isLibrary
      ? libraryFileId && isProject
        ? api.getLibraryFilePlates(libraryFileId)
        : undefined
      : archiveId
        ? api.getArchivePlates(archiveId)
        : undefined,
  );
  const platesLoading = $derived(plateList.loading);
  const platesData = $derived(plateList.data);
  let selectedPlateId = $state<number | null>(null);
  let platePage = $state(0);
  let isFullscreen = $state(false);

  let platePanelHeight = $state<number | null>(null);
  let isDraggingDivider = $state(false);
  let hasCustomSplit = $state(false);
  let splitContainerRef = $state<HTMLDivElement>();
  let platesPanelRef = $state<HTMLDivElement>();
  const dividerHeight = 10;
  const minPlateHeight = 160;
  const minViewerPx = 240;
  const minViewerRatio = 0.35;
  const plates = $derived(platesData?.plates ?? []);
  const hasMultiplePlates = $derived((platesData?.is_multi_plate ?? false) && plates.length > 1);
  const splitFullscreen = $derived(isFullscreen && hasMultiplePlates);
  const selectedPlate = $derived(
    selectedPlateId == null ? null : (plates.find((plate) => plate.index === selectedPlateId) ?? null),
  );
  const getPlateObjectCount = (plate: PlateMetadata): number =>
    plate.object_count ?? plate.objects?.length ?? 0;
  const totalObjectCount = $derived(plates.reduce((sum, plate) => sum + getPlateObjectCount(plate), 0));
  const selectedObjectCount = $derived(selectedPlate ? getPlateObjectCount(selectedPlate) : totalObjectCount);
  const objectCountLabel = $derived(
    selectedPlate
      ? $t('modelViewer.plateNumber', { number: selectedPlate.index })
      : $t('modelViewer.allPlates'),
  );
  const hasObjectCount = $derived(plates.length > 0);
  let platesGridRef = $state<HTMLDivElement>();
  let platesViewportRef = $state<HTMLDivElement>();
  let platesPerPage = $state(10);
  let plateColumns = $state(3);
  const shouldPaginatePlates = $derived(plates.length > platesPerPage);
  const totalPlatePages = $derived(Math.max(1, Math.ceil(plates.length / platesPerPage)));
  const pagedPlates = $derived(
    shouldPaginatePlates ? plates.slice(platePage * platesPerPage, (platePage + 1) * platesPerPage) : plates,
  );
  const start = $derived(Math.max(0, Math.min(platePage - 2, totalPlatePages - 5)));
  const end = $derived(Math.min(totalPlatePages, start + 5));
  const pages = $derived(Array.from({ length: end - start }, (_, i) => start + i));
  $effect(() => {
    if (!splitFullscreen) {
      platesPerPage = 10;
      plateColumns = 3;
      return;
    }
    const grid = platesGridRef;
    const viewport = platesViewportRef;
    if (!grid || !viewport) return;
    let rafId = 0;
    const updateLayout = () => {
      const availableWidth = viewport.clientWidth;
      const minButtonWidth = 210;
      const computedCols = Math.floor(availableWidth / minButtonWidth);
      const nextCols = Math.max(3, Math.min(5, computedCols || 3));
      plateColumns = nextCols;

      const computed = window.getComputedStyle(grid);
      const rowGap = Number.parseFloat(computed.rowGap || '0');
      const firstItem = grid.querySelector<HTMLElement>('button');
      const rowHeight = firstItem?.getBoundingClientRect().height ?? 44;
      const availableHeight = viewport.clientHeight;
      const rows = Math.max(1, Math.floor((availableHeight + rowGap) / (rowHeight + rowGap)));
      const maxSlots = rows * nextCols;
      const nextPerPage = Math.max(1, maxSlots - 1);
      platesPerPage = nextPerPage;
    };
    const scheduleUpdate = () => {
      if (rafId) cancelAnimationFrame(rafId);
      rafId = requestAnimationFrame(updateLayout);
    };
    scheduleUpdate();
    const resizeObserver = new ResizeObserver(scheduleUpdate);
    resizeObserver.observe(viewport);
    resizeObserver.observe(grid);
    return () => {
      if (rafId) cancelAnimationFrame(rafId);
      resizeObserver.disconnect();
    };
  });

  $effect(() => {
    if (!shouldPaginatePlates) {
      platePage = 0;
      return;
    }
    if (platePage >= totalPlatePages) platePage = totalPlatePages - 1;
  });

  $effect(() => {
    if (!shouldPaginatePlates || selectedPlateId == null) return;
    const selectedIndex = plates.findIndex((plate) => plate.index === selectedPlateId);
    if (selectedIndex < 0) return;
    const nextPage = Math.floor(selectedIndex / platesPerPage);
    platePage = nextPage;
  });

  $effect(() => {
    if (!splitFullscreen) {
      platePanelHeight = null;
      hasCustomSplit = false;
      return;
    }
    if (hasCustomSplit) return;
    const container = splitContainerRef;
    const panel = platesPanelRef;
    if (!container || !panel) return;
    const containerHeight = container.clientHeight;
    if (!containerHeight) return;
    const minViewerHeight = Math.max(minViewerPx, containerHeight * minViewerRatio);
    const maxPlateHeight = Math.max(minPlateHeight, containerHeight - dividerHeight - minViewerHeight);
    const desiredHeight = Math.min(panel.scrollHeight, maxPlateHeight);
    platePanelHeight = Math.max(minPlateHeight, desiredHeight);
  });

  $effect(() => {
    if (!isDraggingDivider) return;
    const handleMouseMove = (event: MouseEvent) => {
      const container = splitContainerRef;
      if (!container) return;
      const rect = container.getBoundingClientRect();
      const containerHeight = rect.height;
      if (!containerHeight) return;
      const minViewerHeight = Math.max(minViewerPx, containerHeight * minViewerRatio);
      const maxPlateHeight = Math.max(minPlateHeight, containerHeight - dividerHeight - minViewerHeight);
      const nextHeight = Math.min(maxPlateHeight, Math.max(minPlateHeight, event.clientY - rect.top));
      platePanelHeight = nextHeight;
    };
    const handleMouseUp = () => {
      isDraggingDivider = false;
      hasCustomSplit = true;
    };
    document.addEventListener('mousemove', handleMouseMove);
    document.addEventListener('mouseup', handleMouseUp);
    document.body.style.cursor = 'row-resize';
    document.body.style.userSelect = 'none';

    return () => {
      document.removeEventListener('mousemove', handleMouseMove);
      document.removeEventListener('mouseup', handleMouseUp);
      document.body.style.cursor = '';
      document.body.style.userSelect = '';
    };
  });
  const canOpenInSlicer = $derived(isLibrary ? format === '3mf' : Boolean(archiveId));
  const useBambuddySlicer = $derived(
    isLibrary &&
      settings?.use_slicer_api &&
      onSliceWithBambuddy &&
      ['3mf', 'stl', 'step', 'stp'].includes(format),
  );
  const handleOpenInSlicer = async () => {
    if (!canOpenInSlicer) return;
    const filename = title || 'model';
    try {
      if (isLibrary) {
        const { token } = await api.createLibrarySlicerToken(libraryFileId!);
        const path = api.getLibrarySlicerDownloadUrl(libraryFileId!, token, filename);
        openInSlicer(`${window.location.origin}${path}`, preferredSlicer);
      } else {
        const { token } = await api.createArchiveSlicerToken(archiveId!);
        const path = api.getArchiveSlicerDownloadUrl(archiveId!, token, filename);
        openInSlicer(`${window.location.origin}${path}`, preferredSlicer);
      }
    } catch {
      // Fallback to direct URL (works when auth is disabled)
      if (isLibrary) {
        const downloadUrl = `${window.location.origin}${api.getLibraryFileDownloadUrl(libraryFileId!)}`;
        openInSlicer(downloadUrl, preferredSlicer);
      } else {
        const downloadUrl = `${window.location.origin}${api.getArchiveForSlicer(archiveId!, filename)}`;
        openInSlicer(downloadUrl, preferredSlicer);
      }
    }
  };
</script>

<div
  class={`fixed inset-0 bg-black/70 flex items-center justify-center z-50 ${isFullscreen ? 'p-0' : 'p-2 sm:p-8'}`}
  role="presentation"
  onclick={(event) => {
    if (event.target === event.currentTarget) onClose();
  }}
>
  <div
    use:dialog={{ close: onClose }}
    role="dialog"
    aria-modal="true"
    aria-labelledby="model-viewer-title"
    tabindex={-1}
    class={`bg-bambu-dark-secondary border border-bambu-dark-tertiary w-full flex flex-col ${
      isFullscreen ? 'h-full max-w-none rounded-none' : 'h-[80vh] max-w-4xl rounded-xl'
    }`}
  >
    <div
      class="flex flex-wrap gap-y-2 items-center justify-between px-3 sm:px-6 py-4 border-b border-bambu-dark-tertiary"
    >
      <div class="flex items-center gap-3 min-w-0 w-full sm:flex-1 sm:mr-4">
        <h2 id="model-viewer-title" class="text-lg font-semibold text-white truncate">{title}</h2>
        {#if hasObjectCount}<span
            class="text-xs text-bambu-gray bg-bambu-dark-tertiary/70 px-2 py-1 rounded whitespace-nowrap"
          >
            {objectCountLabel}: {$t('modelViewer.objectCount', { count: selectedObjectCount })}
          </span>{/if}
      </div>
      <div class="flex items-center gap-2">
        {#if useBambuddySlicer}<Button variant="secondary" size="sm" onclick={onSliceWithBambuddy}>
            <Cog class="w-4 h-4" />
            {sliceActionLabel ?? $t('slice.action')}
          </Button>{:else}<Button
            variant="secondary"
            size="sm"
            onclick={handleOpenInSlicer}
            disabled={!canOpenInSlicer}
          >
            <ExternalLink class="w-4 h-4" />
            {$t('modelViewer.openInSlicer')}
          </Button>{/if}
        <Button
          variant="secondary"
          size="sm"
          onclick={() => (isFullscreen = !isFullscreen)}
          title={isFullscreen ? 'Exit fullscreen' : 'Enter fullscreen'}
        >
          {#if isFullscreen}<Minimize2 class="w-4 h-4" />{:else}<Maximize2 class="w-4 h-4" />{/if}
        </Button>
        <Button variant="ghost" size="sm" onclick={onClose} aria-label={$t('modelViewer.closePreview')}>
          <X class="w-5 h-5" />
        </Button>
      </div>
    </div>

    {#if capabilities}<div class="flex border-b border-bambu-dark-tertiary">
        <button
          onclick={() => capabilities?.has_model && (activeTab = '3d')}
          disabled={!capabilities.has_model}
          class={`flex items-center gap-2 px-6 py-3 text-sm font-medium transition-colors ${
            activeTab === '3d'
              ? 'text-bambu-green border-b-2 border-bambu-green'
              : capabilities.has_model
                ? 'text-bambu-gray hover:text-white'
                : 'text-bambu-gray/30 cursor-not-allowed'
          }`}
        >
          <Box class="w-4 h-4" />
          {$t('modelViewer.tabs.model')}
          {#if !capabilities.has_model}<span class="text-xs">({$t('modelViewer.notAvailable')})</span>{/if}
        </button>
        <button
          onclick={() => capabilities?.has_gcode && (activeTab = 'gcode')}
          disabled={!capabilities.has_gcode}
          class={`flex items-center gap-2 px-6 py-3 text-sm font-medium transition-colors ${
            activeTab === 'gcode'
              ? 'text-bambu-green border-b-2 border-bambu-green'
              : capabilities.has_gcode
                ? 'text-bambu-gray hover:text-white'
                : 'text-bambu-gray/30 cursor-not-allowed'
          }`}
        >
          <Code2 class="w-4 h-4" />
          {$t('modelViewer.tabs.gcode')}
          {#if !capabilities.has_gcode}<span class="text-xs">({$t('modelViewer.notSliced')})</span>{/if}
        </button>
      </div>{/if}

    <div class="flex-1 overflow-hidden p-4">
      {#if loading}<div class="w-full h-full flex items-center justify-center">
          <Loader2 class="w-8 h-8 animate-spin text-bambu-green" />
        </div>{:else}{#if activeTab === '3d' && capabilities}<div
            bind:this={splitContainerRef}
            class={`w-full h-full flex flex-col ${splitFullscreen ? 'gap-0 min-h-0' : 'gap-3'}`}
          >
            {#if hasMultiplePlates}<div
                bind:this={platesPanelRef}
                style:height={splitFullscreen && platePanelHeight != null
                  ? platePanelHeight + 'px'
                  : undefined}
                class={`rounded-lg border border-bambu-dark-tertiary bg-bambu-dark p-3 ${splitFullscreen ? 'flex flex-col shrink-0' : 'max-h-[45%] overflow-y-auto'}`}
              >
                <div class="flex items-center gap-2 text-sm text-bambu-gray mb-2">
                  <Layers class="w-4 h-4" />
                  {$t('modelViewer.plates')}
                  {#if platesLoading}<Loader2 class="w-3 h-3 animate-spin" />{/if}
                </div>
                <div class={splitFullscreen ? 'flex flex-col min-h-0 flex-1' : undefined}>
                  <div
                    bind:this={platesViewportRef}
                    class={splitFullscreen ? 'min-h-0 overflow-hidden pr-1 flex-1' : undefined}
                  >
                    <div
                      bind:this={platesGridRef}
                      class={splitFullscreen ? 'grid gap-2' : 'grid grid-cols-2 md:grid-cols-3 gap-2'}
                      style:grid-template-columns={splitFullscreen
                        ? `repeat(${plateColumns}, minmax(0, 1fr))`
                        : undefined}
                    >
                      <button
                        type="button"
                        onclick={() => (selectedPlateId = null)}
                        class={`flex items-center rounded-lg border text-left transition-colors ${
                          splitFullscreen ? 'gap-1.5 p-1.5 w-full' : 'gap-2 p-2'
                        } ${
                          selectedPlateId == null
                            ? 'border-bambu-green bg-bambu-green/10'
                            : 'border-bambu-dark-tertiary bg-bambu-dark-secondary hover:border-bambu-gray'
                        }`}
                      >
                        <div
                          class={`rounded bg-bambu-dark-tertiary flex items-center justify-center ${
                            splitFullscreen ? 'w-8 h-8' : 'w-10 h-10'
                          }`}
                        >
                          <Layers class={`${splitFullscreen ? 'w-4 h-4' : 'w-5 h-5'} text-bambu-gray`} />
                        </div>
                        <div class="min-w-0 flex-1">
                          <p
                            class={`${splitFullscreen ? 'text-xs' : 'text-sm'} text-white font-medium truncate`}
                          >
                            {$t('modelViewer.allPlates')}
                          </p>
                          <p
                            class={`${splitFullscreen ? 'text-[10px]' : 'text-xs'} text-bambu-gray truncate`}
                          >
                            {$t('modelViewer.plateCount', { count: plates.length })}
                          </p>
                        </div>
                        {#if selectedPlateId == null}<Check
                            class={`${splitFullscreen ? 'w-3.5 h-3.5' : 'w-4 h-4'} text-bambu-green flex-shrink-0`}
                          />{/if}
                      </button>
                      {#each pagedPlates as plate (plate.index)}
                        <button
                          type="button"
                          onclick={() => (selectedPlateId = plate.index)}
                          class={`flex items-center rounded-lg border text-left transition-colors ${
                            splitFullscreen ? 'gap-1.5 p-1.5 w-full' : 'gap-2 p-2'
                          } ${
                            selectedPlateId === plate.index
                              ? 'border-bambu-green bg-bambu-green/10'
                              : 'border-bambu-dark-tertiary bg-bambu-dark-secondary hover:border-bambu-gray'
                          }`}
                        >
                          {#if plate.has_thumbnail && plate.thumbnail_url}<img
                              src={withMediaToken(plate.thumbnail_url)}
                              alt={`Plate ${plate.index}`}
                              class={`${splitFullscreen ? 'w-8 h-8' : 'w-10 h-10'} rounded object-cover bg-bambu-dark-tertiary`}
                            />{:else}<div
                              class={`rounded bg-bambu-dark-tertiary flex items-center justify-center ${
                                splitFullscreen ? 'w-8 h-8' : 'w-10 h-10'
                              }`}
                            >
                              <Layers class={`${splitFullscreen ? 'w-4 h-4' : 'w-5 h-5'} text-bambu-gray`} />
                            </div>{/if}
                          <div class="min-w-0 flex-1">
                            <p
                              class={`${splitFullscreen ? 'text-xs' : 'text-sm'} text-white font-medium truncate`}
                            >
                              {plate.name || $t('modelViewer.plateNumber', { number: plate.index })}
                            </p>
                            <p
                              class={`${splitFullscreen ? 'text-[10px]' : 'text-xs'} text-bambu-gray truncate`}
                            >
                              {$t('modelViewer.objectCount', {
                                count: plate.object_count ?? plate.objects?.length ?? 0,
                              })}
                            </p>
                          </div>
                          {#if selectedPlateId === plate.index}<Check
                              class={`${splitFullscreen ? 'w-3.5 h-3.5' : 'w-4 h-4'} text-bambu-green flex-shrink-0`}
                            />{/if}
                        </button>
                      {/each}
                    </div>
                  </div>
                  {#if selectedPlate || shouldPaginatePlates}<div
                      class="mt-auto pt-3 flex items-center gap-4 text-xs text-bambu-gray overflow-x-auto"
                    >
                      {#if selectedPlate}<div class="flex items-center gap-3 whitespace-nowrap">
                          <span>{$t('modelViewer.plateNumber', { number: selectedPlate.index })}</span>
                          {#if selectedPlate.print_time_seconds != null}<span>
                              {$t('modelViewer.eta', {
                                minutes: Math.round(selectedPlate.print_time_seconds / 60),
                              })}
                            </span>{/if}
                          {#if selectedPlate.filament_used_grams != null}<span>
                              {selectedPlate.filament_used_grams.toFixed(1)} g
                            </span>{/if}
                          {#if selectedPlate.filaments.length > 0}<span>
                              {$t('modelViewer.filamentCount', { count: selectedPlate.filaments.length })}
                            </span>{/if}
                        </div>{/if}
                      {#if shouldPaginatePlates}<div
                          class={`flex items-center gap-2 whitespace-nowrap ${selectedPlate ? 'ml-auto' : ''}`}
                        >
                          <span>
                            {$t('modelViewer.pagination.pageOf', {
                              current: platePage + 1,
                              total: totalPlatePages,
                            })}
                          </span>
                          <div class="flex items-center gap-1">
                            <button
                              type="button"
                              onclick={() => (platePage = Math.max(platePage - 1, 0))}
                              disabled={platePage === 0}
                              class={`px-2 py-1 rounded border text-xs ${
                                platePage === 0
                                  ? 'border-bambu-dark-tertiary text-bambu-gray/40 cursor-not-allowed'
                                  : 'border-bambu-dark-tertiary text-bambu-gray hover:text-white hover:border-bambu-gray'
                              }`}
                            >
                              {$t('modelViewer.pagination.prev')}
                            </button>

                            {#if start > 0}<button
                                type="button"
                                onclick={() => (platePage = 0)}
                                class={`px-2 py-1 rounded border text-xs ${
                                  platePage === 0
                                    ? 'border-bambu-green text-bambu-green'
                                    : 'border-bambu-dark-tertiary text-bambu-gray hover:text-white hover:border-bambu-gray'
                                }`}
                              >
                                1
                              </button>{/if}
                            {#if start > 1}<span class="px-1">…</span>{/if}
                            {#each pages as pageNumber (pageNumber)}
                              <button
                                type="button"
                                onclick={() => (platePage = pageNumber)}
                                class={`px-2 py-1 rounded border text-xs ${
                                  platePage === pageNumber
                                    ? 'border-bambu-green text-bambu-green'
                                    : 'border-bambu-dark-tertiary text-bambu-gray hover:text-white hover:border-bambu-gray'
                                }`}
                              >
                                {pageNumber + 1}
                              </button>
                            {/each}
                            {#if end < totalPlatePages - 1}<span class="px-1">…</span>{/if}
                            {#if end < totalPlatePages}<button
                                type="button"
                                onclick={() => (platePage = totalPlatePages - 1)}
                                class={`px-2 py-1 rounded border text-xs ${
                                  platePage === totalPlatePages - 1
                                    ? 'border-bambu-green text-bambu-green'
                                    : 'border-bambu-dark-tertiary text-bambu-gray hover:text-white hover:border-bambu-gray'
                                }`}
                              >
                                {totalPlatePages}
                              </button>{/if}

                            <button
                              type="button"
                              onclick={() => (platePage = Math.min(platePage + 1, totalPlatePages - 1))}
                              disabled={platePage >= totalPlatePages - 1}
                              class={`px-2 py-1 rounded border text-xs ${
                                platePage >= totalPlatePages - 1
                                  ? 'border-bambu-dark-tertiary text-bambu-gray/40 cursor-not-allowed'
                                  : 'border-bambu-dark-tertiary text-bambu-gray hover:text-white hover:border-bambu-gray'
                              }`}
                            >
                              {$t('modelViewer.pagination.next')}
                            </button>
                          </div>
                        </div>{/if}
                    </div>{/if}
                </div>
              </div>{/if}
            {#if splitFullscreen}<div
                role="presentation"
                onmousedown={(event) => {
                  event.preventDefault();
                  isDraggingDivider = true;
                  hasCustomSplit = true;
                }}
                class={`h-2 cursor-row-resize flex items-center justify-center ${
                  isDraggingDivider
                    ? 'bg-bambu-dark-tertiary'
                    : 'bg-bambu-dark-secondary/60 hover:bg-bambu-dark-tertiary'
                }`}
              >
                <div class="w-12 h-1 rounded-full bg-bambu-gray/50"></div>
              </div>{/if}
            <div class="flex-1 min-h-0">
              {#await import('./ModelViewer.svelte')}
                <Loader2 class="w-8 h-8 animate-spin text-bambu-green" />
              {:then { default: ModelViewer }}
                <ModelViewer
                  url={isLibrary
                    ? api.getLibraryFileDownloadUrl(libraryFileId!)
                    : capabilities.has_source
                      ? api.getSource3mfDownloadUrl(archiveId!)
                      : api.getArchiveDownload(archiveId!)}
                  {fileType}
                  buildVolume={capabilities.build_volume}
                  filamentColors={capabilities.filament_colors}
                  {selectedPlateId}
                  className="w-full h-full"
                />
              {:catch err}<p role="alert">{String(err)}</p>{/await}
            </div>
          </div>{:else}{#if activeTab === 'gcode' && capabilities}
            {#await import('./GcodeViewer.svelte')}
              <Loader2 class="w-8 h-8 animate-spin text-bambu-green" />
            {:then { default: GcodeViewer }}
              <GcodeViewer
                gcodeUrl={isLibrary
                  ? api.getLibraryFileGcodeUrl(libraryFileId!)
                  : api.getArchiveGcode(archiveId!)}
                filamentColors={capabilities.filament_colors}
                className="w-full h-full"
                buildVolume={capabilities.build_volume}
              />
            {:catch err}<p role="alert">{String(err)}</p>{/await}{:else}<div
              class="w-full h-full flex items-center justify-center text-bambu-gray"
            >
              {$t('modelViewer.noPreview')}
            </div>{/if}{/if}{/if}
    </div>
  </div>
</div>
