<script lang="ts">
  import { t } from '../../i18n';
  import { ApiError, api, type ResliceRequestResponse } from '../../../api/client';
  import { type HistoricalResliceModel } from './settings';
  import Button from '../../Button.svelte';
  import Card from './Card.svelte';
  import CardContent from './CardContent.svelte';
  import ConfirmModal from './ConfirmModal.svelte';
  let { model }: { model: HistoricalResliceModel } = $props();
  type Mode = 'exact' | 'upgrade';
  type Prompt = 'tombstone' | 'safety' | ResliceRequestResponse;
  type Attempt = { job: number; mode: Mode; safety: boolean; tombstone: boolean };
  let attempt = $state.raw<Attempt | null>(null);
  let prompt = $state.raw<Prompt | null>(null);
  let loading = $state(false);
  let error = $state<string | null>(null);
  const provenance = $derived(model.jobState?.provenance);
  const terminal = $derived(['completed', 'failed', 'cancelled'].includes(model.jobState?.status ?? ''));

  function reset() {
    attempt = null;
    prompt = null;
    loading = false;
    error = null;
  }

  $effect(() => {
    void model.jobId;
    reset();
  });

  function current(request: Attempt) {
    return attempt === request && model.jobId === request.job;
  }

  async function prepare(request: Attempt) {
    attempt = request;
    loading = true;
    error = null;
    prompt = null;
    try {
      const response = await api.prepareResliceRequest(request.job, {
        mode: request.mode,
        ...(request.safety ? { catalog_acknowledgement: { confirmed: true } } : {}),
        ...(request.tombstone ? { catalog_tombstone_acknowledgement: { confirmed: true } } : {}),
      });
      if (current(request)) prompt = response.tombstoned && !request.tombstone ? 'tombstone' : response;
    } catch (caught) {
      if (current(request)) error = caught instanceof Error ? caught.message : $t('slicerReview.prepareError');
    } finally {
      if (current(request)) loading = false;
    }
  }

  function start(mode: Mode) {
    if (model.jobId !== null) void prepare({ job: model.jobId, mode, safety: false, tombstone: false });
  }

  async function confirm() {
    if (!attempt || !prompt || loading) return;
    if (typeof prompt === 'string') {
      await prepare({ ...attempt, [prompt]: true });
      return;
    }
    const request = attempt;
    loading = true;
    error = null;
    try {
      await model.enqueue(prompt.request, {
        kind: prompt.source_kind === 'library_file' ? 'libraryFile' : 'archive',
        id: prompt.source_id,
      });
      if (current(request)) reset();
    } catch (caught) {
      if (!current(request)) return;
      if (caught instanceof ApiError && caught.code === 'slicer_acknowledgement_required') {
        prompt = 'safety';
      } else {
        prompt = null;
        error = caught instanceof Error ? caught.message : $t('slicerReview.enqueueError');
      }
    } finally {
      if (current(request)) loading = false;
    }
  }
</script>

{#if model.jobId === null || !terminal || !provenance || model.jobState?.request_snapshot === null}{:else}
  {#if provenance.state !== 'resolved' || provenance.printer_revision_id === null || provenance.process_revision_id === null || provenance.filament_revision_ids === null}
    <Card className="mx-3 mb-2 border-amber-400/30 bg-bambu-dark">
      <CardContent className="p-3 text-sm text-white">
        <p class="font-semibold">{$t('slicerReview.unknown')}</p>
        <p class="mt-1 text-bambu-gray-light">
          {$t('slicerReview.legacy')}
        </p>
      </CardContent>
    </Card>
  {:else}
    <Card className="mx-3 mb-2 border-bambu-green/30 bg-bambu-dark">
      <CardContent className="p-3 text-sm text-white">
        <p class="font-semibold">{$t('slicerReview.pinned')}</p>
        <p class="mt-1 text-bambu-gray-light">
          {$t('slicerReview.revisions', {
            printer: provenance.printer_revision_id, process: provenance.process_revision_id,
            filaments: provenance.filament_revision_ids.join(', ') || $t('slicerReview.none'),
          })}
        </p>
        {#if error}
          <p role="alert" class="mt-2 text-red-300">{error}</p>
        {/if}
        <div class="mt-3 flex gap-2">
          <Button variant="secondary" onclick={() => start('exact')} disabled={loading}>
            {$t('slicerReview.exact')}
          </Button>
          <Button variant="secondary" onclick={() => start('upgrade')} disabled={loading}>
            {$t('slicerReview.upgrade')}
          </Button>
        </div>
      </CardContent>
    </Card>
    {#if prompt && attempt && attempt.job === model.jobId}
      {#if typeof prompt === 'string'}
        <ConfirmModal
          title={prompt === 'safety' ? $t('slicerReview.safetyTitle') : $t('slicerReview.tombstoneTitle')}
          message={prompt === 'safety' ? $t('slicerReview.safety') : $t('slicerReview.tombstone')}
          confirmText={$t('slicerReview.acknowledge')}
          variant="warning"
          isLoading={loading}
          onCancel={reset}
          onConfirm={() => void confirm()}
        />
      {:else}
        <ConfirmModal
          title={attempt.mode === 'exact' ? $t('slicerReview.confirmExact') : $t('slicerReview.confirmUpgrade')}
          message={$t('slicerReview.preview', {
            printer: prompt.revision_ids.printer, process: prompt.revision_ids.process,
            filaments: prompt.revision_ids.filaments.join(', ') || $t('slicerReview.none'),
          })}
          confirmText={$t('slicerReview.confirm')}
          isLoading={loading}
          onCancel={reset}
          onConfirm={() => void confirm()}
        />
      {/if}
    {/if}
  {/if}
{/if}
