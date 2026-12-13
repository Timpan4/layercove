<script lang="ts">
  import { X, History } from '@lucide/svelte';
  import { t } from '../../i18n';
  import Dialog from './Dialog.svelte';
  import PrintLogTable from './PrintLogTable.svelte';
  let {
    archiveId,
    archiveName,
    onClose,
  }: {
    archiveId: number;
    archiveName: string;
    onClose: () => void;
  } = $props();
</script>

<Dialog label={$t('archives.runLog.modalTitle', { name: archiveName })} {onClose}>
  <div
    class="bg-bambu-dark-secondary rounded-xl border border-bambu-dark-tertiary w-full max-w-2xl max-h-[85vh] flex flex-col"
  >
    <div class="flex items-center justify-between px-6 py-4 border-b border-bambu-dark-tertiary">
      <div class="flex items-center gap-2 min-w-0">
        <History class="w-5 h-5 text-bambu-green flex-shrink-0" />
        <h2 class="text-lg font-semibold text-white truncate" title={archiveName || ''}>
          {$t('archives.runLog.modalTitle', {
            name: archiveName || $t('archives.runLog.modalTitleFallback'),
          })}
        </h2>
      </div>
      <button
        onclick={onClose}
        class="text-bambu-gray hover:text-white transition-colors"
        title={$t('common.close')}
      >
        <X class="w-5 h-5" />
      </button>
    </div>
    <div class="p-6 overflow-y-auto flex-1"><PrintLogTable {archiveId} /></div>
  </div>
</Dialog>
