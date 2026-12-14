<script lang="ts">
  import { BED_TYPE_OPTIONS } from './bedTypes';
  import { tick } from 'svelte';
  import { Loader2, ChevronRight, Printer, Disc3, Layers, SlidersHorizontal, Send } from '@lucide/svelte';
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
  type Panel = 'closed' | 'setup' | 'process';
  let panel = $state<Panel>('closed');
  let studioWidth = $state(0);
  const mobile = $derived(studioWidth <= 700);
  let setupTrigger = $state<HTMLButtonElement>();
  let settingsTrigger = $state<HTMLButtonElement>();
  let done = $state<HTMLButtonElement>();
  let returnTo: 'setup' | 'process' = 'setup';
  let scroll = $state<HTMLDivElement>();
  function openPanel(next: Panel, section?: 'filament' | 'process') {
    if (panel === 'closed' && next !== 'closed') returnTo = next;
    panel = next;
    void tick().then(() => {
      if (mobile) {
        const trigger = returnTo === 'setup' ? setupTrigger : settingsTrigger;
        (next === 'closed' ? trigger : done)?.focus({ preventScroll: true });
      }
      const field = section && scroll?.querySelector<HTMLElement>(`[data-profile="${section}"]`);
      if (field) {
        field.scrollIntoView({ block: 'start' });
        field.focus({ preventScroll: true });
      } else {
        scroll?.scrollTo(0, 0);
      }
    });
  }
  const catalog = model.catalogSelection;
  const printer = $derived(catalog.activePrinters.find((item) => item.id === catalog.printerId));
  const printerName = $derived(
    printer
      ? printer.name +
          (catalog.selectedBinding ? ' · ' + catalog.selectedBinding.expected_nozzle_diameter + ' mm' : '')
      : 'Choose printer',
  );
  const filamentName = $derived(
    [...new Set(catalog.selectedFilamentProfiles.flatMap((item, i) =>
      model.filamentSlots[i]?.used_in_plate === false ? [] : [item?.display_name || 'Choose filament']))].join(', ') ||
      'Choose filament',
  );
  const processName = $derived(
    catalog.allClassifications.find((item) => item.profile_id === catalog.processChoice?.id)?.display_name ??
      'Choose process',
  );
  const setupHint = $derived(
    catalog.loading
      ? 'Loading profiles…'
      : catalog.error
        ? 'Review catalog error'
        : catalog.needsAcknowledgement && !catalog.acknowledged
          ? 'Confirm material or profile'
          : 'Complete print setup',
  );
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
      model.platesQuery.isLoading,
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
            modified: Object.hasOwn(
              scope === 'global' ? model.processOverrides : (selectedObject?.overrides ?? {}),
              option.key,
            ),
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
  const slicing = $derived(
    sliceStatus === 'pending' || sliceStatus === 'running' || sliceStatus === 'cancel-requested',
  );
  let shownJob = $state<number | null>(null);
  $effect(() => {
    if (!reopenedJob && model.result && model.jobId !== shownJob) {
      shownJob = model.jobId;
      if (
        model.jobState?.request_snapshot?.plate == null ||
        model.jobState.request_snapshot.plate === model.selectedPlate
      ) {
        previewMode = 'preview';
        openPanel('closed');
      }
    }
  });
  const result = $derived(model.result);
  const footerStatus = $derived(
    slicing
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
{:else if !model.capabilitiesQuery.data?.capabilities?.process_schema || !schema}
  <ErrorState message="Pinned sidecar does not advertise required schema capability." {onBack} />
{:else if !/\.(stl|3mf|step|stp)$/i.test(filename)}
  <ErrorState message="This source is not an STL, 3MF, or STEP model." {onBack} />
{:else}
  <div class="studio" bind:clientWidth={studioWidth}>
    <SlicerTopBar
      backLabel="Return to source"
      {onBack}
      mode={previewMode}
      onModeChange={(mode) => {
        previewMode = mode;
        panel = 'closed';
      }}
      title={model.sourceName}
      canUndo={model.canUndo}
      canRedo={model.canRedo}
      onUndo={model.undo}
      onRedo={model.redo}
    />
    <div class="body">
      <div class="dock" class:expanded={panel !== 'closed'} style:--width={sidebarWidth + 'px'}>
        <div class="scroll" bind:this={scroll}>
          {#if panel !== 'closed'}
            <div class="between sticky top-0 z-10 bg-[#181c21]">
              <strong>{panel === 'setup' ? 'Print setup' : 'Process settings'}</strong>
              <button bind:this={done} type="button" class="link" onclick={() => openPanel('closed')}>Done</button>
            </div>
          {/if}
          {#if result}
            <SliceEstimates {result} />
            <SliceOutput {result} stale={model.previewStale} />
          {/if}
          <SlicerSettingsSidebar
            quick={panel !== 'process'}
            onReset={(key) => {
              if (panel !== 'process' || settingsScope === 'global') {
                model.finishProcessEdit();
                model.updateProcessOverride(key, undefined);
                model.finishProcessEdit();
              } else if (selectedObject && !selectedObject.locked) {
                const overrides = { ...selectedObject.overrides };
                delete overrides[key];
                model.updateObject(selectedObject.id, { overrides });
              }
            }}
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
              if (panel !== 'process' || settingsScope === 'global') model.updateProcessOverride(key, parsed);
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
              {#if model.filamentRequirements?.isLoading}
                <p role="status">Loading filament requirements…</p>
              {:else if model.filamentRequirements?.isError}
                <p role="alert">Could not load filament requirements.</p>
                <button type="button" class="link" onclick={() => model.filamentRequirements?.refetch()}>Retry</button>
              {/if}
              {#if panel === 'setup'}
                <CatalogSliceSelector selection={catalog} filamentSlots={model.filamentSlots} />
              {:else if panel === 'closed'}
                <div class="label">Print setup</div>
                <button
                  type="button"
                  class="card"
                  aria-label="Print setup"
                  onclick={() => openPanel('setup')}
                >
                  <Printer size={19} /><span><small>Printer</small>{printerName}</span><ChevronRight
                    size={16}
                  />
                </button>
                <button type="button" class="card" onclick={() => openPanel('setup', 'filament')}>
                  <Disc3 size={19} /><span><small>Filament</small>{filamentName}</span><ChevronRight
                    size={16}
                  />
                </button>
                <button type="button" class="card" onclick={() => openPanel('setup', 'process')}>
                  <Layers size={19} /><span><small>Process</small>{processName}</span><ChevronRight
                    size={16}
                  />
                </button>
                {#if catalog.error || (!model.request && catalog.printerId !== null)}
                  <button type="button" class="link" onclick={() => openPanel('setup')}>{setupHint}</button>
                {/if}
              {/if}
              {#if panel !== 'process'}
                <div class="between">
                  <strong>Quick settings</strong>
                  <button type="button" class="link" onclick={() => openPanel('process')}>
                    <SlidersHorizontal size={16} />All settings
                  </button>
                </div>
              {/if}
            {/snippet}
          </SlicerSettingsSidebar>
          {#if panel !== 'process'}
            {#if catalog.destinationArtifactKind === 'bambu_3mf'}
              <label class="between text-xs">
                {$t('slice.bedType.label')}
                <select
                  class="max-w-[65%] rounded-lg bg-[#282f36] p-2"
                  value={model.bedType ?? ''}
                  onchange={(e) => model.setBedType(e.currentTarget.value || null)}
                >
                  <option value="">{$t('slice.bedType.auto')}</option>
                  {#each BED_TYPE_OPTIONS as opt}
                    <option value={opt.value}>{$t(opt.labelKey, opt.fallback)}</option>
                  {/each}
                </select>
              </label>
            {/if}
            {#if !model.buildVolume && catalog.printerId !== null}{@render bedStatus()}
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
          {/if}
          <HistoricalReslice {model} />
        </div>
        <div class="action">
          {#if panel === 'closed'}
            {#if result && previewMode === 'preview'}<div class="phone"><SliceEstimates {result} /></div>{/if}
            <button
              type="button"
              bind:this={setupTrigger}
              class="card phone"
              aria-label="Print setup"
              onclick={() => openPanel('setup')}
            >
              <Disc3 size={19} />
              <span>
                {#if result && previewMode === 'preview'}<small>
                    {model.previewStale ? 'Previous slice · Review changes' : 'Slice result · Details'}
                  </small>{result.name}
                {:else}<small>{model.request ? processName : setupHint}</small>{printerName} · {filamentName}{/if}
              </span>
              <ChevronRight size={16} />
            </button>
          {/if}
          {#if model.jobState?.error_detail}
            <p role="alert" class="max-h-20 overflow-auto break-words text-xs text-red-300">
              {model.jobState.error_detail}
            </p>
          {/if}
          {#if slicing && model.jobState?.progress}
            {@const progress = model.jobState.progress}
            <div role="status" class="between text-xs">
              {progress.stage} <span>{Math.round(progress.total_percent)}%</span>
            </div>
          {/if}
          <div class="buttons">
            {#if panel === 'closed'}
              <button
                type="button"
                bind:this={settingsTrigger}
                class="phone settings"
                aria-label="All settings"
                onclick={() => openPanel('process')}
              >
                <SlidersHorizontal size={20} />
              </button>
            {/if}
            {#if result && model.canPrint && previewMode === 'preview'}
              <button type="button" class="primary" onclick={() => (showPrint = true)}>
                <Send size={18} />Print / Queue
              </button>
            {:else if result && model.canPrint}
              <button type="button" class="primary" onclick={() => (previewMode = 'preview')}>
                <Layers size={18} />View preview
              </button>
            {:else}
              <button
                type="button"
                class="primary"
                disabled={!model.request || slicing || catalog.loading}
                onclick={() => void model.slice()}
              >
                {#if slicing}<Loader2 class="animate-spin" size={18} />{footerStatus}
                {:else}<Layers size={18} />{result ? 'Slice again' : 'Slice plate'}{/if}
              </button>
            {/if}
          </div>
        </div>
      </div>
      <div class="resize">
        <SlicerResizeHandle width={sidebarWidth} onChange={(next) => (sidebarWidth = next)} />
      </div>
      <SlicerCanvasWorkspace
        inert={mobile && panel !== 'closed'}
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
        onPlateChange={(plate) => {
          model.setSelectedPlate(plate);
          previewMode = 'prepare';
        }}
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
              studio
              edits={supportsModelState ? model.objects : undefined}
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
                studio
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
      <SlicePrint
        {result}
        printerId={model.jobState?.request_snapshot?.catalog_printer_id}
        onClose={() => (showPrint = false)}
      />
    {/if}
  </div>
{/if}

<style>
  .studio {
    --edge: #343b42;
    --mint: #60e2b2;
    container: studio / inline-size;
    position: relative;
    height: 100dvh;
    display: flex;
    flex-direction: column;
    color: #f3f5f7;
    background: #181c21;
    color-scheme: dark;
    font-size: 13px;
  }
  @media (max-width: 1143px) {
    .studio {
      height: calc(100dvh - 3.5rem);
    }
  }
  .body,
  .dock,
  .scroll {
    min-height: 0;
    min-width: 0;
  }
  .body {
    flex: 1;
    display: flex;
    position: relative;
  }
  .dock {
    flex: none;
    width: min(var(--width), 42%);
    display: flex;
    flex-direction: column;
  }
  .scroll {
    padding: 16px;
    overflow: auto;
    flex: 1;
    scrollbar-width: thin;
    overscroll-behavior: contain;
  }
  .resize {
    display: flex;
  }
  .label {
    font-size: 11px;
    text-transform: uppercase;
    letter-spacing: 1.2px;
    color: #abb5be;
    font-weight: 650;
  }
  .card,
  .link,
  .between,
  .buttons,
  .primary,
  .settings {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .card {
    width: 100%;
    padding: 10px 12px;
    text-align: left;
    border-radius: 9px;
    background: #22282f;
    border: 1px solid #ffffff0b;
    min-height: 50px;
    font-size: 13px;
    font-weight: 550;
  }
  .card span {
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .card small {
    display: block;
    font-size: 11px;
    color: #abb5be;
    font-weight: 450;
  }
  .card:hover,
  .settings:hover {
    background: #303840;
  }
  .between {
    justify-content: space-between;
    min-height: 44px;
  }
  .link {
    min-height: 42px;
    color: var(--mint);
    font-weight: 550;
    font-size: 12px;
  }
  .scroll :global([data-profile]) { scroll-margin-top: 52px; }
  .action {
    padding: 12px 14px;
    border-top: 1px solid var(--edge);
  }
  .primary,
  .settings {
    min-height: 46px;
    border-radius: 9px;
    justify-content: center;
  }
  .settings {
    width: 44px;
  }
  .primary {
    flex: 1;
    background: var(--mint);
    color: #0e2820;
    font-size: 14px;
    font-weight: 700;
  }
  .primary:hover:enabled {
    background: #83efc8;
  }
  .primary:disabled {
    opacity: 0.5;
  }
  .phone {
    display: none;
  }
  @container studio (max-width:700px) {
    .body {
      flex-direction: column-reverse;
    }
    .resize,
    .dock:not(.expanded) .scroll,
    .studio :global(footer) {
      display: none;
    }
    .dock {
      width: 100%;
      background: #181c21;
      z-index: 4;
    }
    .dock.expanded {
      position: absolute;
      inset: auto 0 0;
      height: calc(100% - 3.5rem);
      border-radius: 16px 16px 0 0;
      box-shadow: 0 -8px 40px #0005;
      border-top: 1px solid var(--edge);
    }
    .phone {
      display: flex;
    }
    .action {
      padding: 9px 12px max(9px, env(safe-area-inset-bottom));
    }
    .card.phone {
      margin-bottom: 6px;
      padding: 7px 10px;
    }
    .scroll {
      padding: 0 12px 12px;
    }
    .phone :global(dl) {
      padding: 0 0 6px;
      font-size: 12px;
    }
    .phone :global(dl div) {
      display: flex;
      gap: 5px;
    }
    .scroll :global(select) {
      max-width: 100%;
    }
  }
</style>
