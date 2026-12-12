<script lang="ts">
  import { ApiError, api, type ResliceRequestResponse } from '../../../api/client';
  import { type HistoricalResliceModel } from './settings';
  import Button from '../../Button.svelte';
  import Card from './Card.svelte';
  import CardContent from './CardContent.svelte';
  import ConfirmModal from './ConfirmModal.svelte';
  let { model }: { model: HistoricalResliceModel } = $props();
  let prepared = $state<ResliceRequestResponse | null>(null);
  let mode = $state<'exact' | 'upgrade' | null>(null);
  let tombstone = $state(false);
  let tombstoneAcknowledged = $state(false);
  let safetyWarning = $state(false);
  let loading = $state(false);
  let error = $state<string | null>(null);
  const provenance = $derived(model.jobState?.provenance);
  const terminal = $derived(['completed', 'failed', 'cancelled'].includes(model.jobState?.status ?? ''));
  const prepare = async (
    nextMode: 'exact' | 'upgrade',
    acknowledgements: {
      safety?: Record<string, unknown>;
      tombstone?: Record<string, unknown>;
    } = {},
  ) => {
    loading = true;
    error = null;
    try {
      const response = await api.prepareResliceRequest(model.jobId!, {
        mode: nextMode,
        ...(acknowledgements.safety ? { catalog_acknowledgement: acknowledgements.safety } : {}),
        ...(acknowledgements.tombstone
          ? { catalog_tombstone_acknowledgement: acknowledgements.tombstone }
          : {}),
      });
      mode = nextMode;
      if (response.tombstoned && !acknowledgements.tombstone) {
        tombstone = true;
        prepared = null;
      } else {
        prepared = response;
        tombstone = false;
        safetyWarning = false;
      }
    } catch (caught) {
      error = caught instanceof Error ? caught.message : 'Historical re-slice could not be prepared.';
    } finally {
      loading = false;
    }
  };
  const enqueue = async () => {
    if (!prepared || !mode) return;
    loading = true;
    error = null;
    try {
      await model.enqueue(prepared.request, {
        kind: prepared.source_kind === 'library_file' ? 'libraryFile' : 'archive',
        id: prepared.source_id,
      });
      prepared = null;
      mode = null;
      tombstoneAcknowledged = false;
    } catch (caught) {
      if (caught instanceof ApiError && caught.code === 'slicer_acknowledgement_required') {
        prepared = null;
        safetyWarning = true;
      } else {
        error = caught instanceof Error ? caught.message : 'Historical re-slice could not be enqueued.';
      }
    } finally {
      loading = false;
    }
  };
</script>

{#if model.jobId === null || !terminal || !provenance || model.jobState?.request_snapshot === null}{:else}
  {#if provenance.state !== 'resolved' || provenance.printer_revision_id === null || provenance.process_revision_id === null || provenance.filament_revision_ids === null}
    <Card className="mx-3 mb-2 border-amber-400/30 bg-bambu-dark">
      <CardContent className="p-3 text-sm text-white">
        <p class="font-semibold">Historical slicer provenance unknown</p>
        <p class="mt-1 text-bambu-gray-light">
          This legacy job has no exact retained revisions. Exact re-slicing is unavailable.
        </p>
      </CardContent>
    </Card>
  {:else}
    <Card className="mx-3 mb-2 border-bambu-green/30 bg-bambu-dark">
      <CardContent className="p-3 text-sm text-white">
        <p class="font-semibold">Pinned catalog revisions</p>
        <p class="mt-1 text-bambu-gray-light">
          Printer {provenance.printer_revision_id} · Process {provenance.process_revision_id} · Filament {provenance.filament_revision_ids.join(
            ', ',
          ) || 'none'}
        </p>
        {#if error}
          <p role="alert" class="mt-2 text-red-300">{error}</p>
        {/if}
        <div class="mt-3 flex gap-2">
          <Button variant="secondary" onclick={() => void prepare('exact')} disabled={loading}>
            Exact historical
          </Button>
          <Button variant="secondary" onclick={() => void prepare('upgrade')} disabled={loading}>
            Upgrade catalog
          </Button>
        </div>
      </CardContent>
    </Card>
    {#if tombstone && mode}
      <ConfirmModal
        title="Tombstoned historical revisions"
        message="Some pinned catalog revisions are tombstoned. Continue only if you explicitly accept those retained revisions; this will not silently upgrade the slice."
        confirmText="Acknowledge and preview"
        variant="warning"
        isLoading={loading}
        onCancel={() => {
          tombstone = false;
          tombstoneAcknowledged = false;
          mode = null;
        }}
        onConfirm={() => {
          tombstoneAcknowledged = true;
          mode && void prepare(mode, { tombstone: { confirmed: true } });
        }}
      />
    {/if}
    {#if safetyWarning && mode}
      <ConfirmModal
        title="Confirm current target and nozzle"
        message="Current target or nozzle telemetry requires acknowledgement. Safety will still be rechecked when the new job is enqueued; a confirmed mismatch cannot be overridden."
        confirmText="Acknowledge and preview"
        variant="warning"
        isLoading={loading}
        onCancel={() => {
          safetyWarning = false;
          mode = null;
        }}
        onConfirm={() =>
          mode &&
          void prepare(mode, {
            safety: { confirmed: true },
            ...(tombstoneAcknowledged ? { tombstone: { confirmed: true } } : {}),
          })}
      />
    {/if}
    {#if prepared && mode}
      <ConfirmModal
        title={mode === 'exact' ? 'Confirm exact historical re-slice' : 'Confirm catalog upgrade'}
        message={`This is a preview. Printer revision ${prepared.revision_ids.printer}, process revision ${prepared.revision_ids.process}, filament revisions ${prepared.revision_ids.filaments.join(', ') || 'none'} will be enqueued.`}
        confirmText="Confirm re-slice"
        isLoading={loading}
        onCancel={() => {
          prepared = null;
          mode = null;
          tombstoneAcknowledged = false;
        }}
        onConfirm={() => void enqueue()}
      />
    {/if}
  {/if}
{/if}
