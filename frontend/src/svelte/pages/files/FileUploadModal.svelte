<script lang="ts">
  import {
    Upload,
    X,
    File as FileIcon,
    Loader2,
    CheckCircle,
    XCircle,
    Archive as ArchiveIcon,
    Printer,
    Image,
  } from '@lucide/svelte';
  import { t } from '../../i18n';
  import Button from '../../Button.svelte';
  import { dialog } from './dialog';
  import { onMount } from 'svelte';
  import { api, type LibraryFileUploadResponse } from '../../../api/client';
  interface UploadFile {
    file: File;
    status: 'pending' | 'uploading' | 'success' | 'error';
    error?: string;
    isZip?: boolean;
    is3mf?: boolean;
    extractedCount?: number;
  }

  interface FileUploadModalProps {
    folderId: number | null;
    onClose: () => void;
    onUploadComplete: () => void;
    /** Called after each file is successfully uploaded with its response data. Return a string to show an error and prevent modal from closing. */
    onFileUploaded?: (file: LibraryFileUploadResponse) => string | void;
    /** When true, automatically uploads the file as soon as it's added and closes the modal */
    autoUpload?: boolean;
    /** Validate files before adding. Return a string to reject with an error message. */
    validateFile?: (file: File) => string | undefined;
    /** Restrict file picker to specific file types (e.g. ".gcode,.gcode.3mf") */
    accept?: string;
    /** Pre-seed the modal with files (e.g. from a page-wide drop) on first mount. */
    initialFiles?: File[];
  }
  let {
    folderId,
    onClose,
    onUploadComplete,
    onFileUploaded,
    autoUpload,
    validateFile,
    accept,
    initialFiles,
  }: FileUploadModalProps = $props();
  let files = $state<UploadFile[]>([]);
  let isDragging = $state(false);
  let isUploading = $state(false);
  let preserveZipStructure = $state(true);
  let createFolderFromZip = $state(false);
  let generateStlThumbnails = $state(true);
  let uploadError = $state<string | null>(null);
  let fileInputRef = $state<HTMLInputElement | null>(null);
  function handleDragOver(e: DragEvent) {
    e.preventDefault();
    isDragging = true;
  }
  function handleDragLeave(e: DragEvent) {
    e.preventDefault();
    isDragging = false;
  }
  function handleDrop(e: DragEvent) {
    e.preventDefault();
    e.stopPropagation();
    isDragging = false;
    if (!isUploading && e.dataTransfer) addFiles(Array.from(e.dataTransfer.files));
  }
  function handleFileSelect() {
    if (!fileInputRef) return;
    if (fileInputRef.files) addFiles(Array.from(fileInputRef.files));
    fileInputRef.value = '';
  }
  function updateFileStatus(file: File, update: Partial<UploadFile>) {
    const entry = files.find((item) => item.file === file);
    if (entry) Object.assign(entry, update);
  }
  const uploadFiles = async (filesToUpload: UploadFile[]) => {
    isUploading = true;

    for (const uf of filesToUpload) {
      if (uf.status !== 'pending') continue;

      updateFileStatus(uf.file, { status: 'uploading' });

      try {
        if (uf.isZip) {
          const result = await api.extractZipFile(
            uf.file,
            folderId,
            preserveZipStructure,
            createFolderFromZip,
            generateStlThumbnails,
          );
          updateFileStatus(uf.file, {
            status: result.errors.length > 0 && result.extracted === 0 ? 'error' : 'success',
            extractedCount: result.extracted,
            error:
              result.errors.length > 0
                ? $t('fileManager.zipFilesFailed', '{{count}} files failed', { count: result.errors.length })
                : undefined,
          });
        } else {
          const result = await api.uploadLibraryFile(uf.file, folderId, generateStlThumbnails);
          updateFileStatus(uf.file, { status: 'success' });
          const error = onFileUploaded?.(result);
          if (error) {
            uploadError = error;
            files = [];
            isUploading = false;
            return;
          }
        }
      } catch (err) {
        updateFileStatus(uf.file, {
          status: 'error',
          error: err instanceof Error ? err.message : $t('fileManager.uploadFailed', 'Upload failed'),
        });
      }
    }

    isUploading = false;
    onUploadComplete();
    if (!files.some((entry) => entry.error)) onClose();
  };
  const addFiles = (newFiles: File[]) => {
    uploadError = null;
    if (validateFile) {
      for (const file of newFiles) {
        const error = validateFile(file);
        if (error) {
          uploadError = error;
          return;
        }
      }
    }
    const toUpload: UploadFile[] = newFiles.map((file) => ({
      file,
      status: 'pending' as const,
      isZip: file.name.toLowerCase().endsWith('.zip'),
      is3mf: file.name.toLowerCase().endsWith('.3mf'),
    }));
    files.push(...toUpload);

    if (autoUpload && newFiles.length > 0) {
      void uploadFiles(toUpload);
    }
  };

  const removeFile = (index: number) => {
    files.splice(index, 1);
  };
  onMount(() => {
    if (initialFiles?.length) addFiles(initialFiles);
  });
  const hasZipFiles = $derived(files.some((f) => f.isZip && f.status === 'pending'));
  const hasStlFiles = $derived(
    files.some((f) => f.file.name.toLowerCase().endsWith('.stl') && f.status === 'pending'),
  );
  const has3mfFiles = $derived(files.some((f) => f.is3mf && f.status === 'pending'));
  const pendingCount = $derived(files.filter((f) => f.status === 'pending').length);
  const allDone = $derived(files.length > 0 && pendingCount === 0 && !isUploading);
</script>

<div
  use:dialog={{ close: onClose, busy: isUploading }}
  role="dialog"
  aria-modal="true"
  tabindex="-1"
  aria-label={$t('fileManager.uploadFiles')}
  class="fixed inset-0 bg-black/70 flex items-center justify-center z-50 p-4"
>
  <div
    class="bg-bambu-dark-secondary rounded-lg w-full max-h-[92dvh] overflow-y-auto max-w-lg border border-bambu-dark-tertiary"
  >
    <div class="p-4 border-b border-bambu-dark-tertiary flex items-center justify-between">
      <h2 class="text-lg font-semibold text-white">{$t('fileManager.uploadFiles')}</h2>
      <button
        aria-label={$t('common.close')}
        disabled={isUploading}
        onclick={onClose}
        class="p-1 hover:bg-bambu-dark rounded"
      >
        <X class="w-5 h-5 text-bambu-gray" />
      </button>
    </div>

    <div class="p-4 space-y-4">
      <button
        type="button"
        disabled={isUploading}
        ondragover={handleDragOver}
        ondragleave={handleDragLeave}
        ondrop={handleDrop}
        onclick={() => fileInputRef?.click()}
        class={`w-full border-2 border-dashed rounded-lg p-8 text-center cursor-pointer transition-colors ${
          isDragging
            ? 'border-bambu-green bg-bambu-green/10'
            : 'border-bambu-dark-tertiary hover:border-bambu-green/50'
        }`}
      >
        <Upload class={`w-10 h-10 mx-auto mb-3 ${isDragging ? 'text-bambu-green' : 'text-bambu-gray'}`} />
        <p class="text-white font-medium">
          {isDragging ? $t('fileManager.dropFilesHere') : $t('fileManager.dragDropFiles')}
        </p>
        <p class="text-sm text-bambu-gray mt-1">{$t('fileManager.orClickToBrowse')}</p>
        <p class="text-xs text-bambu-gray/70 mt-2">{$t('fileManager.allFileTypesSupported')}</p>
      </button>

      <input
        bind:this={fileInputRef}
        type="file"
        multiple
        {accept}
        class="hidden"
        onchange={handleFileSelect}
      />

      {#if hasZipFiles}<div
          class="p-3 bg-blue-50 dark:bg-blue-500/10 border border-blue-300 dark:border-blue-500/30 rounded-lg"
        >
          <div class="flex items-start gap-3">
            <ArchiveIcon class="w-5 h-5 text-blue-600 dark:text-blue-400 mt-0.5 flex-shrink-0" />
            <div class="flex-1">
              <p class="text-sm text-blue-700 dark:text-blue-300 font-medium">
                {$t('fileManager.zipFilesDetected')}
              </p>
              <p class="text-xs text-blue-700/80 dark:text-blue-300/70 mt-1">
                {$t('fileManager.zipExtractOptions')}
              </p>
              <label class="flex items-center gap-2 mt-2 cursor-pointer">
                <input
                  type="checkbox"
                  checked={preserveZipStructure}
                  onchange={(e) => (preserveZipStructure = e.currentTarget.checked)}
                  class="w-4 h-4 rounded border-bambu-dark-tertiary bg-bambu-dark text-bambu-green focus:ring-bambu-green"
                />
                <span class="text-sm text-white">{$t('fileManager.preserveZipStructure')}</span>
              </label>
              <label class="flex items-center gap-2 mt-2 cursor-pointer">
                <input
                  type="checkbox"
                  checked={createFolderFromZip}
                  onchange={(e) => (createFolderFromZip = e.currentTarget.checked)}
                  class="w-4 h-4 rounded border-bambu-dark-tertiary bg-bambu-dark text-bambu-green focus:ring-bambu-green"
                />
                <span class="text-sm text-white">{$t('fileManager.createFolderFromZip')}</span>
              </label>
            </div>
          </div>
        </div>{/if}

      {#if has3mfFiles}<div
          class="p-3 bg-purple-50 dark:bg-purple-500/10 border border-purple-300 dark:border-purple-500/30 rounded-lg"
        >
          <div class="flex items-start gap-3">
            <Printer class="w-5 h-5 text-purple-600 dark:text-purple-400 mt-0.5 flex-shrink-0" />
            <div class="flex-1">
              <p class="text-sm text-purple-700 dark:text-purple-300 font-medium">
                {$t('fileManager.threemfDetected')}
              </p>
              <p class="text-xs text-purple-700/80 dark:text-purple-300/70 mt-1">
                {$t('fileManager.threemfExtractionInfo')}
              </p>
            </div>
          </div>
        </div>{/if}

      {#if hasStlFiles || hasZipFiles}<div
          class="p-3 bg-bambu-green/10 border border-bambu-green/30 rounded-lg"
        >
          <div class="flex items-start gap-3">
            <Image class="w-5 h-5 text-bambu-green mt-0.5 flex-shrink-0" />
            <div class="flex-1">
              <p class="text-sm text-bambu-green font-medium">{$t('fileManager.stlThumbnailGeneration')}</p>
              <p class="text-xs text-bambu-green/70 mt-1">
                {hasZipFiles && !hasStlFiles
                  ? $t('fileManager.zipMayContainStl')
                  : $t('fileManager.thumbnailsCanBeGenerated')}
              </p>
              <label class="flex items-center gap-2 mt-2 cursor-pointer">
                <input
                  type="checkbox"
                  checked={generateStlThumbnails}
                  onchange={(e) => (generateStlThumbnails = e.currentTarget.checked)}
                  class="w-4 h-4 rounded border-bambu-dark-tertiary bg-bambu-dark text-bambu-green focus:ring-bambu-green"
                />
                <span class="text-sm text-white">{$t('fileManager.generateThumbnailsForStl')}</span>
              </label>
            </div>
          </div>
        </div>{/if}

      {#if files.length > 0}<div class="max-h-48 overflow-y-auto space-y-2">
          {#each files as uploadFile, index}
            <div class="flex items-center gap-3 p-2 bg-bambu-dark rounded-lg">
              {#if uploadFile.isZip}<ArchiveIcon
                  class="w-4 h-4 text-blue-600 dark:text-blue-400 flex-shrink-0"
                />{:else}<FileIcon class="w-4 h-4 text-bambu-gray flex-shrink-0" />{/if}
              <div class="flex-1 min-w-0">
                <p class="text-sm text-white truncate">{uploadFile.file.name}</p>
                <p class="text-xs text-bambu-gray">
                  {(uploadFile.file.size / 1024 / 1024).toFixed(2)} MB
                  {#if uploadFile.isZip && uploadFile.status === 'pending'}<span
                      class="text-blue-700 dark:text-blue-400 ml-2"
                    >
                      • {$t('fileManager.willBeExtracted')}
                    </span>{/if}
                  {#if uploadFile.extractedCount !== undefined}<span
                      class="text-green-700 dark:text-green-400 ml-2"
                    >
                      • {$t('fileManager.filesExtracted', { count: uploadFile.extractedCount })}
                    </span>{/if}
                </p>

                {#if uploadFile.error}<p class="text-xs text-red-700 dark:text-red-400 mt-1 break-words">
                    {uploadFile.error}
                  </p>{/if}
              </div>
              {#if uploadFile.status === 'pending'}<button
                  aria-label={$t('common.remove')}
                  disabled={isUploading}
                  onclick={() => removeFile(index)}
                  class="p-1 hover:bg-bambu-dark-tertiary rounded"
                >
                  <X class="w-4 h-4 text-bambu-gray" />
                </button>{/if}
              {#if uploadFile.status === 'uploading'}<Loader2
                  class="w-4 h-4 text-bambu-green animate-spin"
                />{/if}
              {#if uploadFile.status === 'success'}<CheckCircle class="w-4 h-4 text-green-500" />{/if}
              {#if uploadFile.status === 'error'}<span title={uploadFile.error}>
                  <XCircle class="w-4 h-4 text-red-500" />
                </span>{/if}
            </div>
          {/each}
        </div>{/if}

      {#if uploadError}<div
          class="p-3 bg-red-50 dark:bg-red-500/10 border border-red-300 dark:border-red-500/30 rounded-lg"
        >
          <div class="flex items-start gap-3">
            <XCircle class="w-5 h-5 text-red-600 dark:text-red-400 mt-0.5 flex-shrink-0" />
            <p class="text-sm text-red-700 dark:text-red-300">{uploadError}</p>
          </div>
        </div>{/if}
    </div>

    <div class="p-4 border-t border-bambu-dark-tertiary flex justify-end gap-2">
      <Button variant="secondary" disabled={isUploading} onclick={onClose}>
        {$t('common.cancel')}
      </Button>
      {#if !allDone}<Button onclick={() => uploadFiles(files)} disabled={pendingCount === 0 || isUploading}>
          {#if isUploading}
            <Loader2 class="w-4 h-4 mr-2 animate-spin" />
            {$t('fileManager.uploading')}
          {:else}
            <Upload class="w-4 h-4 mr-2" />
            {$t('common.upload')}
            {pendingCount > 0 ? `(${pendingCount})` : ''}
          {/if}
        </Button>{/if}
    </div>
  </div>
</div>
