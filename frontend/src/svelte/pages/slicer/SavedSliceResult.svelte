<script lang="ts">
  import { api } from '../../../api/client';
  import { parseSlicerBed } from '../../../utils/slicerBed';
  import { t } from '../../i18n';
  import { createQuery } from '../inventory/query.svelte';
  import { createWorkbench } from './workbench.svelte';
  import Button from '../../Button.svelte';
  import SlicePrint from './SlicePrint.svelte';
  import HistoricalReslice from './HistoricalReslice.svelte';
  import SliceOutput from './SliceOutput.svelte';
  import GcodeViewer from '../files/GcodeViewer.svelte';
  import SliceEstimates from './SliceEstimates.svelte';
  let { model, onBack }: { model: ReturnType<typeof createWorkbench>; onBack: () => void } = $props();
  let showPrint = $state(false);
  const job = $derived(model.jobState!);
  const request = $derived(job.request_snapshot);
  const revisionId = $derived(job.provenance?.printer_revision_id);
  const printerRevisionObserver = createQuery(() => ({
    queryKey: ['slicerCatalogRevision', revisionId],
    queryFn: () => api.getSlicerCatalogRevision(revisionId!),
    enabled: revisionId != null,
    retry: false,
  }));
  const printerRevision = $derived(printerRevisionObserver.current);
  const bed = $derived(
    parseSlicerBed(printerRevision.data?.bed_content ?? printerRevision.data?.content).bed,
  );
  const result = $derived(model.result);
  const canPrint = $derived(
    Boolean(
      job.status === 'completed' &&
      request &&
      job.request_fingerprint &&
      job.provenance?.state === 'resolved' &&
      result,
    ),
  );
  const inProgress = $derived(['pending', 'running', 'cancel-requested'].includes(job.status));
  const filaments = $derived(
    request?.filament_presets?.length
      ? request.filament_presets
      : request?.filament_preset
        ? [request.filament_preset]
        : [],
  );
</script>

<div class="flex min-h-[calc(100dvh-4rem)] flex-col gap-3 p-3 text-white">
  <div class="flex flex-wrap items-center justify-between gap-3">
    <div>
      <h1 class="text-lg font-semibold">
        {job.status === 'completed'
          ? 'Saved slice result'
          : inProgress
            ? 'Slice in progress'
            : job.status === 'failed'
              ? 'Slice failed'
              : 'Slice cancelled'}
      </h1>
      <p class="break-all text-sm text-bambu-gray-light">{job.source_name}</p>
    </div>
    <div class="flex flex-wrap gap-2">
      <Button variant="secondary" onclick={onBack}>Return to source</Button><Button
        onclick={() => (showPrint = true)}
        disabled={!canPrint}
      >
        Print saved result
      </Button>
    </div>
  </div>
  <p class="text-sm text-bambu-gray-light">
    These settings belong to this slice job. Use an explicit re-slice to change the result.
  </p>
  {#if result}
    <SliceEstimates {result} />
  {/if}
  {#if result}
    <SliceOutput {result} />
  {/if}
  {#if inProgress}
    <p role="status" class="text-sm">
      {job.progress?.stage ?? job.status}{#if job.progress}{` · ${job.progress.total_percent}%`}
      {/if}
    </p>
  {/if}
  {#if job.error_detail}
    <p role="alert" class="text-sm text-red-300">{job.error_detail}</p>
  {/if}
  {#if !request}
    <p role="alert" class="text-sm text-amber-300">
      Saved settings could not be verified. Return to the source to make a new slice.
    </p>
  {/if}
  <div class="flex min-h-0 flex-1 flex-col gap-3 lg:flex-row">
    <aside aria-label="Saved slice settings" class="min-w-0 space-y-3 text-sm lg:w-80 lg:shrink-0">
      {#if request}
        <dl class="space-y-2 break-words">
          <div>
            <dt class="text-bambu-gray-light">Printer profile</dt>
            <dd>{request.printer_preset?.id ?? request.printer_preset_id ?? 'Unavailable'}</dd>
          </div>
          <div>
            <dt class="text-bambu-gray-light">Process profile</dt>
            <dd>{request.process_preset?.id ?? request.process_preset_id ?? 'Unavailable'}</dd>
          </div>
          <div>
            <dt class="text-bambu-gray-light">Filament profiles</dt>
            <dd>
              {filaments.map((filament) => filament.id).join(', ') ||
                request.filament_preset_id ||
                'Unavailable'}
            </dd>
          </div>
          <div>
            <dt class="text-bambu-gray-light">Plate</dt>
            <dd>{request.plate === 0 ? 'All plates' : (request.plate ?? 1)}</dd>
          </div>
          {#if request.bed_type}
            <div>
              <dt class="text-bambu-gray-light">Bed type</dt>
              <dd>{request.bed_type}</dd>
            </div>
          {/if}
          <div>
            <dt class="text-bambu-gray-light">Arrange</dt>
            <dd>{request.arrange ? 'On' : 'Off'}</dd>
          </div>
        </dl>
        {#if Object.keys(request.process_overrides ?? {}).length > 0}
          <div>
            <h2 class="font-semibold">Process overrides</h2>
            {#each Object.entries(request.process_overrides!) as [key, value] (key)}
              <p class="break-words">{key}: {Array.isArray(value) ? value.join(', ') : String(value)}</p>
            {/each}
          </div>
        {/if}
        {#if request.model_state}
          <div>
            <h2 class="font-semibold">Saved objects</h2>
            <p>Arrange objects: {request.model_state.arrange ? 'On' : 'Off'}</p>
            {#each request.model_state.objects ?? [] as object (object.id)}
              <div class="mt-2 break-words">
                <p class="font-medium">{object.id}</p>
                <p>Position: {(object.transform?.position ?? [0, 0, 0]).join(', ')}</p>
                <p>Rotation: {(object.transform?.rotation ?? [0, 0, 0]).join(', ')}</p>
                <p>Scale: {(object.transform?.scale ?? [1, 1, 1]).join(', ')}</p>
                {#each Object.entries(object.overrides ?? {}) as [key, value] (key)}
                  <p>{key}: {Array.isArray(value) ? value.join(', ') : String(value)}</p>
                {/each}
                {#if request.model_state?.hidden_object_ids?.includes(object.id)}
                  <p>Hidden</p>
                {/if}
                {#if request.model_state?.lay_flat_object_ids?.includes(object.id)}
                  <p>Lay flat</p>
                {/if}
              </div>
            {/each}
          </div>
        {/if}
      {/if}
    </aside>
    <section aria-label="Saved toolpath preview" class="relative h-[60dvh] min-h-80 min-w-0 flex-1 lg:h-auto">
      {#if model.previewUrl}
        <GcodeViewer
          buildVolume={bed ?? undefined}
          showBuildPlate={Boolean(bed && !bed.outline)}
          gcodeUrl={model.previewUrl}
          className="h-full w-full"
        />
      {:else}
        <p>Saved toolpath is unavailable.</p>
      {/if}
      {#if !bed}
        <p class="absolute bottom-2 left-2 right-2 rounded bg-black/80 p-2 text-xs text-amber-300">
          {$t('slicerBed.unverified')}
        </p>
      {/if}
    </section>
  </div>
  <HistoricalReslice {model} />
  {#if showPrint && result && canPrint}
    <SlicePrint {result} onClose={() => (showPrint = false)} />
  {/if}
</div>
