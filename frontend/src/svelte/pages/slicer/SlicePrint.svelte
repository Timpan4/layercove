<script lang="ts">
  import type { SliceJobState } from '../../../api/client';
  import { t } from '../../i18n';
  import { showToast } from '../../toast.svelte';

  let {
    result,
    printerId,
    onClose,
  }: {
    printerId?: number;
    result: NonNullable<SliceJobState['result']>;
    onClose: () => void;
  } = $props();

  // Load the dispatch UI only when a verified artifact is ready to print.
  const modal = import('../dispatch/PrintModal.svelte').catch((error: unknown) => {
    showToast(error instanceof Error ? error.message : $t('common.errorLoading'), 'error');
    onClose();
  });
</script>

{#await modal}
  <div role="status" class="fixed inset-0 z-50 grid place-items-center bg-black/50 text-white">
    {$t('common.loading')}
  </div>
{:then component}
  {#if component}
    {@const PrintModal = component.default}
    <PrintModal
      mode="create"
      suggestedPrinterId={printerId}
      archiveId={'archive_id' in result ? result.archive_id : undefined}
      libraryFileId={'library_file_id' in result ? result.library_file_id : undefined}
      archiveName={result.name}
      sliceEstimates={result}
      {onClose}
    />
  {/if}
{/await}
