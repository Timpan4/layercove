<script lang="ts">
  import { backdrop } from './dom';

  import {
    X,
    ChevronLeft,
    Download,
    Trash2,
    Loader2,
    HardDrive,
    RefreshCw,
    Search,
    ArrowUpDown,
    CheckSquare,
    Square,
    MinusSquare,
    Box,
  } from '@lucide/svelte';
  import { api } from '../../../api/client';
  import { parseUTCDate } from '../../../utils/date';
  import Button from '../../Button.svelte';
  import ConfirmModal from './ConfirmModal.svelte';
  import { formatFileSize } from '../../../utils/file';
  import {
    type FileManagerModalProps,
    formatStorageSize,
    getFileIcon,
    type SortOption,
    SORT_OPTIONS,
  } from './FileManagerModalData';
  import PrinterFileViewerModal from './PrinterFileViewerModal.svelte';
  import { createQuery, createMutation, queryClient } from './queries.svelte';
  import { t } from '../../i18n';
  import { showToast } from '../../toast.svelte';
  import { untrack } from 'svelte';

  let { printerId, printerName, provider = 'bambu', onClose }: FileManagerModalProps = $props();
  let currentPath = $state.raw('/');
  let selectedFiles = $state.raw<Set<string>>(new Set());
  let searchQuery = $state.raw('');
  let filesToDelete = $state.raw<string[]>([]);
  let sortBy = $state.raw<SortOption>('name-asc');
  let downloadProgress = $state.raw<{
    current: number;
    total: number;
  } | null>(null);
  let viewerFile = $state.raw<{
    path: string;
    name: string;
  } | null>(null);
  $effect(() => {
    void [onClose];
    return untrack(() => {
      const handleKeyDown = (e: KeyboardEvent) => {
        if (e.key === 'Escape') onClose();
      };
      window.addEventListener('keydown', handleKeyDown);
      return () => window.removeEventListener('keydown', handleKeyDown);
    });
  });
  const dataQuery = createQuery(() => ({
    queryKey: ['printerFiles', printerId, currentPath],
    queryFn: () => api.getPrinterFiles(printerId, currentPath),
  }));
  const { data, isLoading, isError, isFetching, refetch } = $derived(dataQuery.current);
  const storageDataQuery = createQuery(() => ({
    queryKey: ['printerStorage', printerId],
    queryFn: () => api.getPrinterStorage(printerId),
    staleTime: 30000,
  }));
  const { data: storageData } = $derived(storageDataQuery.current);
  const deleteMutation = createMutation({
    mutationFn: async (paths: string[]) => {
      for (const path of paths) {
        await api.deletePrinterFile(printerId, path);
      }
    },
    onSuccess: () => {
      showToast(
        $t('printerFiles.toast.filesDeleted', {
          count: filesToDelete.length,
        }),
      );
      queryClient.invalidateQueries({
        queryKey: ['printerFiles', printerId],
      });
      selectedFiles = new Set();
      filesToDelete = [];
    },
    onError: (error: Error) => {
      showToast(
        $t('printerFiles.toast.deleteFailed', {
          error: error.message,
        }),
        'error',
      );
    },
  });
  const navigateToFolder = (path: string) => {
    currentPath = path;
    selectedFiles = new Set();
  };
  const navigateUp = () => {
    if (currentPath === '/') return;
    const parts = currentPath.split('/').filter(Boolean);
    parts.pop();
    currentPath = parts.length ? '/' + parts.join('/') : '/';
    selectedFiles = new Set();
  };
  const toggleFileSelection = (path: string, e: MouseEvent) => {
    e.stopPropagation();
    selectedFiles = ((prev: typeof selectedFiles) => {
      const next = new Set(prev);
      if (next.has(path)) {
        next.delete(path);
      } else {
        next.add(path);
      }
      return next;
    })(selectedFiles);
  };
  const selectAllFiles = () => {
    if (!data?.files) return;
    const filePaths = data.files
      .filter(
        (f) => !f.is_directory && (!searchQuery || f.name.toLowerCase().includes(searchQuery.toLowerCase())),
      )
      .map((f) => f.path);
    selectedFiles = new Set(filePaths);
  };
  const deselectAllFiles = () => {
    selectedFiles = new Set();
  };
  const handleDownload = async () => {
    if (selectedFiles.size === 0) return;
    const paths = Array.from(selectedFiles);
    if (paths.length === 1) {
      api.downloadPrinterFile(printerId, paths[0]).catch((err) => {
        console.error('Printer file download failed:', err);
      });
      selectedFiles = new Set();
      return;
    }
    downloadProgress = {
      current: 0,
      total: paths.length,
    };
    try {
      const blob = await api.downloadPrinterFilesAsZip(printerId, paths);
      const url = URL.createObjectURL(blob);
      const a = document.createElement('a');
      a.href = url;
      a.download = `${printerName.replace(/[^a-zA-Z0-9]/g, '_')}-files.zip`;
      document.body.appendChild(a);
      a.click();
      document.body.removeChild(a);
      URL.revokeObjectURL(url);
      showToast(`Downloaded ${paths.length} files as ZIP`);
      selectedFiles = new Set();
    } catch (error) {
      showToast(`Download failed: ${error instanceof Error ? error.message : 'Unknown error'}`, 'error');
    } finally {
      downloadProgress = null;
    }
  };
  const handleDelete = () => {
    if (selectedFiles.size === 0) return;
    filesToDelete = Array.from(selectedFiles);
  };
  const quickDirs = $derived(
    provider === 'moonraker'
      ? [
          {
            path: '/',
            label: $t('printerFiles.gcodes'),
          },
        ]
      : [
          {
            path: '/',
            label: 'Root',
          },
          {
            path: '/cache',
            label: 'Cache',
          },
          {
            path: '/model',
            label: 'Models',
          },
          {
            path: '/timelapse',
            label: 'Timelapse',
          },
        ],
  );
</script>

<div class="fixed inset-0 bg-black/50 flex items-center justify-center z-50 p-4" use:backdrop={onClose}>
  <div
    role="dialog"
    aria-modal="true"
    tabindex="-1"
    class="w-full max-w-3xl max-h-[85vh] flex flex-col bg-bambu-dark-secondary rounded-xl border border-bambu-dark-tertiary overflow-hidden"
  >
    <div class="flex items-center justify-between p-4 border-b border-bambu-dark-tertiary flex-shrink-0">
      <div class="flex items-center gap-3">
        <HardDrive class="w-5 h-5 text-bambu-green" />
        <div>
          <h2 class="text-lg font-semibold text-white">{$t('printerFiles.title')}</h2>
          <p class="text-sm text-bambu-gray">{printerName}</p>
        </div>
      </div>
      <div class="flex items-center gap-4">
        {#if storageData && (storageData.used_bytes != null || storageData.free_bytes != null)}<div
            class="text-sm text-bambu-gray flex items-center gap-2"
          >
            {#if storageData.used_bytes != null}<span>
                {$t('printerFiles.storageUsed')}
                {formatStorageSize(storageData.used_bytes)}
              </span>{/if}
            {#if storageData.used_bytes != null && storageData.free_bytes != null}<span
                class="text-bambu-dark-tertiary"
              >
                |
              </span>{/if}
            {#if storageData.free_bytes != null}<span>
                {$t('printerFiles.storageFree')}
                {formatStorageSize(storageData.free_bytes)}
              </span>{/if}
          </div>{/if}
        <button
          onclick={onClose}
          class="text-bambu-gray hover:text-white transition-colors"
          title="Close file manager"
          aria-label="Close file manager"
        >
          <X class="w-5 h-5" />
        </button>
      </div>
    </div>

    <div
      class="flex items-center gap-2 p-3 border-b border-bambu-dark-tertiary bg-bambu-dark/50 flex-shrink-0"
    >
      {#each quickDirs as dir (dir.path)}
        <button
          onclick={() => {
            navigateToFolder(dir.path);
            searchQuery = '';
          }}
          class={`px-3 py-1 text-sm rounded-full transition-colors ${currentPath === dir.path ? 'bg-bambu-green text-white' : 'bg-bambu-dark-tertiary text-bambu-gray hover:text-white'}`}
        >
          {dir.label}
        </button>
      {/each}
      <div class="flex-1"></div>
      <div class="relative">
        <Search class="absolute left-2.5 top-1/2 -translate-y-1/2 w-4 h-4 text-bambu-gray" />
        <input
          type="text"
          placeholder={$t('printerFiles.filterPlaceholder')}
          value={searchQuery}
          oninput={(e) => (searchQuery = e.currentTarget.value)}
          class="w-40 pl-8 pr-3 py-1.5 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white text-sm focus:border-bambu-green focus:outline-none"
        />
      </div>
      <div class="relative flex items-center gap-1">
        <ArrowUpDown class="w-4 h-4 text-bambu-gray" />
        <select
          value={sortBy}
          onchange={(e) => (sortBy = e.currentTarget.value as SortOption)}
          class="appearance-none bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white text-sm py-1.5 pl-2 pr-6 focus:border-bambu-green focus:outline-none cursor-pointer"
          title="Sort files"
          aria-label="Sort files"
        >
          {#each SORT_OPTIONS as option (option.value)}
            <option value={option.value}>
              {option.label}
            </option>
          {/each}
        </select>
      </div>
      <Button variant="secondary" size="sm" onclick={() => refetch()} disabled={isLoading}>
        <RefreshCw class={`w-4 h-4 ${isLoading ? 'animate-spin' : ''}`} />
      </Button>
    </div>

    <div class="flex items-center gap-2 px-4 py-2 bg-bambu-dark text-sm flex-shrink-0">
      <button
        onclick={navigateUp}
        disabled={currentPath === '/'}
        class="p-1 rounded hover:bg-bambu-dark-tertiary disabled:opacity-50 disabled:cursor-not-allowed"
        title="Go to parent folder"
        aria-label="Go to parent folder"
      >
        <ChevronLeft class="w-4 h-4" />
      </button>
      <span class="text-bambu-gray font-mono">{currentPath}</span>
    </div>

    <div class="flex-1 overflow-y-auto p-2 min-h-0">
      {#if isLoading}<div class="flex items-center justify-center py-12">
          <Loader2 class="w-8 h-8 text-bambu-green animate-spin" />
        </div>{:else}{#if isError}<div
            role="alert"
            class="flex flex-col items-center gap-3 py-12 text-bambu-gray-light"
          >
            <p>{$t('printerFiles.failedToLoad')}</p>
            <Button onclick={() => refetch()} disabled={isFetching}>
              {$t('common.retry')}
            </Button>
          </div>{:else}{#if !data?.files?.length}<div class="text-center py-12 text-bambu-gray">
              No files in this directory
            </div>{:else}<div class="space-y-1">
              {#each [...data.files]
                .filter((file) => !searchQuery || file.name.toLowerCase().includes(searchQuery.toLowerCase()))
                .sort((a, b) => {
                  if (a.is_directory && !b.is_directory) return -1;
                  if (!a.is_directory && b.is_directory) return 1;
                  switch (sortBy) {
                    case 'name-asc':
                      return a.name.localeCompare(b.name);
                    case 'name-desc':
                      return b.name.localeCompare(a.name);
                    case 'size-asc':
                      return a.size - b.size;
                    case 'size-desc':
                      return b.size - a.size;
                    case 'date-asc': {
                      const aTime = a.mtime ? (parseUTCDate(a.mtime)?.getTime() ?? 0) : 0;
                      const bTime = b.mtime ? (parseUTCDate(b.mtime)?.getTime() ?? 0) : 0;
                      return aTime - bTime;
                    }
                    case 'date-desc': {
                      const aTime = a.mtime ? (parseUTCDate(a.mtime)?.getTime() ?? 0) : 0;
                      const bTime = b.mtime ? (parseUTCDate(b.mtime)?.getTime() ?? 0) : 0;
                      return bTime - aTime;
                    }
                    default:
                      return a.name.localeCompare(b.name);
                  }
                }) as file (file.path)}
                {@const FileIcon = getFileIcon(file.name, file.is_directory)}
                {@const isSelected = selectedFiles.has(file.path)}
                <div
                  class={`flex items-center gap-3 p-2 rounded-lg cursor-pointer transition-colors ${isSelected ? 'bg-bambu-green/20 border border-bambu-green/50' : 'hover:bg-bambu-dark-tertiary'}`}
                >
                  {#if !file.is_directory}<button
                      aria-label={file.name}
                      aria-pressed={isSelected}
                      onclick={(e) => toggleFileSelection(file.path, e)}
                      class="flex-shrink-0 text-bambu-gray hover:text-white"
                    >
                      {#if isSelected}<CheckSquare class="w-5 h-5 text-bambu-green" />{:else}<Square
                          class="w-5 h-5"
                        />{/if}
                    </button>{/if}
                  <FileIcon
                    class={`w-5 h-5 flex-shrink-0 ${file.is_directory ? 'text-bambu-green' : 'text-bambu-gray'}`}
                  />
                  {#if file.is_directory}<button
                      type="button"
                      class="flex-1 text-white truncate text-left"
                      onclick={() => navigateToFolder(file.path)}
                    >
                      {file.name}
                    </button>{:else}<span class="flex-1 text-white truncate">{file.name}</span>{/if}
                  {#if !file.is_directory}<div class="flex items-center gap-3">
                      <span class="text-sm text-bambu-gray">
                        {formatFileSize(file.size)}
                      </span>
                      {#if file.name.toLowerCase().endsWith('.3mf') || file.name
                          .toLowerCase()
                          .endsWith('.gcode') || file.name.toLowerCase().endsWith('.stl')}<button
                          onclick={(e) => {
                            e.stopPropagation();
                            viewerFile = {
                              path: file.path,
                              name: file.name,
                            };
                          }}
                          class="p-1 rounded hover:bg-bambu-dark text-bambu-gray hover:text-bambu-green"
                          title="3D View"
                        >
                          <Box class="w-4 h-4" />
                        </button>{/if}
                    </div>{/if}
                  {#if file.is_directory}<ChevronLeft class="w-4 h-4 text-bambu-gray rotate-180" />{/if}
                </div>
              {/each}
            </div>{/if}{/if}{/if}
    </div>

    <div
      class="flex items-center justify-between p-4 border-t border-bambu-dark-tertiary bg-bambu-dark/50 flex-shrink-0"
    >
      <div class="flex items-center gap-4">
        <div class="text-sm text-bambu-gray">
          {selectedFiles.size > 0
            ? `${selectedFiles.size} selected`
            : searchQuery
              ? `${data?.files?.filter((f) => f.name.toLowerCase().includes(searchQuery.toLowerCase())).length || 0} of ${data?.files?.length || 0} items`
              : `${data?.files?.length || 0} items`}
        </div>

        {#if data?.files?.some((f) => !f.is_directory)}<div class="flex items-center gap-2">
            {#if selectedFiles.size > 0}<button
                onclick={deselectAllFiles}
                class="flex items-center gap-1 text-xs text-bambu-gray hover:text-white transition-colors"
              >
                <MinusSquare class="w-4 h-4" />
                Deselect All
              </button>{:else}<button
                onclick={selectAllFiles}
                class="flex items-center gap-1 text-xs text-bambu-gray hover:text-white transition-colors"
              >
                <CheckSquare class="w-4 h-4" />
                Select All
              </button>{/if}
          </div>{/if}
      </div>
      <div class="flex gap-2">
        <Button
          variant="secondary"
          disabled={selectedFiles.size === 0 || downloadProgress !== null}
          onclick={handleDownload}
        >
          {#if downloadProgress}
            <Loader2 class="w-4 h-4 animate-spin" />
            {downloadProgress.current}/{downloadProgress.total}
          {:else}
            <Download class="w-4 h-4" />
            Download{selectedFiles.size > 1 ? ` (${selectedFiles.size})` : ''}
          {/if}
        </Button>
        <Button
          variant="secondary"
          disabled={selectedFiles.size === 0 ||
            deleteMutation.isPending ||
            data?.files?.some((file) => selectedFiles.has(file.path) && file.permissions === 'r')}
          onclick={handleDelete}
          class="text-red-700 hover:text-red-800 dark:text-red-400 dark:hover:text-red-300"
        >
          {#if deleteMutation.isPending}<Loader2 class="w-4 h-4 animate-spin" />{:else}<Trash2
              class="w-4 h-4"
            />{/if}
          {$t('printerFiles.deleteButton')}{selectedFiles.size > 1 ? ` (${selectedFiles.size})` : ''}
        </Button>
      </div>
    </div>
  </div>

  {#if filesToDelete.length > 0}<ConfirmModal
      title={filesToDelete.length > 1
        ? $t('printerFiles.deleteFiles', {
            count: filesToDelete.length,
          })
        : $t('fileManager.deleteFile')}
      message={filesToDelete.length > 1
        ? $t('printerFiles.deleteFilesConfirm', {
            count: filesToDelete.length,
          })
        : $t('printerFiles.deleteFileConfirm', {
            name: filesToDelete[0].split('/').pop(),
          })}
      confirmText={$t('common.delete')}
      variant="danger"
      onConfirm={() => {
        deleteMutation.mutate(filesToDelete);
      }}
      onCancel={() => (filesToDelete = [])}
    />{/if}

  {#if viewerFile}<PrinterFileViewerModal
      {printerId}
      filePath={viewerFile.path}
      filename={viewerFile.name}
      onClose={() => (viewerFile = null)}
    />{/if}
</div>
