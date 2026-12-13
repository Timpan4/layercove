<script lang="ts">
  import {
    FolderOpen,
    Loader2,
    Plus,
    Upload,
    Trash2,
    Download,
    FolderPlus,
    FileBox,
    HardDrive,
    File as FileIcon,
    MoveRight,
    CheckSquare,
    Square,
    LayoutGrid,
    List,
    Search,
    SortAsc,
    SortDesc,
    AlertTriangle,
    Filter,
    X,
    Cog,
    Play,
    Printer,
    Pencil,
    Image,
    User,
    Box,
    RefreshCw,
    Lock,
    FolderSymlink,
    Tag as TagIcon,
  } from '@lucide/svelte';
  import { t } from '../i18n';
  import Button from '../Button.svelte';
  import { onMount } from 'svelte';
  import { navigate, url } from '../router';
  import { auth, hasPermission } from '../auth.svelte';
  import { showToast } from '../toast.svelte';
  import {
    api,
    type LibraryFolderTree,
    type LibraryFileListItem,
    type LibraryFolderCreate,
    type LibraryFolderUpdate,
    type ExternalFolderCreate,
    type Permission,
  } from '../../api/client';
  import { parseUTCDate } from '../../utils/date';
  import { formatFileSize } from '../../utils/file';
  import { isSliceableFilename, isSlicedFilename } from './files/filenames';
  import { folderOptions } from './files/folders';
  import { resource } from './files/resource.svelte';
  import PrintModal from './dispatch/PrintModal.svelte';
  import NewFolderModal from './files/NewFolderModal.svelte';
  import ExternalFolderModal from './files/ExternalFolderModal.svelte';
  import LinkFolderModal from './files/LinkFolderModal.svelte';
  import MoveFilesModal from './files/MoveFilesModal.svelte';
  import RenameModal from './files/RenameModal.svelte';
  import FileUploadModal from './files/FileUploadModal.svelte';
  import ModelViewerModal from './files/ModelViewerModal.svelte';
  import SliceModal from './files/SliceModal.svelte';
  import RunWithPipelineModal from './files/RunWithPipelineModal.svelte';
  import BulkTagsPickerModal from './files/BulkTagsPickerModal.svelte';
  import LibraryTagsModal from './files/LibraryTagsModal.svelte';
  import ToolbarMoreMenu from './files/ToolbarMoreMenu.svelte';
  import FolderTreeItem from './files/FolderTreeItem.svelte';
  import FolderReadmePanel from './files/FolderReadmePanel.svelte';
  import PurgeOldFilesModal from './files/PurgeOldFilesModal.svelte';
  import FileCard from './files/FileCard.svelte';
  import ConfirmModal from './files/ConfirmModal.svelte';
  const toolbarMenuItemClass =
    'flex w-full items-center gap-2 whitespace-nowrap rounded px-3 py-2 text-left text-sm text-white hover:bg-bambu-dark-tertiary focus:bg-bambu-dark-tertiary focus:outline-none disabled:cursor-not-allowed disabled:text-bambu-gray disabled:hover:bg-transparent';
  type SortField = 'name' | 'date' | 'size' | 'type' | 'prints';
  type SortDirection = 'asc' | 'desc';
  const hasAnyPermission = (...permissions: Permission[]) =>
    auth.authorization.anyPermission(...permissions).allowed;
  const canLibraryFileAction = $derived(auth.authorization.libraryFileAction);
  const authEnabled = $derived(auth.authEnabled);
  let width = $state(window.innerWidth);
  const isMobile = $derived(width < 768);
  let selectedFolderId = $derived.by(() => {
    const id = Number($url.searchParams.get('folder'));
    return Number.isSafeInteger(id) && id > 0 ? id : null;
  });
  // Which top-level pseudo-view the sidebar shows when no specific folder is
  // selected: "internal" = files in Bambuddy's managed storage, "external" =
  // combined view across every linked external folder (#1621). Per-folder
  // selection bypasses this (selectedFolderId !== null disables the filter).
  let topLevelView = $state<'internal' | 'external'>('internal');
  let selectedFiles = $state<number[]>([]);
  const selectedIds = $derived(new Set(selectedFiles));
  let showNewFolderModal = $state(false);
  let showExternalFolderModal = $state(false);
  let showMoveModal = $state(false);
  let showUploadModal = $state(false);
  let droppedFiles = $state<File[]>([]);
  let showPurgeModal = $state(false);
  // Tag UI state (#1268). selectedTagIds is the AND-style filter applied to
  // the listing; setting it bypasses folder scoping on the server so
  // "every toy" works regardless of which folder is currently selected.
  let showTagsModal = $state(false);
  let showBulkTagsModal = $state(false);
  let selectedTagIds = $state<number[]>([]);
  let linkFolder = $state<LibraryFolderTree | null>(null);
  let deleteConfirm = $state<{ type: 'file' | 'folder' | 'bulk'; id: number; count?: number } | null>(null);
  let printFile = $state<LibraryFileListItem | null>(null);
  let sliceFile = $state<LibraryFileListItem | null>(null);
  let runPipelineFile = $state<LibraryFileListItem | null>(null);
  let runPipelineTriggerRef = $state<HTMLElement | null>(null);
  let renameItem = $state<{ type: 'file' | 'folder'; id: number; name: string } | null>(null);
  let thumbnailVersions = $state<Record<number, number>>({});
  let viewerFile = $state<LibraryFileListItem | null>(null);
  let viewMode = $state<'grid' | 'list'>(
    localStorage.getItem('library-view-mode') === 'list' ? 'list' : 'grid',
  );
  let wrapFolderNames = $state(localStorage.getItem('library-wrap-folders') === 'true');
  let collapseFoldersByDefault = $state(localStorage.getItem('library-collapse-folders') === 'true');
  let folderSortField = $state<'name' | 'activity'>(
    localStorage.getItem('library-folder-sort-field') === 'activity' ? 'activity' : 'name',
  );
  let folderSortDirection = $state<SortDirection>(
    localStorage.getItem('library-folder-sort-direction') === 'desc' ? 'desc' : 'asc',
  );
  let sidebarWidth = $state(Number(localStorage.getItem('library-sidebar-width')) || 256);
  let isResizing = $state(false);
  let sidebarRef = $state<HTMLDivElement | null>(null);
  $effect(() => {
    if (!isResizing) return;

    // Prevent text selection during resize
    document.body.style.userSelect = 'none';
    document.body.style.cursor = 'col-resize';

    const handleMouseMove = (e: MouseEvent) => {
      if (!sidebarRef) return;
      const containerRect = sidebarRef.parentElement?.getBoundingClientRect();
      if (!containerRect) return;
      // Calculate new width based on mouse position relative to container
      const newWidth = e.clientX - containerRect.left;
      // Clamp between 200px and 500px
      const clampedWidth = Math.min(500, Math.max(200, newWidth));
      sidebarWidth = clampedWidth;
    };

    const handleMouseUp = () => {
      isResizing = false;
      document.body.style.userSelect = '';
      document.body.style.cursor = '';
      // Save to localStorage
      localStorage.setItem('library-sidebar-width', String(sidebarWidth));
    };

    document.addEventListener('mousemove', handleMouseMove);
    document.addEventListener('mouseup', handleMouseUp);

    return () => {
      document.removeEventListener('mousemove', handleMouseMove);
      document.removeEventListener('mouseup', handleMouseUp);
      document.body.style.userSelect = '';
      document.body.style.cursor = '';
    };
  });
  let searchQuery = $state('');
  let filterType = $state<string>('all');
  let filterUsername = $state('');
  const savedSort = localStorage.getItem('library-sort-field');
  let sortField = $state<SortField>(
    savedSort === 'date' || savedSort === 'type' || savedSort === 'size' || savedSort === 'prints'
      ? savedSort
      : 'name',
  );
  let sortDirection = $state<SortDirection>(
    localStorage.getItem('library-sort-direction') === 'desc' ? 'desc' : 'asc',
  );
  const settingsRequest = resource(api.getSettings);
  const settings = $derived(settingsRequest.data);
  const capabilities = resource(() => (settings?.use_slicer_api ? api.getSlicerCapabilities() : undefined));
  const workbenchAvailable = $derived(capabilities.data?.capabilities?.process_schema === true);
  const tree = resource(() => api.getLibraryFolders());
  const folders = $derived(tree.data);
  const trash = resource(() =>
    hasAnyPermission('library:delete_own', 'library:delete_all') ? api.listLibraryTrash(1, 0) : undefined,
  );
  const trashCount = $derived(trash.data?.total);
  const tags = resource(api.getLibraryTags);
  const tagCatalog = $derived(tags.data ?? []);
  const libraryStats = resource(api.getLibraryStats);
  const stats = $derived(libraryStats.data);
  const userList = resource(() => (authEnabled ? api.getUsers() : undefined));
  const users = $derived(userList.data);

  // Search includes descendants. Tag matching applies across folder boundaries.
  const searchExpandsSubfolders = $derived(selectedFolderId !== null && searchQuery.trim().length > 0);
  const fileList = resource(() =>
    api.getLibraryFiles(
      selectedFolderId,
      false,
      undefined,
      selectedFolderId === null ? topLevelView : undefined,
      searchExpandsSubfolders,
      [...selectedTagIds].sort((a, b) => a - b),
    ),
  );
  const files = $derived(fileList.data);
  const isLoading = $derived((tree.loading && !folders) || (fileList.loading && !files));
  function refreshFiles() {
    fileList.refresh();
    tree.refresh();
    libraryStats.refresh();
    trash.refresh();
  }
  function refreshTags() {
    tags.refresh();
    fileList.refresh();
  }
  onMount(() => {
    window.addEventListener('layercove:slice-finished', refreshFiles);
    return () => window.removeEventListener('layercove:slice-finished', refreshFiles);
  });
  $effect(() => {
    if (!tags.data) return;
    const ids = new Set(tags.data.map((t) => t.id));
    const next = selectedTagIds.filter((id) => ids.has(id));
    if (next.length !== selectedTagIds.length) selectedTagIds = next;
  });
  function toggleTagFilter(id: number) {
    selectedTagIds = selectedTagIds.includes(id)
      ? selectedTagIds.filter((x) => x !== id)
      : [...selectedTagIds, id];
  }
  const sortedFolders = $derived.by(() => {
    if (!folders) return folders;
    const sortLevel = (items: LibraryFolderTree[]): LibraryFolderTree[] => {
      const sorted = [...items].sort((a, b) => {
        let comparison = 0;
        if (folderSortField === 'name') {
          comparison = a.name.localeCompare(b.name);
        } else {
          // activity: newest first on 'desc', oldest first on 'asc'.
          // Folders with no activity timestamp sort to the end regardless
          // of direction so an empty folder doesn't elbow a recently-used one.
          const aTs = a.latest_activity_at ? new Date(a.latest_activity_at).getTime() : null;
          const bTs = b.latest_activity_at ? new Date(b.latest_activity_at).getTime() : null;
          if (aTs === null && bTs === null) {
            comparison = a.name.localeCompare(b.name);
          } else if (aTs === null) {
            return 1;
          } else if (bTs === null) {
            return -1;
          } else {
            comparison = aTs - bTs;
          }
        }
        return folderSortDirection === 'asc' ? comparison : -comparison;
      });
      return sorted.map((f) => ({ ...f, children: sortLevel(f.children) }));
    };
    return sortLevel(folders);
  });
  // Get unique file types for filter dropdown
  const fileTypes = $derived.by(() => {
    if (!files) return [];
    const types = new Set(files.map((f) => f.file_type));
    return Array.from(types).sort();
  });

  // Filter and sort files
  const filteredAndSortedFiles = $derived.by(() => {
    if (!files) return [];

    let result = [...files];

    // Apply search filter
    if (searchQuery.trim()) {
      const query = searchQuery.toLowerCase();
      result = result.filter(
        (f) =>
          f.filename.toLowerCase().includes(query) ||
          (f.print_name && f.print_name.toLowerCase().includes(query)),
      );
    }

    // Apply type filter
    if (filterType !== 'all') {
      result = result.filter((f) => f.file_type === filterType);
    }

    // Apply username filter
    if (filterUsername.trim()) {
      const query = filterUsername.toLowerCase();
      result = result.filter(
        (f) => f.created_by_username && f.created_by_username.toLowerCase().includes(query),
      );
    }

    // Apply sorting
    result.sort((a, b) => {
      let comparison = 0;
      switch (sortField) {
        case 'name':
          comparison = (a.print_name || a.filename).localeCompare(b.print_name || b.filename);
          break;
        case 'date':
          comparison =
            (parseUTCDate(a.created_at)?.getTime() ?? 0) - (parseUTCDate(b.created_at)?.getTime() ?? 0);
          break;
        case 'size':
          comparison = a.file_size - b.file_size;
          break;
        case 'type':
          comparison = a.file_type.localeCompare(b.file_type);
          break;
        case 'prints':
          comparison = a.print_count - b.print_count;
          break;
      }
      return sortDirection === 'asc' ? comparison : -comparison;
    });

    return result;
  });

  // Check if disk space is low
  const isDiskSpaceLow = $derived.by(() => {
    if (!stats || !settings) return false;
    const thresholdBytes = (settings.library_disk_warning_gb || 5) * 1024 * 1024 * 1024;
    return stats.disk_free_bytes < thresholdBytes;
  });
  const folderList = $derived(folderOptions(sortedFolders ?? []));
  const hasExternalFolders = $derived(folderList.some(({ folder }) => folder.is_external));
  const selectedFolder = $derived(folderList.find(({ folder }) => folder.id === selectedFolderId)?.folder);
  const selectedSlicedFiles = $derived(
    files?.filter((f) => selectedIds.has(f.id) && isSlicedFilename(f.filename)) ?? [],
  );
  function handleFileSelect(id: number) {
    selectedFiles = selectedIds.has(id) ? selectedFiles.filter((x) => x !== id) : [...selectedFiles, id];
  }
  function handleSelectAll() {
    selectedFiles = filteredAndSortedFiles.map((f) => f.id);
  }
  function handleDeselectAll() {
    selectedFiles = [];
  }
  function handleViewModeChange(mode: 'grid' | 'list') {
    viewMode = mode;
    localStorage.setItem('library-view-mode', mode);
  }
  function message(err: unknown) {
    return err instanceof Error ? err.message : String(err);
  }
  async function handleDownload(id: number) {
    try {
      await api.downloadLibraryFile(id);
    } catch (err) {
      showToast(message(err), 'error');
    }
  }
  let busy = $state('');
  async function change(action: string, work: () => Promise<string | void>) {
    if (busy) return;
    busy = action;
    try {
      const success = await work();
      if (success) showToast(success, 'success');
    } catch (err) {
      showToast(message(err), 'error');
    } finally {
      busy = '';
    }
  }
  function createFolder(data: LibraryFolderCreate) {
    return change('createFolder', async () => {
      await api.createLibraryFolder(data);
      tree.refresh();
      showNewFolderModal = false;
      return $t('fileManager.toast.folderCreated');
    });
  }
  function createExternalFolder(data: ExternalFolderCreate) {
    return change('createExternalFolder', async () => {
      const folder = await api.createExternalFolder(data);
      showExternalFolderModal = false;
      selectedFolderId = folder.id;
      try {
        await api.scanExternalFolder(folder.id);
      } finally {
        refreshFiles();
      }
      return $t('fileManager.toast.externalFolderLinked');
    });
  }
  function scanExternalFolder(id: number) {
    return change('scanExternalFolder', async () => {
      const { added, removed } = await api.scanExternalFolder(id);
      refreshFiles();
      return $t('fileManager.toast.folderScanned', { added, removed });
    });
  }
  function handleDeleteConfirm() {
    const target = deleteConfirm;
    if (!target) return;
    return change('delete', async () => {
      let label: string;
      if (target.type === 'folder') {
        await api.deleteLibraryFolder(target.id);
        if (target.id === selectedFolderId) selectedFolderId = null;
        label = $t('fileManager.toast.folderDeleted');
      } else if (target.type === 'file') {
        await api.deleteLibraryFile(target.id);
        selectedFiles = selectedFiles.filter((id) => id !== target.id);
        label = $t('fileManager.toast.fileDeleted');
      } else {
        await api.bulkDeleteLibrary(selectedFiles, []);
        label = $t('fileManager.toast.filesDeleted', { count: selectedFiles.length });
        selectedFiles = [];
      }
      deleteConfirm = null;
      refreshFiles();
      return label;
    });
  }
  function moveFiles(folderId: number | null) {
    return change('moveFiles', async () => {
      await api.moveLibraryFiles(selectedFiles, folderId);
      selectedFiles = [];
      showMoveModal = false;
      refreshFiles();
      return $t('fileManager.toast.filesMoved');
    });
  }
  function updateFolder(data: LibraryFolderUpdate) {
    const target = linkFolder;
    if (!target) return;
    return change('updateFolder', async () => {
      await api.updateLibraryFolder(target.id, data);
      tree.refresh();
      linkFolder = null;
      return $t(
        data.project_id === 0 && data.archive_id === 0
          ? 'fileManager.toast.folderUnlinked'
          : 'fileManager.toast.folderLinked',
      );
    });
  }
  function rename(name: string) {
    const target = renameItem;
    if (!target) return;
    return change('rename', async () => {
      if (target.type === 'file') await api.updateLibraryFile(target.id, { filename: name });
      else await api.updateLibraryFolder(target.id, { name });
      renameItem = null;
      refreshFiles();
      return $t(target.type === 'file' ? 'fileManager.toast.fileRenamed' : 'fileManager.toast.folderRenamed');
    });
  }
  function generateThumbnails(id?: number) {
    return change('thumbnails', async () => {
      const result = await api.batchGenerateStlThumbnails(
        id === undefined ? { all_missing: true } : { file_ids: [id] },
      );
      fileList.refresh();
      const now = Date.now();
      for (const entry of result.results) if (entry.success) thumbnailVersions[entry.file_id] = now;
      if (id !== undefined) {
        if (result.succeeded) showToast($t('fileManager.toast.thumbnailGenerated'), 'success');
        else
          showToast(
            $t('fileManager.toast.failedToGenerateThumbnail', {
              error: result.results[0]?.error || 'Unknown error',
            }),
            'error',
          );
        return;
      }
      if (result.succeeded > 0 && result.failed === 0) {
        showToast($t('fileManager.toast.thumbnailsGenerated', { count: result.succeeded }), 'success');
      } else if (result.succeeded > 0 && result.failed > 0) {
        showToast(
          $t('fileManager.toast.thumbnailsGeneratedPartial', {
            succeeded: result.succeeded,
            failed: result.failed,
          }),
          'success',
        );
      } else if (result.processed === 0) {
        showToast($t('fileManager.toast.noStlMissingThumbnails'), 'info');
      } else {
        showToast(
          $t('fileManager.toast.failedToGenerateThumbnails', {
            error: result.results[0]?.error || 'Unknown error',
          }),
          'error',
        );
      }
    });
  }
  let isDraggingOver = $state(false);
  const canDrop = $derived(hasPermission('library:upload') && !showUploadModal);
  function dragOver(e: DragEvent) {
    if (!canDrop || !e.dataTransfer?.types.includes('Files')) return;
    e.preventDefault();
    isDraggingOver = true;
  }
  function dragLeave(e: DragEvent) {
    if (
      e.currentTarget instanceof Node &&
      e.relatedTarget instanceof Node &&
      e.currentTarget.contains(e.relatedTarget)
    )
      return;
    isDraggingOver = false;
  }
  function drop(e: DragEvent) {
    if (!canDrop || !e.dataTransfer?.files.length) return;
    e.preventDefault();
    isDraggingOver = false;
    droppedFiles = Array.from(e.dataTransfer.files);
    showUploadModal = true;
  }
</script>

<svelte:window
  bind:innerWidth={width}
  ondragend={() => (isDraggingOver = false)}
  ondrop={() => (isDraggingOver = false)}
  onkeydown={(e) => {
    if (e.key === 'Escape') isDraggingOver = false;
  }}
/>
<div
  class="p-4 pb-20 md:p-8 min-h-[calc(100vh-64px)] lg:h-[calc(100vh-64px)] flex flex-col relative"
  role="presentation"
  ondragenter={dragOver}
  ondragover={dragOver}
  ondragleave={dragLeave}
  ondrop={drop}
>
  {#if isDraggingOver}<div
      class="fixed inset-0 z-50 bg-bambu-dark/90 flex items-center justify-center pointer-events-none"
    >
      <div class="border-4 border-dashed border-bambu-green rounded-xl p-12 text-center">
        <Upload class="w-16 h-16 mx-auto mb-4 text-bambu-green" />
        <p class="text-2xl font-semibold text-white mb-2">{$t('fileManager.dropFilesHere')}</p>
        <p class="text-bambu-gray">{$t('fileManager.releaseToUpload')}</p>
      </div>
    </div>{/if}

  <div class="flex flex-col sm:flex-row sm:items-center justify-between gap-4 mb-6">
    <div>
      <h1 class="text-2xl font-bold text-white flex items-center gap-3">
        <FolderOpen class="w-7 h-7 text-bambu-green" />
        {$t('fileManager.title')}
      </h1>
      <p class="text-bambu-gray mt-1">
        {$t('fileManager.subtitle')}
      </p>
    </div>
    <div class="flex flex-wrap items-center gap-2">
      <div class="flex items-center bg-bambu-dark rounded-lg p-1">
        <button
          onclick={() => handleViewModeChange('grid')}
          class={`p-1.5 rounded transition-colors ${
            viewMode === 'grid' ? 'bg-bambu-dark-secondary text-white' : 'text-bambu-gray hover:text-white'
          }`}
          title={$t('fileManager.gridView')}
        >
          <LayoutGrid class="w-4 h-4" />
        </button>
        <button
          onclick={() => handleViewModeChange('list')}
          class={`p-1.5 rounded transition-colors ${
            viewMode === 'list' ? 'bg-bambu-dark-secondary text-white' : 'text-bambu-gray hover:text-white'
          }`}
          title={$t('fileManager.listView')}
        >
          <List class="w-4 h-4" />
        </button>
      </div>
      <Button
        variant="secondary"
        onclick={() => (showNewFolderModal = true)}
        disabled={!hasPermission('library:upload')}
        title={!hasPermission('library:upload') ? $t('fileManager.noPermissionCreateFolder') : undefined}
      >
        <FolderPlus class="w-4 h-4 mr-2" />
        {$t('fileManager.newFolder')}
      </Button>
      <ToolbarMoreMenu label={$t('fileManager.moreActions')}>
        <button
          type="button"
          role="menuitem"
          onclick={() => generateThumbnails()}
          disabled={busy === 'thumbnails' || !hasAnyPermission('library:update_own', 'library:update_all')}
          title={!hasAnyPermission('library:update_own', 'library:update_all')
            ? $t('fileManager.noPermissionGenerateThumbnail')
            : $t('fileManager.generateThumbnailsForMissing')}
          class={toolbarMenuItemClass}
        >
          {#if busy === 'thumbnails'}<Loader2 class="w-4 h-4 animate-spin" />{:else}<Image
              class="w-4 h-4"
            />{/if}
          {$t('fileManager.generateThumbnails')}
        </button>
        <button
          type="button"
          role="menuitem"
          onclick={() => (showExternalFolderModal = true)}
          disabled={!hasPermission('library:upload')}
          title={!hasPermission('library:upload')
            ? $t('fileManager.noPermissionCreateFolder')
            : $t('fileManager.linkExternalFolder')}
          class={toolbarMenuItemClass}
        >
          <FolderSymlink class="w-4 h-4" />
          {$t('fileManager.linkExternal')}
        </button>
        <button
          type="button"
          role="menuitem"
          onclick={() => (showTagsModal = true)}
          title={$t('fileManager.tags.manageTitle')}
          class={toolbarMenuItemClass}
        >
          <TagIcon class="w-4 h-4" />
          {$t('fileManager.tags.manage')}
        </button>
        {#if hasPermission('library:purge')}<button
            type="button"
            role="menuitem"
            onclick={() => (showPurgeModal = true)}
            title={$t('libraryPurge.headerTooltip')}
            class={toolbarMenuItemClass}
          >
            <Trash2 class="w-4 h-4" />
            {$t('libraryPurge.headerButton')}
          </button>{/if}
        {#if hasAnyPermission('library:delete_own', 'library:delete_all')}<a
            role="menuitem"
            href={'/files/trash'}
            title={$t('libraryTrash.headerTooltip')}
            class={toolbarMenuItemClass}
          >
            <Trash2 class="w-4 h-4" />
            {$t('libraryTrash.headerButton')}
            {#if typeof trashCount === 'number' && trashCount > 0}<span
                class="ml-auto px-1.5 py-0.5 text-xs rounded-full bg-bambu-green/20 text-bambu-green"
              >
                {trashCount}
              </span>{/if}
          </a>{/if}
      </ToolbarMoreMenu>
      <Button
        onclick={() => (showUploadModal = true)}
        disabled={!hasPermission('library:upload')}
        title={!hasPermission('library:upload') ? $t('fileManager.noPermissionUpload') : undefined}
      >
        <Upload class="w-4 h-4 mr-2" />
        {$t('common.upload')}
      </Button>
    </div>
  </div>

  {#if isDiskSpaceLow && stats && settings}<div
      class="flex items-center gap-3 mb-4 p-3 bg-amber-500/10 border border-amber-500/30 rounded-lg"
    >
      <AlertTriangle class="w-5 h-5 text-amber-500 flex-shrink-0" />
      <div class="flex-1">
        <p class="text-sm text-amber-500 font-medium">{$t('fileManager.lowDiskSpaceWarning')}</p>
        <p class="text-xs text-amber-500/80">
          {$t('fileManager.lowDiskSpaceDetails', {
            free: formatFileSize(stats.disk_free_bytes),
            total: formatFileSize(stats.disk_total_bytes),
            threshold: settings.library_disk_warning_gb,
          })}
        </p>
      </div>
    </div>{/if}

  {#if stats}<div
      class="flex flex-wrap items-center gap-3 sm:gap-6 mb-6 p-3 bg-bambu-dark-secondary rounded-lg border border-bambu-dark-tertiary"
    >
      <div class="flex items-center gap-2 text-sm">
        <FileIcon class="w-4 h-4 text-bambu-green" />
        <span class="text-bambu-gray">{$t('fileManager.files')}:</span><span class="text-white font-medium">
          {stats.total_files}
        </span>
      </div>
      <div class="flex items-center gap-2 text-sm">
        <FolderOpen class="w-4 h-4 text-blue-600 dark:text-blue-400" />
        <span class="text-bambu-gray">{$t('fileManager.folders')}:</span>
        <span class="text-white font-medium">{stats.total_folders}</span>
      </div>
      <div class="flex items-center gap-2 text-sm">
        <HardDrive class="w-4 h-4 text-amber-600 dark:text-amber-400" />
        <span class="text-bambu-gray">{$t('fileManager.size')}:</span>
        <span class="text-white font-medium">{formatFileSize(stats.total_size_bytes)}</span>
      </div>
      <div class="flex items-center gap-2 text-sm sm:ml-auto">
        <span class="text-bambu-gray">{$t('fileManager.free')}:</span>
        <span class={`font-medium ${isDiskSpaceLow ? 'text-amber-500' : 'text-white'}`}>
          {formatFileSize(stats.disk_free_bytes)}
        </span>
      </div>
    </div>{/if}

  <div class="flex-1 flex flex-col lg:flex-row gap-4 lg:gap-6 min-h-0">
    <div class="lg:hidden">
      <select
        aria-label={$t('fileManager.folders')}
        value={selectedFolderId ?? `__top:${topLevelView}`}
        onchange={(e) => {
          const v = e.currentTarget.value;
          if (v.startsWith('__top:')) {
            selectedFolderId = null;
            topLevelView = v === '__top:external' ? 'external' : 'internal';
          } else {
            selectedFolderId = parseInt(v, 10);
          }
        }}
        class="w-full bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg px-3 py-2.5 text-white focus:outline-none focus:border-bambu-green"
      >
        <option value="__top:internal">📁 {$t('fileManager.allFiles')}</option>
        {#if hasExternalFolders}<option value="__top:external">
            🔗 {$t('fileManager.allExternal')}
          </option>{/if}
        {#each folderList as { folder, depth } (folder.id)}
          <option value={folder.id}>
            {'│ '.repeat(depth)}📂 {folder.name}
            {folder.file_count > 0 ? '(' + folder.file_count + ')' : ''}
          </option>
        {/each}
      </select>
    </div>

    <div
      bind:this={sidebarRef}
      class="hidden lg:flex flex-shrink-0 bg-bambu-dark-secondary rounded-lg border border-bambu-dark-tertiary overflow-hidden flex-col relative"
      style:width={`${sidebarWidth}px`}
    >
      <div
        class={`absolute right-0 top-0 bottom-0 w-1.5 cursor-col-resize z-10 group/resize flex items-center justify-center transition-colors ${
          isResizing ? 'bg-bambu-green' : 'hover:bg-bambu-green/50'
        }`}
        role="presentation"
        onmousedown={(e) => {
          e.preventDefault();
          isResizing = true;
        }}
        ondblclick={() => {
          sidebarWidth = 256;
          localStorage.setItem('library-sidebar-width', '256');
        }}
        title={$t('fileManager.dragToResizeTooltip')}
      >
        <div
          class={`flex flex-col gap-1 opacity-0 group-hover/resize:opacity-100 transition-opacity ${isResizing ? 'opacity-100' : ''}`}
        >
          <div class="w-0.5 h-0.5 rounded-full bg-white/70"></div>
          <div class="w-0.5 h-0.5 rounded-full bg-white/70"></div>
          <div class="w-0.5 h-0.5 rounded-full bg-white/70"></div>
        </div>
      </div>
      <div class="p-3 border-b border-bambu-dark-tertiary flex items-center justify-between">
        <h2 class="text-sm font-medium text-white">{$t('fileManager.folders')}</h2>
        <div class="flex items-center gap-1">
          <select
            value={folderSortField}
            onchange={(e) => {
              const v = e.currentTarget.value === 'activity' ? 'activity' : 'name';
              folderSortField = v;
              localStorage.setItem('library-folder-sort-field', v);
            }}
            class="text-xs px-1 py-0.5 rounded bg-bambu-dark border border-bambu-dark-tertiary text-bambu-gray focus:outline-none focus:border-bambu-green"
            title={$t('fileManager.folderSort')}
            aria-label={$t('fileManager.folderSort')}
          >
            <option value="name">{$t('fileManager.folderSortByName')}</option>
            <option value="activity">{$t('fileManager.folderSortByActivity')}</option>
          </select>
          <button
            onclick={() => {
              const newValue = folderSortDirection === 'asc' ? 'desc' : 'asc';
              folderSortDirection = newValue;
              localStorage.setItem('library-folder-sort-direction', newValue);
            }}
            class="text-bambu-gray hover:text-white hover:bg-bambu-dark p-1 rounded transition-colors"
            title={folderSortDirection === 'asc' ? $t('fileManager.ascending') : $t('fileManager.descending')}
            aria-label={folderSortDirection === 'asc'
              ? $t('fileManager.ascending')
              : $t('fileManager.descending')}
          >
            {#if folderSortDirection === 'asc'}<SortAsc class="w-3.5 h-3.5" />{:else}<SortDesc
                class="w-3.5 h-3.5"
              />{/if}
          </button>
          <button
            onclick={() => {
              const newValue = !collapseFoldersByDefault;
              collapseFoldersByDefault = newValue;
              localStorage.setItem('library-collapse-folders', String(newValue));
            }}
            class={`text-xs px-1.5 py-0.5 rounded transition-colors ${
              collapseFoldersByDefault
                ? 'bg-bambu-green/20 text-bambu-green'
                : 'text-bambu-gray hover:text-white hover:bg-bambu-dark'
            }`}
            title={collapseFoldersByDefault
              ? $t('fileManager.expandFoldersByDefault')
              : $t('fileManager.collapseFoldersByDefault')}
          >
            {$t('fileManager.collapse')}
          </button>
          <button
            onclick={() => {
              const newValue = !wrapFolderNames;
              wrapFolderNames = newValue;
              localStorage.setItem('library-wrap-folders', String(newValue));
            }}
            class={`text-xs px-1.5 py-0.5 rounded transition-colors ${
              wrapFolderNames
                ? 'bg-bambu-green/20 text-bambu-green'
                : 'text-bambu-gray hover:text-white hover:bg-bambu-dark'
            }`}
            title={wrapFolderNames
              ? $t('fileManager.disableTextWrapping')
              : $t('fileManager.enableTextWrapping')}
          >
            {$t('fileManager.wrap')}
          </button>
        </div>
      </div>
      <div class="flex-1 overflow-y-auto p-2">
        <button
          class={`flex items-center gap-2 px-2 py-1.5 rounded cursor-pointer transition-colors ${
            selectedFolderId === null && topLevelView === 'internal'
              ? 'bg-bambu-green/20 text-bambu-green'
              : 'hover:bg-bambu-dark text-white'
          }`}
          onclick={() => {
            selectedFolderId = null;
            topLevelView = 'internal';
          }}
        >
          <FileBox class="w-4 h-4" />
          <span class="text-sm">{$t('fileManager.allFiles')}</span>
        </button>

        {#if hasExternalFolders}<button
            class={`flex items-center gap-2 px-2 py-1.5 rounded cursor-pointer transition-colors ${
              selectedFolderId === null && topLevelView === 'external'
                ? 'bg-bambu-green/20 text-bambu-green'
                : 'hover:bg-bambu-dark text-white'
            }`}
            onclick={() => {
              selectedFolderId = null;
              topLevelView = 'external';
            }}
          >
            <FolderSymlink class="w-4 h-4 text-purple-600 dark:text-purple-400" />
            <span class="text-sm">{$t('fileManager.allExternal')}</span>
          </button>{/if}

        {#each sortedFolders as folder (`${folder.id}-${collapseFoldersByDefault ? 'c' : 'e'}`)}
          <FolderTreeItem
            {folder}
            {selectedFolderId}
            onSelect={(value) => (selectedFolderId = value)}
            onDelete={(id) => (deleteConfirm = { type: 'folder', id })}
            onLink={(value) => (linkFolder = value)}
            onRename={(f) => (renameItem = { type: 'folder', id: f.id, name: f.name })}
            wrapNames={wrapFolderNames}
            defaultExpanded={!collapseFoldersByDefault}
          />
        {/each}
      </div>
    </div>

    <div class="flex-1 flex flex-col min-w-0 min-h-0">
      {#if selectedFolderId !== null}<FolderReadmePanel folderId={selectedFolderId} />{/if}

      {#if tagCatalog.length > 0}<div
          class="mb-3 flex flex-wrap items-center gap-2 p-2 sm:p-3 bg-bambu-dark-secondary rounded-lg border border-bambu-dark-tertiary"
        >
          <span class="text-xs text-bambu-gray font-medium shrink-0">
            {$t('fileManager.tags.filterLabel')}
          </span>
          {#each tagCatalog as tg}
            {@const active = selectedTagIds.includes(tg.id)}
            <button
              type="button"
              onclick={() => toggleTagFilter(tg.id)}
              class={active
                ? 'inline-flex items-center gap-1 px-2 py-0.5 rounded-full text-xs bg-bambu-green/20 text-bambu-green border border-bambu-green/40 hover:bg-bambu-green/30 transition-colors'
                : 'inline-flex items-center gap-1 px-2 py-0.5 rounded-full text-xs bg-bambu-dark text-bambu-gray border border-bambu-dark-tertiary hover:text-white hover:border-bambu-green/40 transition-colors'}
              title={tg.name}
            >
              <TagIcon class="w-3 h-3" />
              <span>{tg.name}</span>
              {#if active}<X class="w-3 h-3" />{/if}
            </button>
          {/each}
          {#if selectedTagIds.length > 0}<button
              type="button"
              onclick={() => (selectedTagIds = [])}
              class="ml-auto text-xs text-bambu-gray hover:text-white shrink-0"
            >
              {$t('fileManager.tags.clearAll')}
            </button>{/if}
        </div>{/if}

      {#if selectedFolder?.is_external}<div
          class="flex items-center gap-3 mb-4 p-3 bg-purple-50 dark:bg-purple-500/10 border border-purple-300 dark:border-purple-500/30 rounded-lg"
        >
          <FolderSymlink class="w-5 h-5 text-purple-600 dark:text-purple-400 flex-shrink-0" />
          <div class="flex-1 min-w-0">
            <div class="flex items-center gap-2">
              <span class="text-sm font-medium text-purple-700 dark:text-purple-300">
                {$t('fileManager.externalFolder')}
              </span>
              {#if selectedFolder.external_readonly}<span
                  class="text-xs px-1.5 py-0.5 rounded bg-amber-100 dark:bg-amber-500/20 text-amber-700 dark:text-amber-400 flex items-center gap-1"
                >
                  <Lock class="w-3 h-3" />
                  {$t('fileManager.readOnly')}
                </span>{/if}
            </div>
            <p class="text-xs text-bambu-gray truncate font-mono" title={selectedFolder.external_path || ''}>
              {selectedFolder.external_path}
            </p>
          </div>
          <Button
            variant="secondary"
            size="sm"
            onclick={() => selectedFolderId && scanExternalFolder(selectedFolderId)}
            disabled={busy === 'scanExternalFolder'}
            title={$t('fileManager.scanFolder')}
          >
            {#if busy === 'scanExternalFolder'}<Loader2 class="w-4 h-4 animate-spin" />{:else}<RefreshCw
                class="w-4 h-4"
              />{/if}
            <span class="ml-1.5">{$t('fileManager.scanFolder')}</span>
          </Button>
        </div>{/if}

      {#if files && files.length > 0}<div
          class="flex flex-wrap items-center gap-2 sm:gap-3 mb-4 p-2 sm:p-3 bg-bambu-dark-secondary rounded-lg border border-bambu-dark-tertiary sticky top-0 z-10 lg:static"
        >
          <div class="relative w-full sm:w-auto sm:flex-1 sm:max-w-xs">
            <Search class="absolute left-3 top-1/2 -translate-y-1/2 w-4 h-4 text-bambu-gray" />
            <input
              type="text"
              placeholder={$t('fileManager.searchFiles')}
              value={searchQuery}
              oninput={(e) => (searchQuery = e.currentTarget.value)}
              class="w-full pl-9 pr-3 py-1.5 bg-bambu-dark border border-bambu-dark-tertiary rounded text-sm text-white placeholder-bambu-gray focus:outline-none focus:border-bambu-green"
            />
            {#if searchExpandsSubfolders}<span
                class="absolute -bottom-4 left-0 text-[10px] text-bambu-gray whitespace-nowrap"
                title={$t('fileManager.searchSubfoldersHint')}
              >
                {$t('fileManager.searchSubfoldersHint')}
              </span>{/if}
          </div>

          <div class="flex items-center gap-2">
            <Filter class="w-4 h-4 text-bambu-gray hidden sm:block" />
            <select
              value={filterType}
              onchange={(e) => (filterType = e.currentTarget.value)}
              class="bg-bambu-dark border border-bambu-dark-tertiary rounded px-2 py-1.5 text-sm text-white focus:outline-none focus:border-bambu-green"
            >
              <option value="all">{$t('fileManager.allTypes')}</option>
              {#each fileTypes as type (type)}
                <option value={type}>
                  {type.toUpperCase()}
                </option>
              {/each}
            </select>
          </div>

          {#if authEnabled}<div class="relative">
              <input
                type="text"
                placeholder={$t('fileManager.filterByUser', { defaultValue: 'Filter by user' })}
                value={filterUsername}
                oninput={(e) => (filterUsername = e.currentTarget.value)}
                list="usernames-list"
                class={`w-32 sm:w-40 px-2 py-1.5 bg-bambu-dark border border-bambu-dark-tertiary rounded text-sm text-white placeholder-bambu-gray focus:outline-none focus:border-bambu-green ${filterUsername ? 'pr-7' : ''}`}
                style={filterUsername ? 'appearance: textfield' : undefined}
              />
              {#if filterUsername}<button
                  onclick={() => (filterUsername = '')}
                  class="absolute right-2 top-1/2 -translate-y-1/2 text-bambu-gray hover:text-white z-10"
                >
                  <X class="w-3 h-3" />
                </button>{/if}
              <datalist id="usernames-list">
                {#each users as user (user.id)}
                  <option value={user.username}></option>
                {/each}
              </datalist>
            </div>{/if}

          <div class="flex items-center gap-2">
            <select
              value={sortField}
              onchange={(e) => {
                const newField = e.currentTarget.value as SortField;
                sortField = newField;
                localStorage.setItem('library-sort-field', newField);
              }}
              class="bg-bambu-dark border border-bambu-dark-tertiary rounded px-2 py-1.5 text-sm text-white focus:outline-none focus:border-bambu-green"
            >
              <option value="name">{$t('common.name')}</option>
              <option value="date">{$t('common.date')}</option>
              <option value="size">{$t('fileManager.size')}</option>
              <option value="type">{$t('common.type')}</option>
              <option value="prints">{$t('fileManager.prints')}</option>
            </select>
            <button
              onclick={() => {
                sortDirection = sortDirection === 'asc' ? 'desc' : 'asc';
                localStorage.setItem('library-sort-direction', sortDirection);
              }}
              class="p-1.5 rounded bg-bambu-dark border border-bambu-dark-tertiary hover:border-bambu-green transition-colors"
              title={sortDirection === 'asc' ? $t('fileManager.ascending') : $t('fileManager.descending')}
            >
              {#if sortDirection === 'asc'}<SortAsc class="w-4 h-4 text-white" />{:else}<SortDesc
                  class="w-4 h-4 text-white"
                />{/if}
            </button>
          </div>

          {#if searchQuery || filterType !== 'all' || filterUsername}<span
              class="text-sm text-bambu-gray hidden sm:inline"
            >
              {$t('fileManager.resultsCount', {
                showing: filteredAndSortedFiles.length,
                total: files.length,
              })}
            </span>{/if}
        </div>{/if}

      {#if filteredAndSortedFiles.length > 0}<div
          class="flex flex-wrap items-center gap-2 mb-4 p-2 bg-bambu-dark-secondary rounded-lg border border-bambu-dark-tertiary sticky top-[52px] z-10 lg:static"
        >
          {#if selectedFiles.length === filteredAndSortedFiles.length && selectedFiles.length > 0}<Button
              variant="secondary"
              size="sm"
              aria-label={$t('fileManager.deselectAll')}
              onclick={handleDeselectAll}
            >
              <Square class="w-4 h-4 sm:mr-1" />
              <span class="hidden sm:inline">{$t('fileManager.deselectAll')}</span>
            </Button>{:else}<Button
              variant="secondary"
              size="sm"
              aria-label={$t('fileManager.selectAll')}
              onclick={handleSelectAll}
            >
              <CheckSquare class="w-4 h-4 sm:mr-1" />
              <span class="hidden sm:inline">{$t('fileManager.selectAll')}</span>
            </Button>{/if}

          {#if selectedFiles.length > 0}
            <span class="text-sm text-bambu-gray ml-2">
              {$t('fileManager.selected', { count: selectedFiles.length })}
            </span>
            <div class="hidden sm:block flex-1"></div>
            <div class="w-full sm:w-auto flex flex-wrap items-center gap-2 mt-2 sm:mt-0">
              {#if selectedSlicedFiles.length === 1}<Button
                  variant="primary"
                  size="sm"
                  aria-label={$t('common.print')}
                  onclick={() => (printFile = selectedSlicedFiles[0])}
                  disabled={!hasPermission('queue:create')}
                  title={!hasPermission('queue:create')
                    ? $t('fileManager.noPermissionAddToQueue')
                    : undefined}
                >
                  <Printer class="w-4 h-4 sm:mr-1" />
                  <span class="hidden sm:inline">{$t('common.print')}</span>
                </Button>{/if}
              <Button
                variant="secondary"
                size="sm"
                aria-label={$t('common.move')}
                onclick={() => (showMoveModal = true)}
                disabled={!hasAnyPermission('library:update_own', 'library:update_all')}
                title={!hasAnyPermission('library:update_own', 'library:update_all')
                  ? $t('fileManager.noPermissionMoveFiles')
                  : undefined}
              >
                <MoveRight class="w-4 h-4 sm:mr-1" />
                <span class="hidden sm:inline">{$t('common.move')}</span>
              </Button>
              <Button
                variant="secondary"
                size="sm"
                aria-label={$t('fileManager.tags.tagAction')}
                onclick={() => (showBulkTagsModal = true)}
                disabled={!hasAnyPermission('library:update_own', 'library:update_all')}
                title={!hasAnyPermission('library:update_own', 'library:update_all')
                  ? $t('fileManager.tags.noPermission')
                  : $t('fileManager.tags.bulkTooltip')}
              >
                <TagIcon class="w-4 h-4 sm:mr-1" />
                <span class="hidden sm:inline">{$t('fileManager.tags.tagAction')}</span>
              </Button>
              <Button
                variant="danger"
                size="sm"
                aria-label={$t('common.delete')}
                onclick={() => {
                  if (selectedFiles.length === 1) {
                    deleteConfirm = { type: 'file', id: selectedFiles[0] };
                  } else {
                    deleteConfirm = { type: 'bulk', id: 0, count: selectedFiles.length };
                  }
                }}
                disabled={!hasAnyPermission('library:delete_own', 'library:delete_all')}
                title={!hasAnyPermission('library:delete_own', 'library:delete_all')
                  ? $t('fileManager.noPermissionDeleteFiles')
                  : undefined}
              >
                <Trash2 class="w-4 h-4 sm:mr-1" />
                <span class="hidden sm:inline">{$t('common.delete')}</span>
              </Button>
              <Button
                variant="secondary"
                size="sm"
                aria-label={$t('common.clear')}
                onclick={handleDeselectAll}
              >
                <X class="w-4 h-4 sm:mr-1" />
                <span class="hidden sm:inline">{$t('common.clear')}</span>
              </Button>
            </div>
          {/if}
        </div>{/if}

      {#if fileList.error}<div class="p-6 text-center text-red-400" role="alert">
          {message(fileList.error)}
          <Button onclick={fileList.refresh}>{$t('common.retry')}</Button>
        </div>{:else if isLoading}<div class="flex-1 flex items-center justify-center">
          <div class="flex flex-col items-center gap-3">
            <Loader2 class="w-8 h-8 animate-spin text-bambu-green" />
            <p class="text-sm text-bambu-gray">{$t('fileManager.loadingFiles')}</p>
          </div>
        </div>{:else}{#if files?.length === 0}<div class="flex-1 flex flex-col items-center justify-center">
            <div class="p-4 bg-bambu-dark rounded-2xl mb-4">
              <FileBox class="w-12 h-12 text-bambu-gray/50" />
            </div>
            <h3 class="text-lg font-medium text-white mb-2">
              {selectedFolderId !== null
                ? $t('fileManager.folderIsEmpty')
                : topLevelView === 'external'
                  ? $t('fileManager.externalIsEmpty')
                  : $t('fileManager.noFilesYet')}
            </h3>
            <p class="text-bambu-gray text-center max-w-md mb-6">
              {selectedFolderId !== null
                ? $t('fileManager.folderEmptyDescription')
                : topLevelView === 'external'
                  ? $t('fileManager.externalEmptyDescription')
                  : $t('fileManager.noFilesDescription')}
            </p>
            <Button
              onclick={() => (showUploadModal = true)}
              disabled={!hasPermission('library:upload')}
              title={!hasPermission('library:upload') ? $t('fileManager.noPermissionUpload') : undefined}
            >
              <Plus class="w-4 h-4 mr-2" />
              {$t('fileManager.uploadFiles')}
            </Button>
          </div>{:else}{#if filteredAndSortedFiles.length === 0}<div
              class="flex-1 flex flex-col items-center justify-center"
            >
              <div class="p-4 bg-bambu-dark rounded-2xl mb-4">
                <Search class="w-12 h-12 text-bambu-gray/50" />
              </div>
              <h3 class="text-lg font-medium text-white mb-2">{$t('fileManager.noMatchingFiles')}</h3>
              <p class="text-bambu-gray text-center max-w-md mb-6">
                {$t('fileManager.noMatchingFilesDescription')}
              </p>
              <Button
                variant="secondary"
                onclick={() => {
                  searchQuery = '';
                  filterType = 'all';
                }}
              >
                {$t('fileManager.clearFilters')}
              </Button>
            </div>{:else}{#if viewMode === 'grid'}<div class="flex-1 lg:overflow-y-auto">
                <div
                  class="grid grid-cols-2 sm:grid-cols-3 lg:grid-cols-4 xl:grid-cols-5 2xl:grid-cols-6 gap-4"
                >
                  {#each filteredAndSortedFiles as file (file.id)}
                    <FileCard
                      {file}
                      isSelected={selectedIds.has(file.id)}
                      {isMobile}
                      onSelect={handleFileSelect}
                      onDelete={(id) => (deleteConfirm = { type: 'file', id })}
                      onDownload={handleDownload}
                      onPrint={(value) => (printFile = value)}
                      onSlice={(value) => (sliceFile = value)}
                      onEditSlice={workbenchAvailable
                        ? (file) => navigate(`/slicer/workbench?library_file=${file.id}`)
                        : undefined}
                      onRunPipeline={(file, trigger) => {
                        runPipelineTriggerRef = trigger;
                        runPipelineFile = file;
                      }}
                      useSlicerApi={settings?.use_slicer_api ?? false}
                      onPreview3d={(f) => {
                        if (isSlicedFilename(f.filename)) {
                          navigate(`/gcode-viewer?library_file=${f.id}`);
                        } else {
                          viewerFile = f;
                        }
                      }}
                      onRename={(f) => (renameItem = { type: 'file', id: f.id, name: f.filename })}
                      onGenerateThumbnail={(f) => generateThumbnails(f.id)}
                      onTagClick={toggleTagFilter}
                      thumbnailVersion={thumbnailVersions[file.id]}
                    />
                  {/each}
                </div>
              </div>{:else}<div class="flex-1 lg:overflow-y-auto">
                <div
                  class={`grid gap-x-4 bg-bambu-dark-secondary rounded-lg border border-bambu-dark-tertiary overflow-x-auto ${authEnabled ? 'grid-cols-[auto_minmax(max-content,1fr)_120px_100px_100px_100px_minmax(0,200px)_220px]' : 'grid-cols-[auto_minmax(max-content,1fr)_100px_100px_100px_minmax(0,200px)_220px]'}`}
                >
                  <div
                    class="hidden sm:grid grid-cols-subgrid col-span-full gap-x-4 px-4 py-2 bg-bambu-dark-secondary border-b border-bambu-dark-tertiary text-xs text-bambu-gray font-medium"
                  >
                    <div class="w-6"></div>
                    <div>{$t('common.name')}</div>
                    {#if authEnabled}<div>
                        {$t('fileManager.uploadedBy', { defaultValue: 'Uploaded By' })}
                      </div>{/if}
                    <div>{$t('common.type')}</div>
                    <div>{$t('fileManager.size')}</div>
                    <div>{$t('fileManager.prints')}</div>
                    <div>{$t('fileManager.tags.title')}</div>
                    <div></div>
                  </div>

                  {#each filteredAndSortedFiles as file (file.id)}
                    <div
                      class={`grid grid-cols-subgrid col-span-full gap-x-4 px-4 py-3 items-center border-b border-bambu-dark-tertiary last:border-b-0 cursor-pointer hover:bg-bambu-dark/50 transition-colors ${
                        selectedIds.has(file.id) ? 'bg-bambu-green/10' : ''
                      }`}
                      role="presentation"
                      onclick={() => handleFileSelect(file.id)}
                    >
                      <input
                        type="checkbox"
                        class="w-5 h-5 rounded accent-bambu-green"
                        checked={selectedIds.has(file.id)}
                        aria-label={file.print_name || file.filename}
                        onclick={(e) => e.stopPropagation()}
                        onchange={() => handleFileSelect(file.id)}
                      />

                      <div class="flex items-center gap-3 min-w-0">
                        <div class="relative group/thumb">
                          <div class="w-10 h-10 rounded bg-bambu-dark flex-shrink-0 overflow-hidden">
                            {#if file.thumbnail_path}<img
                                src={`${api.getLibraryFileThumbnailUrl(file.id)}${thumbnailVersions[file.id] ? (api.getLibraryFileThumbnailUrl(file.id).includes('?') ? '&' : '?') + `v=${thumbnailVersions[file.id]}` : ''}`}
                                alt=""
                                class="w-full h-full object-cover"
                              />{:else}<div class="w-full h-full flex items-center justify-center">
                                <FileBox class="w-5 h-5 text-bambu-gray/50" />
                              </div>{/if}
                          </div>

                          {#if file.thumbnail_path}<div
                              class="absolute left-0 top-full mt-2 z-50 hidden group-hover/thumb:block"
                            >
                              <div
                                class="w-48 h-48 rounded-lg bg-bambu-dark-secondary border border-bambu-dark-tertiary shadow-xl overflow-hidden"
                              >
                                <img
                                  src={`${api.getLibraryFileThumbnailUrl(file.id)}${thumbnailVersions[file.id] ? (api.getLibraryFileThumbnailUrl(file.id).includes('?') ? '&' : '?') + `v=${thumbnailVersions[file.id]}` : ''}`}
                                  alt={file.filename}
                                  class="w-full h-full object-contain"
                                />
                              </div>
                            </div>{/if}
                        </div>
                        <div class="min-w-0">
                          <div class="text-sm text-white truncate">{file.print_name || file.filename}</div>
                        </div>
                      </div>

                      {#if authEnabled}<div class="text-sm text-bambu-gray flex items-center gap-1">
                          {#if file.created_by_username}
                            <User class="w-3 h-3" />
                            <span class="truncate">{file.created_by_username}</span>
                          {:else}{'-'}{/if}
                        </div>{/if}

                      <div>
                        <span
                          class={`text-xs px-1.5 py-0.5 rounded font-medium ${
                            file.file_type === '3mf'
                              ? 'bg-bambu-green/20 text-bambu-green'
                              : file.file_type === 'gcode' || file.file_type === 'gcode.3mf'
                                ? 'bg-blue-100 dark:bg-blue-500/20 text-blue-700 dark:text-blue-400'
                                : file.file_type === 'stl'
                                  ? 'bg-purple-100 dark:bg-purple-500/20 text-purple-700 dark:text-purple-400'
                                  : 'bg-bambu-gray/20 text-bambu-gray'
                          }`}
                        >
                          {file.file_type.toUpperCase()}
                        </span>
                      </div>

                      <div class="text-sm text-bambu-gray">{formatFileSize(file.file_size)}</div>

                      <div class="text-sm text-bambu-gray">
                        {file.print_count > 0 ? `${file.print_count}x` : '-'}
                      </div>

                      <div class="min-w-0" role="presentation" onclick={(e) => e.stopPropagation()}>
                        {#if !file.tags || file.tags.length === 0}<span class="text-xs text-bambu-gray/50">
                            -
                          </span>{:else}<div class="flex flex-wrap gap-1">
                            {#each file.tags as tg (tg.id)}
                              <button
                                type="button"
                                onclick={() => toggleTagFilter(tg.id)}
                                class="inline-flex items-center gap-0.5 px-1.5 py-0.5 rounded-full text-[10px] bg-bambu-green/10 text-bambu-green hover:bg-bambu-green/20 transition-colors max-w-full"
                                title={tg.name}
                              >
                                <TagIcon class="w-2.5 h-2.5 flex-shrink-0" />
                                <span class="truncate">{tg.name}</span>
                              </button>
                            {/each}
                          </div>{/if}
                      </div>

                      <div
                        class="flex flex-wrap items-center gap-1"
                        role="presentation"
                        onclick={(e) => e.stopPropagation()}
                      >
                        {#if isSlicedFilename(file.filename)}
                          <button
                            onclick={() => hasPermission('queue:create') && (printFile = file)}
                            class={`p-1.5 rounded transition-colors ${
                              hasPermission('queue:create')
                                ? 'hover:bg-bambu-dark text-bambu-gray hover:text-bambu-green'
                                : 'text-bambu-gray/50 cursor-not-allowed'
                            }`}
                            title={hasPermission('queue:create')
                              ? $t('common.print')
                              : $t('fileManager.noPermissionAddToQueue')}
                            disabled={!hasPermission('queue:create')}
                          >
                            <Printer class="w-4 h-4" />
                          </button>
                        {/if}
                        {#if (settings?.use_slicer_api ?? false) && isSliceableFilename(file.filename)}<button
                            onclick={() => {
                              if (!hasPermission('library:upload')) return;
                              sliceFile = file;
                            }}
                            class={`p-1.5 rounded transition-colors ${
                              hasPermission('library:upload')
                                ? 'hover:bg-bambu-dark text-bambu-gray hover:text-bambu-green'
                                : 'text-bambu-gray/50 cursor-not-allowed'
                            }`}
                            title={hasPermission('library:upload')
                              ? $t('slice.quickAction', { defaultValue: 'Quick slice' })
                              : $t('fileManager.noPermissionSlice')}
                            disabled={!hasPermission('library:upload')}
                          >
                            <Cog class="w-4 h-4" />
                            <span class="ml-1 text-xs">
                              {$t('slice.quickAction', { defaultValue: 'Quick slice' })}
                            </span>
                          </button>{/if}
                        {#if (settings?.use_slicer_api ?? false) && workbenchAvailable && isSliceableFilename(file.filename)}<button
                            onclick={() =>
                              hasPermission('library:upload') &&
                              navigate(`/slicer/workbench?library_file=${file.id}`)}
                            class={`p-1.5 rounded transition-colors ${hasPermission('library:upload') ? 'hover:bg-bambu-dark text-bambu-gray hover:text-bambu-green' : 'text-bambu-gray/50 cursor-not-allowed'}`}
                            title={hasPermission('library:upload')
                              ? $t('slice.workbenchAction', { defaultValue: 'Edit in workbench' })
                              : $t('fileManager.noPermissionSlice')}
                            disabled={!hasPermission('library:upload')}
                          >
                            <span class="text-xs">
                              {$t('slice.workbenchAction', { defaultValue: 'Edit in workbench' })}
                            </span>
                          </button>{/if}
                        {#if (settings?.use_slicer_api ?? false) && isSliceableFilename(file.filename)}<button
                            onclick={(event) => {
                              if (!hasPermission('pipelines:run')) return;
                              runPipelineTriggerRef = event.currentTarget;
                              runPipelineFile = file;
                            }}
                            class={`p-1.5 rounded transition-colors ${
                              hasPermission('pipelines:run')
                                ? 'hover:bg-bambu-dark text-bambu-gray hover:text-bambu-green'
                                : 'text-bambu-gray/50 cursor-not-allowed'
                            }`}
                            title={hasPermission('pipelines:run')
                              ? $t('library.runWithPipeline.actionLabel', 'Run with pipeline')
                              : $t(
                                  'library.runWithPipeline.noPermission',
                                  'You do not have permission to run pipelines',
                                )}
                            disabled={!hasPermission('pipelines:run')}
                          >
                            <Play class="w-4 h-4" />
                          </button>{/if}
                        {#if file.file_type === '3mf' || file.file_type === 'gcode' || file.file_type === 'gcode.3mf' || file.file_type === 'stl'}<button
                            onclick={() => {
                              if (!hasPermission('library:read')) return;
                              if (isSlicedFilename(file.filename)) {
                                navigate(`/gcode-viewer?library_file=${file.id}`);
                              } else {
                                viewerFile = file;
                              }
                            }}
                            class={`p-1.5 rounded transition-colors ${
                              hasPermission('library:read')
                                ? 'hover:bg-bambu-dark text-bambu-gray hover:text-bambu-green'
                                : 'text-bambu-gray/50 cursor-not-allowed'
                            }`}
                            title={hasPermission('library:read')
                              ? '3D Preview'
                              : 'You do not have permission to preview files'}
                            disabled={!hasPermission('library:read')}
                          >
                            <Box class="w-4 h-4" />
                          </button>{/if}
                        <button
                          onclick={() => hasPermission('library:read') && handleDownload(file.id)}
                          class={`p-1.5 rounded transition-colors ${
                            hasPermission('library:read')
                              ? 'hover:bg-bambu-dark text-bambu-gray hover:text-white'
                              : 'text-bambu-gray/50 cursor-not-allowed'
                          }`}
                          title={hasPermission('library:read')
                            ? $t('common.download')
                            : $t('fileManager.noPermissionDownload')}
                          disabled={!hasPermission('library:read')}
                        >
                          <Download class="w-4 h-4" />
                        </button>
                        <button
                          onclick={() =>
                            canLibraryFileAction('update', file.created_by_id).allowed &&
                            (renameItem = { type: 'file', id: file.id, name: file.filename })}
                          class={`p-1.5 rounded transition-colors ${
                            canLibraryFileAction('update', file.created_by_id).allowed
                              ? 'hover:bg-bambu-dark text-bambu-gray hover:text-white'
                              : 'text-bambu-gray/50 cursor-not-allowed'
                          }`}
                          title={canLibraryFileAction('update', file.created_by_id).allowed
                            ? $t('common.rename')
                            : $t('fileManager.noPermissionRenameFile')}
                          disabled={!canLibraryFileAction('update', file.created_by_id).allowed}
                        >
                          <Pencil class="w-4 h-4" />
                        </button>
                        {#if file.file_type === 'stl'}<button
                            onclick={() =>
                              canLibraryFileAction('update', file.created_by_id).allowed &&
                              generateThumbnails(file.id)}
                            class={`p-1.5 rounded transition-colors ${
                              canLibraryFileAction('update', file.created_by_id).allowed
                                ? 'hover:bg-bambu-dark text-bambu-gray hover:text-bambu-green'
                                : 'text-bambu-gray/50 cursor-not-allowed'
                            }`}
                            title={canLibraryFileAction('update', file.created_by_id).allowed
                              ? $t('fileManager.generateThumbnail')
                              : $t('fileManager.noPermissionGenerateThumbnail')}
                            disabled={busy === 'thumbnails' ||
                              !canLibraryFileAction('update', file.created_by_id).allowed}
                          >
                            <Image class="w-4 h-4" />
                          </button>{/if}
                        <button
                          onclick={() =>
                            canLibraryFileAction('delete', file.created_by_id).allowed &&
                            (deleteConfirm = { type: 'file', id: file.id })}
                          class={`p-1.5 rounded transition-colors ${
                            canLibraryFileAction('delete', file.created_by_id).allowed
                              ? 'hover:bg-bambu-dark text-bambu-gray hover:text-red-700 dark:hover:text-red-400'
                              : 'text-bambu-gray/50 cursor-not-allowed'
                          }`}
                          title={canLibraryFileAction('delete', file.created_by_id).allowed
                            ? $t('common.delete')
                            : $t('fileManager.noPermissionDeleteFile')}
                          disabled={!canLibraryFileAction('delete', file.created_by_id).allowed}
                        >
                          <Trash2 class="w-4 h-4" />
                        </button>
                      </div>
                    </div>
                  {/each}
                </div>
              </div>{/if}{/if}{/if}{/if}
    </div>
  </div>

  {#if showNewFolderModal}<NewFolderModal
      parentId={selectedFolderId}
      onClose={() => (showNewFolderModal = false)}
      onSave={createFolder}
      isLoading={busy === 'createFolder'}
    />{/if}

  {#if showExternalFolderModal}<ExternalFolderModal
      onClose={() => (showExternalFolderModal = false)}
      onSave={createExternalFolder}
      isLoading={busy === 'createExternalFolder'}
    />{/if}

  {#if showMoveModal && folders}<MoveFilesModal
      {folders}
      {selectedFiles}
      currentFolderId={selectedFolderId}
      onClose={() => (showMoveModal = false)}
      onMove={moveFiles}
      isLoading={busy === 'moveFiles'}
    />{/if}

  {#if showUploadModal}<FileUploadModal
      folderId={selectedFolderId}
      onClose={() => {
        showUploadModal = false;
        droppedFiles = [];
      }}
      onUploadComplete={refreshFiles}
      initialFiles={droppedFiles.length > 0 ? droppedFiles : undefined}
    />{/if}

  {#if showPurgeModal}<PurgeOldFilesModal
      onChange={refreshFiles}
      onClose={() => (showPurgeModal = false)}
    />{/if}

  {#if showTagsModal}<LibraryTagsModal
      tags={tagCatalog}
      isLoading={tags.loading}
      onChange={refreshTags}
      onClose={() => (showTagsModal = false)}
      onPickTag={(tagId) => {
        if (!selectedTagIds.includes(tagId)) {
          selectedTagIds = [...selectedTagIds, tagId];
        }
      }}
    />{/if}

  {#if showBulkTagsModal}<BulkTagsPickerModal
      tags={tagCatalog}
      isLoading={tags.loading}
      onChange={refreshTags}
      fileIds={selectedFiles}
      onClose={() => (showBulkTagsModal = false)}
    />{/if}

  {#if linkFolder}<LinkFolderModal
      folder={linkFolder}
      onClose={() => (linkFolder = null)}
      onLink={updateFolder}
      isLoading={busy === 'updateFolder'}
    />{/if}

  {#if deleteConfirm}<ConfirmModal
      title={deleteConfirm.type === 'folder'
        ? $t('fileManager.deleteFolder')
        : deleteConfirm.type === 'bulk'
          ? $t('fileManager.deleteFilesCount', { count: deleteConfirm.count })
          : $t('fileManager.deleteFile')}
      message={deleteConfirm.type === 'folder'
        ? $t('fileManager.deleteFolderConfirm')
        : deleteConfirm.type === 'bulk'
          ? $t('fileManager.deleteFilesConfirm', { count: deleteConfirm.count })
          : $t('fileManager.deleteFileConfirm')}
      confirmText={$t('common.delete')}
      variant="danger"
      isLoading={busy === 'delete'}
      loadingText={$t('fileManager.deleting')}
      onConfirm={handleDeleteConfirm}
      onCancel={() => (deleteConfirm = null)}
    />{/if}

  {#if printFile}<PrintModal
      mode="create"
      libraryFileId={printFile.id}
      archiveName={printFile.print_name || printFile.filename}
      onClose={() => (printFile = null)}
      onSuccess={() => {
        printFile = null;
        selectedFiles = [];
        refreshFiles();
      }}
    />{/if}

  {#if sliceFile}<SliceModal
      source={{ kind: 'libraryFile', id: sliceFile.id, filename: sliceFile.filename }}
      onClose={() => (sliceFile = null)}
    />{/if}

  {#if runPipelineFile}<RunWithPipelineModal
      source={{ kind: 'libraryFile', id: runPipelineFile.id, filename: runPipelineFile.filename }}
      onClose={() => (runPipelineFile = null)}
      returnFocusTo={runPipelineTriggerRef}
    />{/if}

  {#if viewerFile}<ModelViewerModal
      libraryFileId={viewerFile.id}
      title={viewerFile.print_name || viewerFile.filename}
      fileType={viewerFile.file_type}
      onClose={() => (viewerFile = null)}
      sliceActionLabel={workbenchAvailable
        ? $t('slice.workbenchAction', { defaultValue: 'Edit in workbench' })
        : $t('slice.quickAction', { defaultValue: 'Quick slice' })}
      onSliceWithBambuddy={isSliceableFilename(viewerFile.filename) && hasPermission('library:upload')
        ? () => {
            const f = viewerFile;
            if (!f) return;
            viewerFile = null;
            if (workbenchAvailable) navigate(`/slicer/workbench?library_file=${f.id}`);
            else sliceFile = f;
          }
        : undefined}
    />{/if}

  {#if renameItem}<RenameModal
      type={renameItem.type}
      currentName={renameItem.name}
      onClose={() => (renameItem = null)}
      onSave={rename}
      isLoading={busy === 'rename'}
    />{/if}
</div>
