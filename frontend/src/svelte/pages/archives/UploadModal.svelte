<script lang="ts">
  import { Upload, X, AlertCircle, Loader2, CheckCircle, File as FileIcon } from '@lucide/svelte';
  import { api } from '../../../api/client';
  import { t } from '../../i18n';
  import { showToast } from '../../toast.svelte';
  import { queryClient, createMutation } from '../fleet/queries.svelte';
  import Button from '../../Button.svelte';
  import Dialog from './Dialog.svelte';
  import { untrack } from 'svelte';
  import { queryKeys } from '../../../api/queryKeys';
  import type { BulkUploadResult } from '../../../api/client';

  interface FileWithStatus {
    file: File;
    status: 'pending' | 'uploading' | 'success' | 'error';
    error?: string;
    archiveId?: number;
  }

  interface UploadModalProps {
    onClose: () => void;
    initialFiles?: File[];
  }
  let { onClose, initialFiles }: UploadModalProps = $props();

  let fileInputRef = $state<HTMLInputElement>();
  let files = $state<FileWithStatus[]>([]);
  let isDragging = $state(false);
  let uploadResult = $state<BulkUploadResult | null>(null);
  untrack(() => addFiles(initialFiles ?? []));

  function addFiles(incoming: File[]) {
    for (const file of incoming) {
      if (file.name.toLowerCase().endsWith('.3mf')) {
        uploadResult = null;
        files.push({ file, status: 'pending' });
      }
    }
  }

  const uploadMutation = createMutation({
    mutationFn: (filesToUpload: File[]) => api.uploadArchivesBulk(filesToUpload),
    onSuccess: (result) => {
      uploadResult = result;
      queryClient.invalidateQueries({ queryKey: ['archives'] });
      queryClient.invalidateQueries({ queryKey: queryKeys.archiveStats() });

      // Update file statuses based on result
      files = files.map((f) => {
        if (f.status !== 'uploading') return f;
        const success = result.results.find((r) => r.filename === f.file.name);
        const error = result.errors.find((e) => e.filename === f.file.name);
        if (success) {
          return { ...f, status: 'success', archiveId: success.id };
        }
        if (error) {
          return { ...f, status: 'error', error: error.error };
        }
        return f;
      });

      // Show toast
      if (result.failed === 0) {
        showToast(`${result.uploaded} file${result.uploaded !== 1 ? 's' : ''} uploaded`);
      } else if (result.uploaded === 0) {
        showToast(`Failed to upload ${result.failed} file${result.failed !== 1 ? 's' : ''}`, 'error');
      } else {
        showToast(`${result.uploaded} uploaded, ${result.failed} failed`, 'warning');
      }
    },
    onError: () => {
      for (const f of files) {
        if (f.status === 'uploading') {
          f.status = 'error';
          f.error = 'Upload failed';
        }
      }
      showToast('Upload failed', 'error');
    },
  });
  const pendingCount = $derived(files.filter((file) => file.status === 'pending').length);
  const isUploading = $derived(uploadMutation.isPending);

  function handleDrop(event: DragEvent) {
    event.preventDefault();
    isDragging = false;
    if (event.dataTransfer && !isUploading) addFiles([...event.dataTransfer.files]);
  }

  function handleUpload() {
    const pending = files.filter((file) => file.status === 'pending');
    if (isUploading || !pending.length) return;
    for (const file of pending) file.status = 'uploading';
    uploadMutation.mutate(pending.map((entry) => entry.file));
  }
</script>

<Dialog label={$t('uploadModal.title')} {onClose}>
  <div
    class="bg-bambu-dark-secondary rounded-xl border border-bambu-dark-tertiary card-shadow w-full max-w-2xl max-h-[90vh] flex flex-col"
  >
    <div class="p-0 flex flex-col min-h-0 overflow-y-auto">
      <!-- Header -->
      <div class="flex items-center justify-between p-4 border-b border-bambu-dark-tertiary">
        <h2 class="text-xl font-semibold text-white">{$t('uploadModal.title')}</h2>
        <button
          aria-label={$t('common.close')}
          onclick={onClose}
          class="text-bambu-gray hover:text-white transition-colors"
        >
          <X class="w-5 h-5" />
        </button>
      </div>
      <!-- Drop Zone -->
      <div class="p-4">
        <div
          class={`border-2 border-dashed rounded-lg p-8 text-center transition-colors ${
            isDragging
              ? 'border-bambu-green bg-bambu-green/10'
              : 'border-bambu-dark-tertiary hover:border-bambu-gray'
          }`}
          role="presentation"
          ondragover={(event) => {
            event.preventDefault();
            isDragging = true;
          }}
          ondragleave={() => (isDragging = false)}
          ondrop={handleDrop}
        >
          <Upload class="w-12 h-12 mx-auto mb-4 text-bambu-gray" />
          <p class="text-white mb-2">{$t('uploadModal.dragDrop')}</p>
          <p class="text-bambu-gray text-sm mb-4">{$t('uploadModal.or')}</p>
          <Button variant="secondary" onclick={() => fileInputRef?.click()} disabled={isUploading}>
            {$t('uploadModal.browseFiles')}
          </Button>
          <input
            bind:this={fileInputRef}
            type="file"
            accept=".3mf"
            multiple
            class="hidden"
            onchange={(event) => {
              addFiles(Array.from(event.currentTarget.files ?? []));
              event.currentTarget.value = '';
            }}
          />
        </div>
      </div>
      <!-- Info about printer model extraction -->
      <div class="px-4 pb-4"><p class="text-xs text-bambu-gray">{$t('uploadModal.extractionInfo')}</p></div>
      <!-- File List -->
      {#if files.length > 0}
        <div class="px-4 pb-4 max-h-60 overflow-y-auto">
          <div class="space-y-2">
            {#each files as f, index (`${f.file.name}-${index}`)}
              <div class="flex items-center gap-3 p-3 bg-bambu-dark rounded-lg">
                <FileIcon class="w-5 h-5 text-bambu-gray flex-shrink-0" />
                <span class="flex-1 text-white text-sm truncate">{f.file.name}</span>
                <span class="text-xs text-bambu-gray">{(f.file.size / (1024 * 1024)).toFixed(1)} MB</span>
                {#if f.status === 'pending'}
                  <button
                    onclick={() => files.splice(index, 1)}
                    class="text-bambu-gray hover:text-red-600 dark:hover:text-red-400 transition-colors"
                    disabled={isUploading}
                  >
                    <X class="w-4 h-4" />
                  </button>
                {/if}
                {#if f.status === 'uploading'}
                  <Loader2 class="w-4 h-4 text-bambu-green animate-spin" />
                {/if}
                {#if f.status === 'success'}
                  <CheckCircle class="w-4 h-4 text-bambu-green" />
                {/if}
                {#if f.status === 'error'}
                  <div class="flex items-center gap-2">
                    <span class="text-xs text-red-700 dark:text-red-400">{f.error}</span>
                    <AlertCircle class="w-4 h-4 text-red-600 dark:text-red-400" />
                  </div>
                {/if}
              </div>
            {/each}
          </div>
        </div>
      {/if}
      <!-- Upload Result Summary -->
      {#if uploadResult}
        <div class="px-4 pb-4">
          <div class="p-3 bg-bambu-dark rounded-lg">
            <p class="text-sm text-white">
              <span class="text-bambu-green">{uploadResult.uploaded}</span>
              {$t('uploadModal.uploaded')}
              {#if uploadResult.failed > 0}
                , <span class="text-red-700 dark:text-red-400">{uploadResult.failed}</span>
                {$t('uploadModal.failed')}
              {/if}
            </p>
          </div>
        </div>
      {/if}
      <!-- Footer -->
      <div class="flex gap-3 p-4 border-t border-bambu-dark-tertiary">
        <Button variant="secondary" onclick={onClose} class="flex-1">
          {uploadResult ? $t('common.close') : $t('common.cancel')}
        </Button>
        {#if !uploadResult}
          <Button onclick={handleUpload} disabled={pendingCount === 0 || isUploading} class="flex-1">
            {#if isUploading}
              <Loader2 class="w-4 h-4 animate-spin" />
              {$t('uploadModal.uploading')}
            {:else}
              <Upload class="w-4 h-4" />
              {$t('uploadModal.upload')}
              {pendingCount ? `(${pendingCount})` : ''}
            {/if}
          </Button>
        {/if}
      </div>
    </div>
  </div>
</Dialog>
