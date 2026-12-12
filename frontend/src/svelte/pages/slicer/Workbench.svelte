<script lang="ts">
  import { Loader2 } from '@lucide/svelte';
  import { resolveSettingsScope, type WorkbenchSource } from '../../../features/slicer-workbench/source';
  import { t } from '../../i18n';
  import { untrack } from 'svelte';
  import { createWorkbench } from './workbench.svelte';
  import { type SettingsScope, type SlicerSetting } from './sidebar';
  import { type SlicerTool } from './canvas';
  import { optionMode, optionKind, parseSettingValue } from './settings';
  import SlicePrint from './SlicePrint.svelte';
  import CatalogSliceSelector from '../dispatch/CatalogSliceSelector.svelte';
  import ErrorState from './ErrorState.svelte';
  import HistoricalReslice from './HistoricalReslice.svelte';
  import SliceOutput from './SliceOutput.svelte';
  import SavedSliceResult from './SavedSliceResult.svelte';
  import ModelViewer from '../files/ModelViewer.svelte';
  import GcodeViewer from '../files/GcodeViewer.svelte';
  import SliceEstimates from './SliceEstimates.svelte';
  import SlicerBedStatus from './SlicerBedStatus.svelte';
  import SlicerCanvasWorkspace from './SlicerCanvasWorkspace.svelte';
  import SlicerFooter from './SlicerFooter.svelte';
  import SlicerResizeHandle from './SlicerResizeHandle.svelte';
  import SlicerSettingsSidebar from './SlicerSettingsSidebar.svelte';
  import SlicerTopBar from './SlicerTopBar.svelte';
  let {
    source,
    initialJobId,
    onBack,
  }: { source: WorkbenchSource; initialJobId: number | null; onBack: () => void } = $props();
  const model = untrack(() => createWorkbench(source, initialJobId));
  const reopenedJob = untrack(() => initialJobId !== null);
  let previewMode = $state<'prepare' | 'preview'>('prepare');
  let mobilePanel = $state<'canvas' | 'settings'>('canvas');
  let sidebarWidth = $state(400);
  let pageId = $state('');
  let tool = $state<SlicerTool>('move');
  let showPrint = $state(false);
  $effect(() => {
    if (!pageId && model.schemaQuery.data?.pages[0]) pageId = model.schemaQuery.data.pages[0].name;
  });
  const schema = $derived(model.schemaQuery.data);
  const loading = $derived(
    model.capabilitiesQuery.isLoading ||
      model.schemaQuery.isLoading ||
      model.sourceQuery.isLoading ||
      model.platesQuery.isLoading ||
      model.catalogSelection.loading,
  );
  const failedQuery = $derived(
    [model.capabilitiesQuery, model.schemaQuery, model.sourceQuery, model.platesQuery].find(
      (query) => query.isError,
    ),
  );
  const supportsModelState = $derived(model.capabilitiesQuery.data?.capabilities?.model_state === true);
  const settingsScope: SettingsScope = $derived(resolveSettingsScope(supportsModelState, model.settingsView));
  const filename = $derived(model.sourceQuery.data?.filename ?? '');
  const selectedObject = $derived(model.objects.find((object) => object.id === model.selectedObjectId));
  const settingRows: SlicerSetting[] = $derived(
    schema?.options.flatMap((option) => {
      const configuredScopes = schema.scopes[option.key];
      const scopes = (Array.isArray(configuredScopes) ? configuredScopes : [configuredScopes]).filter(
        Boolean,
      ) as SettingsScope[];
      return scopes
        .filter((scope) => supportsModelState || scope === 'global')
        .map((scope) => {
          const rawValue =
            scope === 'global'
              ? (model.processOverrides[option.key] ??
                model.processProfileQuery.data?.values[option.key] ??
                schema.samples[option.key] ??
                option.default ??
                '')
              : (selectedObject?.overrides[option.key] ??
                model.processProfileQuery.data?.values[option.key] ??
                schema.samples[option.key] ??
                option.default ??
                '');
          return {
            key: option.key,
            label: option.label || option.key,
            description: option.tooltip,
            mode: optionMode(option),
            scope,
            kind: optionKind(option),
            value:
              typeof rawValue === 'boolean'
                ? String(rawValue)
                : Array.isArray(rawValue)
                  ? JSON.stringify(rawValue)
                  : String(rawValue ?? ''),
            unit: option.units ?? undefined,
            min: option.min ?? undefined,
            max: option.max ?? undefined,
            choices: option.choices?.map((choice) => ({ value: String(choice), label: String(choice) })),
          };
        });
    }) ?? [],
  );
  const pages = $derived(
    schema?.pages.map((page) => ({
      id: page.name,
      label: page.name,
      groups: page.groups.map((group) => ({
        id: `${page.name}:${group.name}`,
        label: group.name,
        options: group.options,
      })),
    })) ?? [],
  );
  const selectedTransform = $derived(
    selectedObject?.transform ?? {
      position: [0, 0, 0] as [number, number, number],
      rotation: [0, 0, 0] as [number, number, number],
      scale: [1, 1, 1] as [number, number, number],
    },
  );
  const transformVector = $derived(
    tool === 'rotate'
      ? selectedTransform.rotation
      : tool === 'scale'
        ? selectedTransform.scale
        : selectedTransform.position,
  );
  const transform = $derived({ x: transformVector[0], y: transformVector[1], z: transformVector[2] });
  const sliceStatus = $derived(
    model.submitting || (model.jobId !== null && !model.jobState && !model.jobMissing)
      ? 'pending'
      : model.jobState?.status,
  );
  const sliceState = $derived(
    sliceStatus === 'pending'
      ? 'queued'
      : sliceStatus === 'running'
        ? 'running'
        : sliceStatus === 'completed'
          ? 'complete'
          : sliceStatus === 'failed' || sliceStatus === 'cancelled'
            ? 'failed'
            : 'idle',
  );
  const result = $derived(model.result);
  const footerStatus = $derived(
    sliceStatus === 'pending' || sliceStatus === 'running'
      ? $t('slicerFooter.slicing')
      : sliceStatus === 'completed'
        ? $t('slicerFooter.completed')
        : sliceStatus === 'failed'
          ? $t('slicerFooter.failed')
          : sliceStatus === 'cancelled'
            ? $t('slicerFooter.cancelled')
            : undefined,
  );
</script>

{#snippet bedStatus()}
  <SlicerBedStatus
    profileName={model.catalogSelection.selectedBinding?.profile_name}
    revisionId={model.catalogSelection.selectedPrinterProfile?.revision_id}
    loading={model.printerProfileQuery.isFetching}
    failed={model.printerProfileQuery.isError}
    issue={model.bedGeometry.issue}
    parentIssue={model.printerProfileQuery.data?.bed_issue}
    onRetry={() => {
      void model.printerProfileQuery.refetch();
    }}
  />
{/snippet}
{#if model.jobState && (model.jobState.kind !== (source.kind === 'libraryFile' ? 'library_file' : 'archive') || model.jobState.source_id !== source.id)}
  <ErrorState message="This slice job belongs to a different source." {onBack} />
{:else if reopenedJob && model.jobState}
  <SavedSliceResult {model} {onBack} />
{:else if model.jobMissing}
  <ErrorState message="The saved slice job is no longer available." {onBack} />
{:else if loading || (reopenedJob && !failedQuery && !model.jobState)}
  <div class="flex min-h-[60vh] items-center justify-center text-bambu-gray-light">
    <Loader2 class="mr-2 h-5 w-5 animate-spin" />Loading slicer workbench…
  </div>
{:else if failedQuery}
  <ErrorState
    message={failedQuery.error instanceof Error
      ? failedQuery.error.message
      : 'Required slicer data could not be loaded.'}
    {onBack}
  />
{:else if model.catalogSelection.error}
  <ErrorState
    message={model.catalogSelection.error instanceof Error
      ? model.catalogSelection.error.message
      : 'Catalog selection could not be loaded.'}
    {onBack}
  />
{:else if !model.capabilitiesQuery.data?.capabilities?.process_schema || !schema}
  <ErrorState message="Pinned sidecar does not advertise required schema capability." {onBack} />
{:else if !/\.(stl|3mf|step|stp)$/i.test(filename)}
  <ErrorState message="This source is not an STL, 3MF, or STEP model." {onBack} />
{:else}
  <div
    class="flex h-[calc(100dvh-3.5rem)] min-h-0 flex-col gap-1 overflow-hidden bg-[#202125] p-1 md:h-[calc(100vh-5rem)] md:min-h-[42rem]"
  >
    <SlicerTopBar
      backLabel="Return to source"
      {onBack}
      mode={previewMode}
      onModeChange={(mode) => {
        previewMode = mode;
        mobilePanel = 'canvas';
      }}
      title={model.sourceName}
      canUndo={model.canUndo}
      canRedo={model.canRedo}
      onUndo={model.undo}
      onRedo={model.redo}
      {sliceState}
      onSlice={() => void model.slice()}
      canSlice={model.request !== null}
      onPrint={() => (showPrint = true)}
      canPrint={model.canPrint}
    />
    {#if result}
      <SliceEstimates {result} />
    {/if}
    {#if result}
      <SliceOutput {result} stale={model.previewStale} />
    {/if}
    <div
      class="flex shrink-0 rounded-md border border-white/10 bg-[#292a2e] p-1 text-xs text-white md:hidden"
    >
      {#each ['canvas', 'settings'] as const as panel (panel)}
        <button
          type="button"
          aria-pressed={mobilePanel === panel}
          onclick={() => (mobilePanel = panel)}
          class={`min-h-10 flex-1 rounded-sm font-semibold capitalize focus:ring-2 focus:ring-bambu-green ${mobilePanel === panel ? 'bg-bambu-green text-black' : 'text-bambu-gray-light'}`}
        >
          {panel}
        </button>
      {/each}
    </div>
    <div class="flex min-h-0 min-w-0 flex-1">
      <div
        style:--sidebar-width={sidebarWidth + 'px'}
        class={mobilePanel === 'settings'
          ? 'min-h-0 min-w-0 w-full flex-1 md:w-[var(--sidebar-width)] md:flex-none md:shrink-0'
          : 'hidden min-w-0 md:block md:w-[var(--sidebar-width)] md:shrink-0'}
      >
        <SlicerSettingsSidebar
          {pages}
          settings={settingRows}
          mode={model.mode}
          onModeChange={model.setMode}
          {pageId}
          onPageChange={(next) => {
            pageId = next;
          }}
          scope={settingsScope}
          supportsObjectState={supportsModelState}
          onScopeChange={(scope) => model.setSettingsView(scope === 'object' ? 'objects' : 'global')}
          onSettingEditEnd={model.finishProcessEdit}
          onSettingChange={(key, value) => {
            const option = model.schemaOptions.get(key);
            if (!option) return;
            const parsed = parseSettingValue(option, value);
            if (settingsScope === 'global') model.updateProcessOverride(key, parsed);
            else if (selectedObject && !selectedObject.locked)
              model.updateObject(selectedObject.id, {
                overrides: { ...selectedObject.overrides, [key]: parsed },
              });
          }}
          objects={model.objects.map((object) => ({
            id: object.id,
            name: object.name,
            hidden: !object.visible,
            locked: object.locked,
          }))}
          selectedObjectId={model.selectedObjectId ?? undefined}
          onObjectSelect={model.setSelectedObjectId}
          onObjectVisibilityChange={(id, hidden) => model.updateObject(id, { visible: !hidden })}
          onObjectLockChange={(id, locked) => model.updateObject(id, { locked })}
        >
          {#snippet selectionPanel()}
            <CatalogSliceSelector selection={model.catalogSelection} filamentSlots={model.filamentSlots} />
            {#if !model.buildVolume}{@render bedStatus()}
            {/if}
            <label class="mt-3 flex items-center gap-2 text-xs">
              <input
                type="checkbox"
                checked={model.arrange}
                onchange={(e) => model.setArrange(e.currentTarget.checked)}
              />Arrange on selected printer bed
            </label>
            <p class="mt-1 text-xs text-bambu-gray">
              {model.buildVolume
                ? $t('slicerBed.bounds', {
                    x: model.buildVolume.x,
                    y: model.buildVolume.y,
                    z: model.buildVolume.z,
                  })
                : ''}
              {model.arrange
                ? 'Arrangement is applied by the slicer; inspect Preview before printing.'
                : 'Saved project placement is preserved; the slicer centers standalone STL imports.'}
            </p>
          {/snippet}
        </SlicerSettingsSidebar>
      </div>
      <div class="hidden md:flex">
        <SlicerResizeHandle
          width={sidebarWidth}
          onChange={(next) => {
            sidebarWidth = next;
          }}
        />
      </div>
      <div
        class={mobilePanel === 'canvas'
          ? 'flex min-h-0 min-w-0 flex-1 flex-col'
          : 'hidden min-h-0 min-w-0 flex-1 flex-col md:flex'}
      >
        <SlicerCanvasWorkspace
          mode={previewMode}
          {tool}
          supportsObjectState={supportsModelState}
          onToolChange={(next) => {
            tool = next;
          }}
          selectedObject={selectedObject
            ? {
                id: selectedObject.id,
                name: selectedObject.name,
                hidden: !selectedObject.visible,
                locked: selectedObject.locked,
              }
            : undefined}
          {transform}
          onTransformChange={(axis, value) => {
            if (
              !selectedObject ||
              selectedObject.locked ||
              !Number.isFinite(value) ||
              (tool === 'scale' && value <= 0)
            )
              return;
            const index = axis === 'x' ? 0 : axis === 'y' ? 1 : 2;
            const next = [...transformVector] as [number, number, number];
            next[index] = value;
            model.updateObject(selectedObject.id, {
              transform: {
                ...selectedTransform,
                [tool === 'rotate' ? 'rotation' : tool === 'scale' ? 'scale' : 'position']: next,
              },
            });
          }}
          onLayFlat={() =>
            selectedObject &&
            !selectedObject.locked &&
            model.setLayFlatObjectIds(Array.from(new Set([...model.layFlatObjectIds, selectedObject.id])))}
          onArrange={() => model.setArrange(true)}
          plates={(model.platesQuery.data?.plates ?? []).map((plate) => ({
            index: plate.index,
            name: plate.name || `Plate ${plate.index}`,
            objectCount: plate.object_count ?? plate.objects.length,
          }))}
          selectedPlate={model.selectedPlate ?? 0}
          onPlateChange={model.setSelectedPlate}
        >
          {#snippet modelViewer()}{#if /\.(step|stp)$/i.test(filename)}
              <div
                class="flex h-full items-center justify-center p-6 text-center text-sm text-bambu-gray-light"
              >
                STEP source preview is unavailable. If the selected slicer supports STEP, slice it and inspect
                the resulting Preview.
              </div>
            {:else}
              <ModelViewer
                buildVolume={model.buildVolume ?? undefined}
                showBuildPlate={Boolean(model.buildVolume)}
                centerOnBed={model.buildVolume ? model.arrange : false}
                url={model.modelUrl}
                fileType={filename.split('.').pop()}
                selectedPlateId={model.selectedPlate}
                filamentColors={model.selectedPlateMetadata?.filaments.map((filament) => filament.color)}
                className="h-full w-full"
              />
            {/if}
          {/snippet}
          {#snippet gcodeViewer()}{#if model.previewUrl}
              <div class="relative h-full">
                <GcodeViewer
                  buildVolume={model.buildVolume ?? undefined}
                  showBuildPlate={Boolean(model.buildVolume && !model.buildVolume.outline)}
                  gcodeUrl={model.previewUrl}
                  filamentColors={model.selectedPlateMetadata?.filaments.map((filament) => filament.color)}
                  className="h-full w-full"
                />
                {#if model.previewStale}
                  <div
                    class="absolute left-3 top-3 rounded-md border border-amber-400/40 bg-black/80 px-3 py-2 text-xs text-amber-300"
                  >
                    Preview is stale. Slice again before printing.
                  </div>
                {/if}
                {#if model.buildVolume?.outline}
                  <p class="absolute bottom-2 left-2 right-2 rounded bg-black/80 p-2 text-xs text-amber-300">
                    This printer has a nonrectangular bed. Toolpath fit is unverified in this preview.
                  </p>
                {/if}
              </div>
            {:else}
              <div class="flex h-full items-center justify-center text-sm text-bambu-gray-light">
                Slice plate to generate preview.
              </div>
            {/if}
          {/snippet}
          {#if !model.buildVolume && model.printerProfileQuery.isSuccess}
            <p class="absolute bottom-2 left-2 right-2 rounded bg-black/80 p-2 text-xs text-amber-300">
              {$t('slicerBed.unverified')}
            </p>
          {/if}
        </SlicerCanvasWorkspace>
      </div>
    </div>
    <HistoricalReslice {model} />
    <SlicerFooter
      status={footerStatus}
      plateName={model.selectedPlateMetadata?.name ||
        $t('slicerFooter.plate', { number: model.selectedPlate ?? 1 })}
      objectCount={model.selectedPlateMetadata?.object_count ?? (model.objects.length || null)}
      engine={{
        label: `${schema.engine.name} ${schema.engine.version}`,
        hash: schema.schema_hash,
      }}
    />
    {#if showPrint && result && model.canPrint}
      <SlicePrint {result} onClose={() => (showPrint = false)} />
    {/if}
  </div>
{/if}
