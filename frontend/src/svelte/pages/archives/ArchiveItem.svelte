<script lang="ts">
  import {
    Download,
    Trash2,
    Clock,
    Package,
    Coins,
    Layers,
    Box,
    Printer,
    Upload,
    ExternalLink,
    CheckSquare,
    Square,
    X,
    Globe,
    Pencil,
    Star,
    StickyNote,
    FolderOpen,
    Copy,
    Film,
    ScanSearch,
    QrCode,
    Camera,
    FileText,
    FileCode,
    MoreVertical,
    GitBranch,
    Loader2,
    FolderKanban,
    ChevronLeft,
    ChevronRight,
    User,
    Play,
    Zap,
    Cog,
    History,
    Image,
  } from '@lucide/svelte';
  import { api } from '../../../api/client';
  import { t } from '../../i18n';
  import { auth, hasPermission } from '../../auth.svelte';
  import { navigate } from '../../router';
  import { showToast } from '../../toast.svelte';
  import { queryClient, createQuery, createMutation } from '../fleet/queries.svelte';
  import { currentMediaToken } from '../fleet/live.svelte';
  import Button from '../../Button.svelte';
  import Dialog from './Dialog.svelte';
  import ConfirmModal from './ConfirmModal.svelte';
  import PrintLogModal from './PrintLogModal.svelte';
  import PlatePickerModal from './PlatePickerModal.svelte';
  import TimelapseViewer from './TimelapseViewer.svelte';
  import PhotoGalleryModal from './PhotoGalleryModal.svelte';
  import EditArchiveModal from './EditArchiveModal.svelte';
  import ProjectPageModal from './ProjectPageModal.svelte';
  import QRCodeModal from './QRCodeModal.svelte';
  import ContextMenu from './ContextMenu.svelte';
  import PrintModal from '../dispatch/PrintModal.svelte';
  import SliceModal from '../files/SliceModal.svelte';
  import RunWithPipelineModal from '../files/RunWithPipelineModal.svelte';
  import type { Archive, ProjectListItem } from '../../../api/client';
  import type { PlateMetadata } from '../../../types/plates';
  import type { ContextMenuItem } from './ContextMenu.svelte';
  import { openInSlicer, type SlicerType } from '../../../utils/slicer';
  import { formatDateOnly, formatDateTime, formatDuration, type TimeFormat } from '../../../utils/date';
  import { formatFileSize } from '../../../utils/file';
  import { getBedTypeInfo } from '../../../utils/bedType';
  import { isSlicedFile } from './archive';
  import { MediaQuery } from 'svelte/reactivity';

  let {
    list = false,
    archive,
    printerName,
    isSelected,
    onSelect,
    selectionMode,
    projects,
    isHighlighted,
    timeFormat = 'system',
    preferredSlicer = 'bambu_studio',
    useSlicerApi = false,
    useWorkbench = false,
    currency,
    onNavigateToArchive,
  }: {
    list?: boolean;
    archive: Archive;
    printerName: string;
    isSelected: boolean;
    onSelect: (id: number) => void;
    selectionMode: boolean;
    projects: ProjectListItem[] | undefined;
    isHighlighted?: boolean;
    timeFormat?: TimeFormat;
    preferredSlicer?: SlicerType;
    useSlicerApi?: boolean;
    useWorkbench?: boolean;
    currency: string;
    onNavigateToArchive?: (archiveId: number) => void;
  } = $props();

  const mobile = new MediaQuery('(max-width: 767px)');
  const isMobile = $derived(mobile.current);
  const bed = $derived(getBedTypeInfo(archive.bed_type));

  async function openInSlicerWithToken(
    archiveId: number,
    filename: string,
    resourceType: 'file' | 'source',
    slicer: SlicerType,
    artifactFilename?: string,
  ): Promise<void> {
    try {
      if (resourceType === 'source') {
        const { token } = await api.createSourceSlicerToken(archiveId);
        const path = api.getSourceSlicerDownloadUrl(archiveId, token, filename);
        openInSlicer(`${window.location.origin}${path}`, slicer);
      } else {
        const { token } = await api.createArchiveSlicerToken(archiveId);
        const path = api.getArchiveSlicerDownloadUrl(archiveId, token, filename, artifactFilename);
        openInSlicer(`${window.location.origin}${path}`, slicer);
      }
    } catch {
      // Fallback to direct URL (works when auth is disabled)
      const path =
        resourceType === 'source'
          ? api.getSource3mfForSlicer(archiveId, filename)
          : api.getArchiveForSlicer(archiveId, filename, artifactFilename);
      openInSlicer(`${window.location.origin}${path}`, slicer);
    }
  }
  const archiveAction = (action: 'update' | 'delete' | 'reprint') =>
    auth.authorization.archiveAction(action, archive.created_by_id);
  let showReprint = $state(false);
  let showSliceModal = $state(false);
  let showRunPipeline = $state(false);
  let showDeleteConfirm = $state(false);
  let deletePurgeStats = $state(false);

  const deleteImpactQuery = createQuery(() => ({
    queryKey: ['archive', archive.id, 'delete-impact'],
    queryFn: () => api.getArchiveDeleteImpact(archive.id),
    enabled: showDeleteConfirm,
    staleTime: 0,
  }));
  let showEdit = $state(false);
  let showPrintLog = $state(false);
  let showTimelapse = $state(false);
  let showTimelapseSelect = $state(false);
  let availableTimelapses = $state<Array<{ name: string; path: string; size: number; mtime: string | null }>>(
    [],
  );
  let archiveRef = $state<HTMLDivElement>();
  let showQRCode = $state(false);
  let showPhotos = $state(false);
  let showProjectPage = $state(false);
  let showDeleteSource3mfConfirm = $state(false);
  let showDeleteF3dConfirm = $state(false);
  let showDeleteTimelapseConfirm = $state(false);
  let contextMenu = $state<{ x: number; y: number } | null>(null);
  let currentPlateIndex = $state<number | null>(null);
  let showPlateNav = $state(false);
  let platePickerPlates = $state<PlateMetadata[] | null>(null);
  let source3mfInputRef = $state<HTMLInputElement>();
  let f3dInputRef = $state<HTMLInputElement>();
  let timelapseInputRef = $state<HTMLInputElement>();

  const platesDataQuery = createQuery(() => ({
    queryKey: ['archive-plates', archive.id],
    queryFn: () => api.getArchivePlates(archive.id),
    enabled: showPlateNav, // Only fetch when user hovers to see navigation
    staleTime: 5 * 60 * 1000, // Cache for 5 minutes
  }));
  const platesData = $derived(platesDataQuery.data);
  const duplicateSequence = $derived(archive.duplicate_sequence ?? 0);
  const originalArchiveId = $derived(archive.original_archive_id ?? null);
  const plates = $derived(platesData?.plates ?? []);
  const isMultiPlate = $derived(platesData?.is_multi_plate ?? false);
  const displayPlateIndex = $derived(currentPlateIndex ?? 0);

  const openGcodeViewer = async () => {
    try {
      const resp = await api.getArchivePlates(archive.id);
      if (resp.has_gcode === false) {
        showToast($t('archives.platePicker.noGcode'), 'info');
        return;
      }
      if (resp.is_multi_plate && resp.plates.length > 1) {
        platePickerPlates = resp.plates;
        return;
      }
    } catch {
      // Swallow — fall through to the no-plate navigate below so the viewer
      // still opens on the first plate (the backend's default).
    }
    navigate(`/gcode-viewer?archive=${archive.id}`);
  };

  const timelapseDeleteMutation = createMutation({
    mutationFn: () => api.deleteArchiveTimelapse(archive.id),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['archives'] });
      showToast($t('archives.toast.timelapseRemoved'));
    },
    onError: (error: Error) => {
      showToast(error.message || $t('archives.toast.failedRemoveTimelapse'), 'error');
    },
  });

  const timelapseUploadMutation = createMutation({
    mutationFn: (file: File) => api.uploadArchiveTimelapse(archive.id, file),
    onSuccess: (data) => {
      queryClient.invalidateQueries({ queryKey: ['archives'] });
      showToast($t('archives.toast.timelapseUploaded', { filename: data.filename }));
    },
    onError: (error: Error) => {
      showToast(error.message || $t('archives.toast.failedUploadTimelapse'), 'error');
    },
  });

  const source3mfUploadMutation = createMutation({
    mutationFn: (file: File) => api.uploadSource3mf(archive.id, file),
    onSuccess: (data) => {
      queryClient.invalidateQueries({ queryKey: ['archives'] });
      showToast($t('archives.toast.source3mfAttached', { filename: data.filename }));
    },
    onError: (error: Error) => {
      showToast(error.message || $t('archives.toast.failedUploadSource3mf'), 'error');
    },
  });

  const source3mfDeleteMutation = createMutation({
    mutationFn: () => api.deleteSource3mf(archive.id),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['archives'] });
      showToast($t('archives.toast.source3mfRemoved'));
    },
    onError: (error: Error) => {
      showToast(error.message || $t('archives.toast.failedRemoveSource3mf'), 'error');
    },
  });

  const f3dUploadMutation = createMutation({
    mutationFn: (file: File) => api.uploadF3d(archive.id, file),
    onSuccess: (data) => {
      queryClient.invalidateQueries({ queryKey: ['archives'] });
      showToast($t('archives.toast.f3dAttached', { filename: data.filename }));
    },
    onError: (error: Error) => {
      showToast(error.message || $t('archives.toast.failedUploadF3d'), 'error');
    },
  });

  const f3dDeleteMutation = createMutation({
    mutationFn: () => api.deleteF3d(archive.id),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['archives'] });
      showToast($t('archives.toast.f3dRemoved'));
    },
    onError: (error: Error) => {
      showToast(error.message || $t('archives.toast.failedRemoveF3d'), 'error');
    },
  });

  const timelapseScanMutation = createMutation({
    mutationFn: () => api.scanArchiveTimelapse(archive.id),
    onSuccess: (data) => {
      if (data.status === 'attached') {
        queryClient.invalidateQueries({ queryKey: ['archives'] });
        showToast($t('archives.toast.timelapseAttached', { filename: data.filename }));
      } else if (data.status === 'exists') {
        showToast($t('archives.toast.timelapseAlreadyAttached'));
      } else if (data.status === 'not_found' && data.available_files && data.available_files.length > 0) {
        // Show selection dialog
        availableTimelapses = data.available_files;
        showTimelapseSelect = true;
      } else {
        showToast(data.message || $t('archives.toast.noMatchingTimelapse'), 'warning');
      }
    },
    onError: (error: Error) => {
      showToast(error.message || $t('archives.toast.failedScanTimelapse'), 'error');
    },
  });

  const timelapseSelectMutation = createMutation({
    mutationFn: (filename: string) => api.selectArchiveTimelapse(archive.id, filename),
    onSuccess: (data) => {
      queryClient.invalidateQueries({ queryKey: ['archives'] });
      showToast($t('archives.toast.timelapseAttached', { filename: data.filename }));
      showTimelapseSelect = false;
      availableTimelapses = [];
    },
    onError: (error: Error) => {
      showToast(error.message || $t('archives.toast.failedAttachTimelapse'), 'error');
    },
  });

  const deleteMutation = createMutation({
    mutationFn: (purgeStats: boolean) => api.deleteArchive(archive.id, purgeStats),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['archives'] });
      showToast($t('archives.toast.archiveDeleted'));
    },
    onError: () => {
      showToast($t('archives.toast.failedDeleteArchive'), 'error');
    },
  });

  const favoriteMutation = createMutation({
    mutationFn: () => api.toggleFavorite(archive.id),
    onSuccess: (data) => {
      queryClient.invalidateQueries({ queryKey: ['archives'] });
      showToast(
        data.is_favorite ? $t('archives.toast.addedToFavorites') : $t('archives.toast.removedFromFavorites'),
      );
    },
  });

  const linkedFoldersQuery = createQuery(() => ({
    queryKey: ['archive-folders', archive.id],
    queryFn: () => api.getLibraryFoldersByArchive(archive.id),
  }));
  const linkedFolders = $derived(linkedFoldersQuery.data);

  const assignProjectMutation = createMutation({
    mutationFn: (projectId: number | null) => api.updateArchive(archive.id, { project_id: projectId }),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['archives'] });
      queryClient.invalidateQueries({ queryKey: ['projects'] });
      showToast($t('archives.toast.projectUpdated'));
    },
    onError: () => {
      showToast($t('archives.toast.failedUpdateProject'), 'error');
    },
  });

  const handleContextMenu = (e: MouseEvent) => {
    e.preventDefault();
    contextMenu = { x: e.clientX, y: e.clientY };
  };
  const isGcodeFile = $derived(isSlicedFile(archive));
  const timeDeviation = $derived(archive.time_accuracy ? Math.round(10000 / archive.time_accuracy - 100) : 0);

  function closeMenu() {
    contextMenu = null;
    archiveRef?.querySelector<HTMLButtonElement>('[data-archive-menu]')?.focus({ preventScroll: true });
  }

  const contextMenuItems: ContextMenuItem[] = $derived([
    // For gcode files: show Print option
    // For source files: show Slice as the primary action
    ...(isGcodeFile
      ? [
          {
            label: $t('common.print'),
            icon: Printer,
            onClick: () => (showReprint = true),
            disabled:
              !archive.file_path || !hasPermission('queue:create') || !archiveAction('reprint').allowed,
            title: !archive.file_path
              ? $t('archives.card.noFileForReprint')
              : !hasPermission('queue:create')
                ? $t('archives.permission.noAddToQueue')
                : !archiveAction('reprint').allowed
                  ? $t('archives.permission.noReprint')
                  : undefined,
          },
          {
            label: $t('archives.menu.openInBambuStudio'),
            icon: ExternalLink,
            onClick: () => {
              const filename = archive.print_name || archive.filename || 'model';
              openInSlicerWithToken(archive.id, filename, 'file', preferredSlicer, archive.filename);
            },
            disabled: !archive.file_path,
            title: !archive.file_path ? $t('archives.card.noFileForReprint') : undefined,
          },
        ]
      : [
          {
            label: $t('archives.menu.slice'),
            icon: useSlicerApi ? Cog : ExternalLink,
            onClick: () => {
              if (useWorkbench) {
                navigate(`/slicer/workbench?archive=${archive.id}`);
              } else if (useSlicerApi) {
                showSliceModal = true;
              } else {
                const filename = archive.print_name || archive.filename || 'model';
                openInSlicerWithToken(archive.id, filename, 'file', preferredSlicer, archive.filename);
              }
            },
          },
          // Run-with-pipeline (#1425 PR B follow-up). Sources from archive's
          // source 3MF (or file_path fallback). Only when slicer-api is on.
          ...(useSlicerApi
            ? [
                {
                  label: $t('library.runWithPipeline.actionLabel'),
                  icon: Play,
                  onClick: () => (showRunPipeline = true),
                  disabled: !hasPermission('pipelines:run'),
                  title: !hasPermission('pipelines:run')
                    ? $t('library.runWithPipeline.noPermission')
                    : undefined,
                },
              ]
            : []),
        ]),
    {
      label: archive.external_url ? $t('archives.menu.externalLink') : $t('archives.menu.viewOnMakerWorld'),
      icon: Globe,
      onClick: () => {
        const url = archive.external_url || archive.makerworld_url;
        if (url) window.open(url, '_blank');
      },
      disabled: !archive.external_url && !archive.makerworld_url,
    },
    { label: '', divider: true, onClick: () => {} },
    {
      label: $t('archives.menu.preview3d'),
      icon: Box,
      onClick: () => {
        openGcodeViewer();
      },
    },
    {
      label: $t('archives.menu.viewTimelapse'),
      icon: Film,
      onClick: () => (showTimelapse = true),
      disabled: !archive.timelapse_path,
    },
    {
      label: $t('archives.menu.scanForTimelapse'),
      icon: ScanSearch,
      onClick: () => timelapseScanMutation.mutate(),
      disabled:
        !archive.printer_id ||
        !!archive.timelapse_path ||
        timelapseScanMutation.isPending ||
        !archiveAction('update').allowed,
      title: !archiveAction('update').allowed ? $t('archives.permission.noUpdateArchives') : undefined,
    },
    {
      label: $t('archives.menu.uploadTimelapse'),
      icon: Upload,
      onClick: () => timelapseInputRef?.click(),
      disabled: !!archive.timelapse_path || !archiveAction('update').allowed,
      title: !archiveAction('update').allowed ? $t('archives.permission.noUpdateArchives') : undefined,
    },
    ...(archive.timelapse_path
      ? [
          {
            label: $t('archives.menu.removeTimelapse'),
            icon: Trash2,
            onClick: () => (showDeleteTimelapseConfirm = true),
            danger: true,
            disabled: !archiveAction('update').allowed,
            title: !archiveAction('update').allowed ? $t('archives.permission.noUpdateArchives') : undefined,
          },
        ]
      : []),
    { label: '', divider: true, onClick: () => {} },
    {
      label: archive.source_3mf_path
        ? $t('archives.menu.downloadSource3mf')
        : $t('archives.menu.uploadSource3mf'),
      icon: FileCode,
      onClick: () => {
        if (archive.source_3mf_path) {
          api.downloadSource3mf(archive.id).catch((err) => {
            console.error('Source 3MF download failed:', err);
          });
        } else {
          source3mfInputRef?.click();
        }
      },
      disabled: !archive.source_3mf_path && !archiveAction('update').allowed,
      title:
        !archive.source_3mf_path && !archiveAction('update').allowed
          ? $t('archives.permission.noUploadFiles')
          : undefined,
    },
    ...(archive.source_3mf_path
      ? [
          {
            label: $t('archives.menu.replaceSource3mf'),
            icon: Upload,
            onClick: () => source3mfInputRef?.click(),
            disabled: !archiveAction('update').allowed,
            title: !archiveAction('update').allowed ? $t('archives.permission.noUpdateArchives') : undefined,
          },
          {
            label: $t('archives.menu.removeSource3mf'),
            icon: Trash2,
            onClick: () => (showDeleteSource3mfConfirm = true),
            danger: true,
            disabled: !archiveAction('update').allowed,
            title: !archiveAction('update').allowed ? $t('archives.permission.noUpdateArchives') : undefined,
          },
        ]
      : []),
    {
      label: archive.f3d_path ? $t('archives.menu.replaceF3d') : $t('archives.menu.uploadF3d'),
      icon: Box,
      onClick: () => f3dInputRef?.click(),
      disabled: !archiveAction('update').allowed,
      title: !archiveAction('update').allowed ? $t('archives.permission.noUpdateArchives') : undefined,
    },
    ...(archive.f3d_path
      ? [
          {
            label: $t('archives.menu.downloadF3d'),
            icon: Download,
            onClick: () => {
              api.downloadF3d(archive.id).catch((err) => {
                console.error('F3D download failed:', err);
              });
            },
          },
          {
            label: $t('archives.menu.removeF3d'),
            icon: Trash2,
            onClick: () => (showDeleteF3dConfirm = true),
            danger: true,
            disabled: !archiveAction('update').allowed,
            title: !archiveAction('update').allowed ? $t('archives.permission.noUpdateArchives') : undefined,
          },
        ]
      : []),
    { label: '', divider: true, onClick: () => {} },
    {
      label: $t('archives.menu.download'),
      icon: Download,
      onClick: () => {
        api.downloadArchive(archive.id, `${archive.print_name || archive.filename}.3mf`).catch((err) => {
          console.error('Archive download failed:', err);
        });
      },
      disabled: !hasPermission('archives:read'),
      title: !hasPermission('archives:read') ? $t('archives.permission.noDownload') : undefined,
    },
    {
      label: $t('archives.menu.copyDownloadLink'),
      icon: Copy,
      onClick: () => {
        const url = `${window.location.origin}${api.getArchiveDownload(archive.id)}`;
        navigator.clipboard
          .writeText(url)
          .then(() => {
            showToast($t('archives.toast.linkCopied'));
          })
          .catch(() => {
            showToast($t('archives.toast.failedCopyLink'), 'error');
          });
      },
      disabled: !hasPermission('archives:read'),
      title: !hasPermission('archives:read') ? $t('archives.permission.noCopyLink') : undefined,
    },
    {
      label: $t('archives.menu.qrCode'),
      icon: QrCode,
      onClick: () => (showQRCode = true),
    },
    {
      label: archive.photos?.length
        ? $t('archives.menu.viewPhotosCount', { count: archive.photos.length })
        : $t('archives.menu.viewPhotos'),
      icon: Camera,
      onClick: () => (showPhotos = true),
      disabled: !archive.photos?.length,
    },
    {
      label: $t('archives.menu.projectPage'),
      icon: FileText,
      onClick: () => (showProjectPage = true),
    },
    { label: '', divider: true, onClick: () => {} },
    {
      label: archive.is_favorite
        ? $t('archives.menu.removeFromFavorites')
        : $t('archives.menu.addToFavorites'),
      icon: Star,
      onClick: () => favoriteMutation.mutate(),
      disabled: !archiveAction('update').allowed,
      title: !archiveAction('update').allowed ? $t('archives.permission.noUpdateArchives') : undefined,
    },
    {
      label: $t('archives.menu.edit'),
      icon: Pencil,
      onClick: () => (showEdit = true),
      disabled: !archiveAction('update').allowed,
      title: !archiveAction('update').allowed ? $t('archives.permission.noUpdateArchives') : undefined,
    },
    {
      label: $t('archives.menu.printLog'),
      icon: History,
      onClick: () => (showPrintLog = true),
    },
    ...(archive.project_id && archive.project_name
      ? [
          {
            label: $t('archives.menu.goToProject', { name: archive.project_name }),
            icon: FolderKanban,
            onClick: () => navigate(`/projects/${archive.project_id}`),
          },
        ]
      : []),
    {
      label: $t('archives.menu.addToProject'),
      icon: FolderKanban,
      onClick: () => {},
      disabled: !archiveAction('update').allowed,
      title: !archiveAction('update').allowed ? $t('archives.permission.noUpdateArchives') : undefined,
      submenuSearchPlaceholder:
        (projects?.filter((p) => p.status === 'active').length ?? 0) > 5
          ? $t('archives.menu.searchProjects')
          : undefined,
      submenu: (() => {
        const items: ContextMenuItem[] = [];

        // Add "Remove from Project" if archive is in a project
        if (archive.project_id) {
          items.push({
            label: $t('archives.menu.removeFromProject'),
            icon: X,
            onClick: () => assignProjectMutation.mutate(null),
            disabled: !archiveAction('update').allowed,
          });
        }

        // Add project options
        if (!projects) {
          items.push({
            label: $t('archives.menu.loading'),
            icon: Loader2,
            onClick: () => {},
            disabled: true,
          });
        } else {
          const activeProjects = projects
            .filter((p) => p.status === 'active')
            .sort((a, b) => a.name.localeCompare(b.name));
          if (activeProjects.length === 0) {
            items.push({
              label: $t('archives.menu.noProjectsAvailable'),
              icon: FolderKanban,
              onClick: () => {},
              disabled: true,
            });
          } else {
            activeProjects.forEach((p) => {
              items.push({
                label: p.name,
                color: p.color || '#888',
                onClick: () => assignProjectMutation.mutate(p.id),
                disabled: archive.project_id === p.id || !archiveAction('update').allowed,
              });
            });
          }
        }

        return items;
      })(),
    },
    {
      label: isSelected ? $t('archives.menu.deselect') : $t('archives.menu.select'),
      icon: isSelected ? CheckSquare : Square,
      onClick: () => onSelect(archive.id),
    },
    { label: '', divider: true, onClick: () => {} },
    {
      label: $t('archives.menu.delete'),
      icon: Trash2,
      onClick: () => (showDeleteConfirm = true),
      danger: true,
      disabled: !archiveAction('delete').allowed,
      title: !archiveAction('delete').allowed ? $t('archives.permission.noDelete') : undefined,
    },
  ]);
</script>

{#snippet actionsMenu()}
  <!-- Context Menu -->
  {#if contextMenu}
    <ContextMenu x={contextMenu.x} y={contextMenu.y} items={contextMenuItems} onClose={closeMenu} />
  {/if}
{/snippet}

{#if list}
  <div
    bind:this={archiveRef}
    role="presentation"
    data-archive-id={archive.id}
    class={`grid grid-cols-[auto_minmax(0,1fr)] md:grid-cols-12 gap-3 md:gap-4 px-4 py-3 items-center hover:bg-bambu-dark-tertiary/30 ${
      isSelected ? 'bg-bambu-green/10' : ''
    }`}
    style:outline={isHighlighted ? '4px solid #facc15' : undefined}
    style:outline-offset="-4px"
    oncontextmenu={handleContextMenu}
  >
    <div class="col-span-1 flex items-center gap-2">
      {#if selectionMode}
        <button
          aria-label={isSelected ? $t('archives.menu.deselect') : $t('archives.menu.select')}
          onclick={() => onSelect(archive.id)}
        >
          {#if isSelected}
            <CheckSquare class="w-4 h-4 text-bambu-green" />
          {:else}
            <Square class="w-4 h-4 text-bambu-gray" />
          {/if}
        </button>
      {/if}
      {#if archive.thumbnail_path}
        <img
          src={auth.authEnabled && !currentMediaToken() ? undefined : api.getArchiveThumbnail(archive.id)}
          alt=""
          class="w-10 h-10 object-cover rounded"
        />
      {:else}
        <div class="w-10 h-10 bg-bambu-dark rounded flex items-center justify-center">
          <Image class="w-5 h-5 text-bambu-dark-tertiary" />
        </div>
      {/if}
    </div>
    <div class="min-w-0 md:col-span-4">
      <div class="flex flex-wrap md:flex-nowrap items-center gap-2">
        <p class="min-w-0 text-white text-sm break-words md:truncate">
          {archive.print_name || archive.filename}
        </p>
        {#if archive.status === 'failed' || archive.status === 'aborted'}
          <span
            class="px-1.5 py-0.5 rounded text-[10px] leading-tight bg-status-error/80 text-white flex-shrink-0"
          >
            {archive.status === 'aborted'
              ? $t('archives.log.statuses.cancelled')
              : $t('archives.log.statuses.failed')}
          </span>
        {/if}
        {#if archive.duplicate_count > 0 && duplicateSequence > 0 && originalArchiveId}
          <button
            onclick={(e) => {
              e.stopPropagation();
              if (originalArchiveId) onNavigateToArchive?.(originalArchiveId);
            }}
            class="px-1.5 py-0.5 rounded text-[10px] leading-tight bg-purple-500/80 hover:bg-purple-600/90 text-white flex-shrink-0 transition-colors flex items-center gap-1"
            title={$t('archives.viewOriginalPrint', { id: originalArchiveId })}
          >
            <Copy class="w-3 h-3" />
            #{duplicateSequence}
          </button>
        {/if}
        {#if archive.duplicate_count > 0 && duplicateSequence === 0}
          <span
            class="px-1.5 py-0.5 rounded text-[10px] leading-tight bg-purple-500/80 text-white flex-shrink-0 flex items-center gap-1"
            title={`${archive.duplicate_count} reprint${archive.duplicate_count === 1 ? '' : 's'}`}
          >
            <GitBranch class="w-3 h-3" />
            +{archive.duplicate_count}
          </span>
        {/if}
        {#if archive.timelapse_path}
          <span title={$t('archives.list.hasTimelapse')}>
            <Film class="w-3.5 h-3.5 text-bambu-green flex-shrink-0" />
          </span>
        {/if}
        {#if linkedFolders && linkedFolders.length > 0}
          <a
            href={`/files?folder=${linkedFolders[0].id}`}
            class="flex-shrink-0"
            title={$t('archives.card.openFolder', { name: linkedFolders[0].name })}
            onclick={(e) => e.stopPropagation()}
          >
            <FolderOpen class="w-3.5 h-3.5 text-yellow-600 dark:text-yellow-400" />
          </a>
        {/if}
      </div>
      {#if archive.filament_type || archive.sliced_for_model}
        <div class="flex flex-wrap md:flex-nowrap items-center gap-1.5 mt-0.5">
          {#if archive.sliced_for_model}
            <span
              class="text-xs text-bambu-gray flex items-center gap-1"
              title={$t('archives.card.slicedFor', { model: archive.sliced_for_model })}
            >
              <Printer class="w-2.5 h-2.5" />
              {archive.sliced_for_model}
            </span>
          {/if}
          {#if bed}
            <img src={bed.icon} alt={bed.label} title={bed.label} class="w-3.5 h-3.5 flex-shrink-0" />
          {/if}
          {#if archive.sliced_for_model && archive.filament_type}
            <span class="text-bambu-gray/50">·</span>
          {/if}
          {#if archive.filament_type}
            <span class="text-xs text-bambu-gray">{archive.filament_type}</span>
          {/if}
          {#if archive.filament_color}
            <div class="flex items-center gap-0.5 flex-wrap">
              {#each archive.filament_color.split(',') as color}
                <div
                  class="w-2.5 h-2.5 rounded-full border border-black/20"
                  style:background-color={color}
                  title={color}
                ></div>
              {/each}
            </div>
          {/if}
        </div>
      {/if}
    </div>
    <div class="col-start-2 md:col-start-auto md:col-span-2 text-sm text-bambu-gray break-words md:truncate">
      {printerName}
    </div>
    <div class="col-start-2 md:col-start-auto md:col-span-2 text-sm text-bambu-gray">
      <div>{formatDateOnly(archive.created_at)}</div>
      {#if archive.created_by_username ?? archive.reprinted_by_username}
        <div
          class="flex items-center gap-1 text-xs opacity-75"
          title={$t('archives.card.uploadedBy', {
            name: archive.created_by_username ?? archive.reprinted_by_username,
          })}
        >
          <User class="w-3 h-3" />
          {archive.created_by_username ?? archive.reprinted_by_username}
        </div>
      {/if}
    </div>
    <div class="col-start-2 md:col-start-auto md:col-span-1 text-sm text-bambu-gray">
      {archive.file_size ? formatFileSize(archive.file_size) : $t('archives.card.noFile')}
    </div>
    <div class="col-span-2 flex flex-wrap md:flex-nowrap justify-start md:justify-end gap-1">
      {#if isGcodeFile}
        <Button
          variant="ghost"
          size="sm"
          onclick={() => (showReprint = true)}
          disabled={!archive.file_path || !hasPermission('queue:create') || !archiveAction('reprint').allowed}
          title={!archive.file_path
            ? $t('archives.card.noFileForReprint')
            : !hasPermission('queue:create')
              ? $t('archives.permission.noAddToQueue')
              : !archiveAction('reprint').allowed
                ? $t('archives.card.noPermissionReprint')
                : $t('common.print')}
          class="text-bambu-green hover:text-bambu-green-light hover:bg-bambu-green/10"
        >
          <Play class="w-4 h-4" />
        </Button>
      {/if}
      <Button
        variant="ghost"
        size="sm"
        onclick={() => {
          const filename = archive.print_name || archive.filename || 'model';
          openInSlicerWithToken(archive.id, filename, 'file', preferredSlicer, archive.filename);
        }}
        title={$t('archives.card.openInBambuStudio')}
      >
        <ExternalLink class="w-4 h-4" />
      </Button>
      {#if archive.external_url || archive.makerworld_url}
        <Button
          variant="ghost"
          size="sm"
          onclick={() => window.open((archive.external_url || archive.makerworld_url)!, '_blank')}
          title={archive.external_url ? $t('archives.card.externalLink') : 'MakerWorld'}
        >
          <Globe class="w-4 h-4" />
        </Button>
      {/if}
      <Button
        variant="ghost"
        size="sm"
        onclick={() => {
          api.downloadArchive(archive.id, `${archive.print_name || archive.filename}.3mf`).catch((err) => {
            console.error('Archive download failed:', err);
          });
        }}
        title={$t('archives.card.download')}
      >
        <Download class="w-4 h-4" />
      </Button>
      <Button
        variant="ghost"
        size="sm"
        onclick={() => (showEdit = true)}
        disabled={!archiveAction('update').allowed}
        title={!archiveAction('update').allowed
          ? $t('archives.card.noPermissionEdit')
          : $t('archives.card.edit')}
      >
        <Pencil class="w-4 h-4" />
      </Button>
      <Button
        variant="ghost"
        size="sm"
        onclick={() => (showDeleteConfirm = true)}
        disabled={!archiveAction('delete').allowed}
        title={!archiveAction('delete').allowed
          ? $t('archives.card.noPermissionDelete')
          : $t('archives.card.delete')}
      >
        <Trash2 class="w-4 h-4 text-red-600 dark:text-red-400" />
      </Button>
      <Button
        variant="ghost"
        size="sm"
        onclick={(e) => {
          const rect = e.currentTarget.getBoundingClientRect();
          contextMenu = { x: rect.left, y: rect.bottom + 4 };
        }}
        data-archive-menu
        title={$t('archives.card.moreOptions')}
      >
        <MoreVertical class="w-4 h-4" />
      </Button>
    </div>
    {@render actionsMenu()}
  </div>
{:else}
  <div
    data-archive-id={archive.id}
    class={`bg-bambu-dark-secondary rounded-xl border border-bambu-dark-tertiary card-shadow relative flex flex-col group ${isSelected ? 'ring-2 ring-bambu-green' : ''} ${selectionMode ? 'cursor-pointer' : ''}`}
    style:outline={isHighlighted ? '4px solid #facc15' : undefined}
    style:outline-offset="2px"
    oncontextmenu={handleContextMenu}
    role="presentation"
    onclick={(event) => {
      if (selectionMode && event.target instanceof Element && !event.target.closest('button, a'))
        onSelect(archive.id);
    }}
  >
    <!-- Selection checkbox -->
    {#if selectionMode}
      <button
        aria-label={isSelected ? $t('archives.menu.deselect') : $t('archives.menu.select')}
        class="absolute top-2 left-2 z-10 p-1 rounded bg-black/50 hover:bg-black/70 transition-colors"
        onclick={(e) => {
          e.stopPropagation();
          onSelect(archive.id);
        }}
      >
        {#if isSelected}
          <CheckSquare class="w-5 h-5 text-bambu-green" />
        {:else}
          <Square class="w-5 h-5 text-white" />
        {/if}
      </button>
    {/if}
    <!-- Thumbnail with plate navigation -->
    <div
      role="presentation"
      bind:this={archiveRef}
      class="aspect-video bg-bambu-dark relative flex-shrink-0 overflow-hidden rounded-t-xl"
      onmouseenter={() => (showPlateNav = true)}
      onmouseleave={() => (showPlateNav = false)}
    >
      {#if archive.thumbnail_path}
        <img
          src={auth.authEnabled && !currentMediaToken()
            ? undefined
            : currentPlateIndex !== null && plates.length > 0
              ? api.getArchivePlateThumbnail(archive.id, plates[displayPlateIndex]?.index ?? 0)
              : api.getArchiveThumbnail(archive.id)}
          alt={archive.print_name || archive.filename}
          class="w-full h-full object-cover"
        />
      {:else}
        <div class="w-full h-full flex items-center justify-center">
          <Image class="w-12 h-12 text-bambu-dark-tertiary" />
        </div>
      {/if}
      <!-- Plate navigation - only show for multi-plate archives -->
      {#if isMultiPlate && plates.length > 1}
        <!-- Left arrow -->
        <button
          class={`absolute left-1 top-1/2 -translate-y-1/2 p-1 rounded-full bg-black/60 hover:bg-black/80 transition-all ${
            isMobile ? 'opacity-100' : 'opacity-0 group-hover:opacity-100'
          }`}
          onclick={(e) => {
            e.stopPropagation();
            currentPlateIndex = ((prev) => {
              const current = prev ?? 0;
              return current > 0 ? current - 1 : plates.length - 1;
            })(currentPlateIndex);
          }}
          title={$t('archives.card.previousPlate')}
        >
          <ChevronLeft class="w-4 h-4 text-white" />
        </button>
        <!-- Right arrow -->
        <button
          class={`absolute right-1 top-1/2 -translate-y-1/2 p-1 rounded-full bg-black/60 hover:bg-black/80 transition-all ${
            isMobile ? 'opacity-100' : 'opacity-0 group-hover:opacity-100'
          }`}
          onclick={(e) => {
            e.stopPropagation();
            currentPlateIndex = ((prev) => {
              const current = prev ?? 0;
              return current < plates.length - 1 ? current + 1 : 0;
            })(currentPlateIndex);
          }}
          title={$t('archives.card.nextPlate')}
        >
          <ChevronRight class="w-4 h-4 text-white" />
        </button>
        <!-- Dots indicator -->
        <div
          class={`absolute bottom-1 left-1/2 -translate-x-1/2 flex gap-1 px-2 py-1 rounded-full bg-black/50 transition-all ${
            isMobile ? 'opacity-100' : 'opacity-0 group-hover:opacity-100'
          }`}
        >
          {#each plates as plate, idx (plate.index)}
            <button
              class={`w-2 h-2 rounded-full transition-colors ${
                idx === displayPlateIndex ? 'bg-bambu-green' : 'bg-white/50 hover:bg-white/80'
              }`}
              onclick={(e) => {
                e.stopPropagation();
                currentPlateIndex = idx;
              }}
              title={plate.name || $t('archives.card.plateNumber', { index: plate.index })}
            ></button>
          {/each}
        </div>
      {/if}
      <!-- Context menu button - visible on mobile, shows on hover for desktop -->
      <button
        class={`focus:opacity-100 absolute top-2 left-2 p-1.5 rounded bg-black/50 hover:bg-black/70 transition-all ${
          isMobile ? 'opacity-100' : 'opacity-0 group-hover:opacity-100'
        } ${selectionMode ? 'left-10' : ''}`}
        onclick={(e) => {
          e.stopPropagation();
          const rect = e.currentTarget.getBoundingClientRect();
          contextMenu = { x: rect.left, y: rect.bottom + 4 };
        }}
        data-archive-menu
        title={$t('archives.card.moreOptions')}
      >
        <MoreVertical class="w-5 h-5 text-white" />
      </button>
      <!-- Favorite star -->
      <button
        class={`absolute top-2 right-2 p-1 rounded transition-colors ${
          archiveAction('update').allowed ? 'bg-black/50 hover:bg-black/70' : 'bg-black/30 cursor-not-allowed'
        }`}
        onclick={(e) => {
          e.stopPropagation();
          if (archiveAction('update').allowed) {
            favoriteMutation.mutate();
          }
        }}
        disabled={!archiveAction('update').allowed}
        title={!archiveAction('update').allowed
          ? $t('archives.permission.noUpdateArchives')
          : archive.is_favorite
            ? $t('archives.card.removeFromFavorites')
            : $t('archives.card.addToFavorites')}
      >
        <Star
          class={`w-5 h-5 ${archive.is_favorite ? 'text-yellow-400 fill-yellow-400' : 'text-white'} ${!archiveAction('update').allowed ? 'opacity-50' : ''}`}
        />
      </button>
      {#if archive.status === 'failed' || archive.status === 'aborted'}
        <div class="absolute top-2 left-12 px-2 py-1 rounded text-xs bg-status-error/80 text-white">
          {archive.status === 'aborted'
            ? $t('archives.log.statuses.cancelled')
            : $t('archives.log.statuses.failed')}
        </div>
      {/if}
      <!-- Duplicate badge -->
      {#if archive.duplicate_count > 0 && duplicateSequence > 0 && originalArchiveId}
        <button
          onclick={(e) => {
            e.stopPropagation();
            if (originalArchiveId) onNavigateToArchive?.(originalArchiveId);
          }}
          class="absolute top-2 right-12 px-2 py-1 rounded text-xs bg-purple-500/80 hover:bg-purple-600/90 text-white flex items-center gap-1 transition-colors cursor-pointer"
          title={$t('archives.viewOriginalPrint', { id: originalArchiveId })}
        >
          <Copy class="w-3 h-3" />
          #{duplicateSequence}
        </button>
      {/if}
      {#if archive.duplicate_count > 0 && duplicateSequence === 0}
        <span
          class="absolute top-2 right-12 px-2 py-1 rounded text-xs bg-purple-500/80 text-white flex items-center gap-1"
          title={`${archive.duplicate_count} reprint${archive.duplicate_count === 1 ? '' : 's'}`}
        >
          <GitBranch class="w-3 h-3" />
          +{archive.duplicate_count}
        </span>
      {/if}
      <!-- Source 3MF badge -->
      {#if archive.source_3mf_path}
        <button
          class="absolute bottom-2 left-2 p-1.5 rounded bg-black/60 hover:bg-black/80 transition-colors"
          onclick={(e) => {
            e.stopPropagation();
            // Open source 3MF in Bambu Studio - use filename in URL for slicer compatibility
            const sourceName =
              (archive.print_name || archive.filename || 'source').replace(/\.gcode\.3mf$/i, '') + '_source';
            openInSlicerWithToken(archive.id, sourceName, 'source', preferredSlicer);
          }}
          title={$t('archives.card.openSource3mf')}
        >
          <FileCode class="w-4 h-4 text-orange-400" />
        </button>
      {/if}
      <!-- F3D badge -->
      {#if archive.f3d_path}
        <button
          class={`absolute bottom-2 ${archive.source_3mf_path ? 'left-12' : 'left-2'} p-1.5 rounded bg-black/60 hover:bg-black/80 transition-colors`}
          onclick={(e) => {
            e.stopPropagation();
            // Download F3D file
            api.downloadF3d(archive.id).catch((err) => {
              console.error('F3D download failed:', err);
            });
          }}
          title={$t('archives.card.downloadF3d')}
        >
          <Box class="w-4 h-4 text-cyan-400" />
        </button>
      {/if}
      <!-- 3D preview badge -->
      <button
        class="absolute bottom-2 right-2 p-1.5 rounded bg-black/60 hover:bg-black/80 transition-colors"
        onclick={(e) => {
          e.stopPropagation();
          openGcodeViewer();
        }}
        title={$t('archives.card.preview3d')}
      >
        <Layers class="w-4 h-4 text-white" />
      </button>
      <!-- Timelapse badge -->
      {#if archive.timelapse_path}
        <button
          class="absolute bottom-2 right-12 p-1.5 rounded bg-black/60 hover:bg-black/80 transition-colors"
          onclick={(e) => {
            e.stopPropagation();
            showTimelapse = true;
          }}
          title={$t('archives.card.viewTimelapse')}
        >
          <Film class="w-4 h-4 text-bambu-green" />
        </button>
      {/if}
      <!-- Photos badge -->
      {#if archive.photos && archive.photos.length > 0}
        <button
          class={`absolute bottom-2 ${archive.timelapse_path ? 'right-[5.5rem]' : 'right-12'} p-1.5 rounded bg-black/60 hover:bg-black/80 transition-colors`}
          onclick={(e) => {
            e.stopPropagation();
            showPhotos = true;
          }}
          title={archive.photos.length === 1
            ? $t('archives.card.viewPhoto')
            : $t('archives.card.viewPhotos', { count: archive.photos.length })}
        >
          <Camera class="w-4 h-4 text-blue-400" />
          {#if archive.photos.length > 1}
            <span
              class="absolute -top-1 -right-1 w-4 h-4 bg-blue-500 rounded-full text-[10px] text-white flex items-center justify-center"
            >
              {archive.photos.length}
            </span>
          {/if}
        </button>
      {/if}
      <!-- Linked folder badge -->
      {#if linkedFolders && linkedFolders.length > 0}
        <a
          href={`/files?folder=${linkedFolders[0].id}`}
          class="absolute bottom-2 p-1.5 rounded bg-black/60 hover:bg-black/80 transition-colors"
          onclick={(e) => e.stopPropagation()}
          title={$t('archives.card.openFolder', { name: linkedFolders[0].name })}
          style:left={archive.source_3mf_path
            ? archive.f3d_path
              ? '5.5rem'
              : '3rem'
            : archive.f3d_path
              ? '3rem'
              : '0.5rem'}
        >
          <FolderOpen class="w-4 h-4 text-yellow-400" />
        </a>
      {/if}
    </div>
    <div class="p-4 flex-1 flex flex-col">
      <!-- Archive ID -->
      <p class="text-[10px] text-bambu-gray/70 mb-1">#{archive.id}</p>
      <!-- Title -->
      <div class="flex items-center justify-between gap-2 mb-1">
        <h3 class="min-w-0 font-medium text-white truncate">{archive.print_name || archive.filename}</h3>
        <Button
          variant="ghost"
          size="sm"
          class="p-1 sm:p-1.5 shrink-0"
          onclick={() => (showEdit = true)}
          disabled={!archiveAction('update').allowed}
          title={!archiveAction('update').allowed
            ? $t('archives.card.noPermissionEdit')
            : $t('archives.card.edit')}
        >
          <Pencil class="w-3 h-3 sm:w-4 sm:h-4" />
        </Button>
      </div>
      <div class="flex items-center gap-2 mb-3 flex-wrap">
        <p class="text-xs text-bambu-gray">{printerName}</p>
        {#if bed}
          <img src={bed.icon} alt={bed.label} title={bed.label} class="w-4 h-4 flex-shrink-0" />
        {/if}
        <!-- File type badge -->
        <span
          class={`text-[10px] px-1.5 py-0.5 rounded font-medium ${
            isGcodeFile
              ? 'bg-bambu-green/20 text-bambu-green'
              : 'bg-orange-100 dark:bg-orange-500/20 text-orange-700 dark:text-orange-400'
          }`}
          title={!archive.file_path
            ? $t('archives.card.noFileForReprint')
            : isGcodeFile
              ? $t('archives.card.slicedFile')
              : $t('archives.card.sourceFile')}
        >
          {isGcodeFile ? $t('archives.card.gcode') : $t('archives.card.source')}
        </span>
        <!-- File hash badge -->
        {#if archive.content_hash}
          <span
            class="text-[10px] px-1.5 py-0.5 rounded font-mono bg-bambu-dark-tertiary/50 text-bambu-gray-light opacity-0 transition-opacity duration-150 group-hover:opacity-100"
            title={`SHA256: ${archive.content_hash}`}
          >
            {archive.content_hash.slice(0, 8).toUpperCase()}
          </span>
        {/if}
        {#if archive.project_name}
          <span
            class="text-xs px-1.5 py-0.5 rounded-full truncate max-w-[120px]"
            style:background-color={`${projects?.find((p) => p.id === archive.project_id)?.color || '#6b7280'}20`}
            style:color={projects?.find((p) => p.id === archive.project_id)?.color || '#6b7280'}
            title={$t('archives.card.project', { name: archive.project_name })}
          >
            {archive.project_name}
          </span>
        {/if}
        {#if archive.run_count > 1}
          <button
            class="text-[10px] px-1.5 py-0.5 rounded font-medium bg-bambu-orange/20 text-bambu-orange hover:bg-bambu-orange/30 transition-colors cursor-pointer"
            onclick={(e) => {
              e.stopPropagation();
              showPrintLog = true;
            }}
            title={$t('archives.card.runsBadgeTitle', {
              count: archive.run_count,
              successful: archive.successful_run_count,
              failed: archive.failed_run_count,
            })}
          >
            {$t('archives.card.runsBadge', { count: archive.run_count })}
          </button>
        {/if}
      </div>
      <!-- Stats -->
      <div class="grid grid-cols-2 gap-2 text-xs mb-4 min-h-[48px]">
        {#if archive.print_time_seconds || archive.actual_time_seconds}
          <div
            class="flex items-center gap-1.5 text-bambu-gray"
            title={archive.time_accuracy
              ? `Estimated: ${formatDuration(archive.print_time_seconds || 0)}\nActual: ${formatDuration(archive.actual_time_seconds || 0)}\nAccuracy: ${archive.time_accuracy.toFixed(0)}%`
              : archive.actual_time_seconds
                ? `Actual: ${formatDuration(archive.actual_time_seconds)}`
                : `Estimated: ${formatDuration(archive.print_time_seconds || 0)}`}
          >
            <Clock class="w-3 h-3" />
            {formatDuration(archive.actual_time_seconds || archive.print_time_seconds || 0)}
            {#if timeDeviation !== 0 && archive.time_accuracy}
              <span
                class={`text-[10px] px-1 rounded ${
                  archive.time_accuracy >= 95 && archive.time_accuracy <= 105
                    ? 'bg-bambu-green/20 text-bambu-green'
                    : archive.time_accuracy > 105
                      ? 'bg-blue-100 dark:bg-blue-500/20 text-blue-700 dark:text-blue-400'
                      : 'bg-orange-100 dark:bg-orange-500/20 text-orange-700 dark:text-orange-400'
                }`}
              >
                {timeDeviation < 0
                  ? $t('archives.card.fasterThanEstimate', { percent: -timeDeviation })
                  : $t('archives.card.slowerThanEstimate', { percent: timeDeviation })}
              </span>
            {/if}
          </div>
        {/if}
        {#if archive.filament_used_grams}
          <div class="flex items-center gap-1.5 text-bambu-gray">
            <Package class="w-3 h-3" />
            {archive.filament_used_grams.toFixed(1)}g
          </div>
        {/if}
        {#if archive.cost != null || archive.energy_cost != null}
          <div class="flex items-center gap-3 text-bambu-gray">
            {#if archive.cost != null}
              <div class="flex items-center gap-1.5">
                <Coins class="w-3 h-3" />
                {currency}{archive.cost.toFixed(2)}
              </div>
            {/if}
            {#if archive.energy_cost != null}
              <div
                class="flex items-center gap-1.5"
                title={`${$t('stats.energyUsed')}: ${archive.energy_kwh?.toFixed(3) || 'N/A'} kWh`}
              >
                <Zap class="w-3 h-3" />
                {currency}{archive.energy_cost.toFixed(2)}
              </div>
            {/if}
          </div>
        {/if}
        {#if archive.layer_height || archive.total_layers}
          <div class="flex items-center gap-1.5 text-bambu-gray">
            <Layers class="w-3 h-3" />
            {#if archive.total_layers}
              <span>
                {archive.total_layers === 1
                  ? $t('archives.card.layer', { count: archive.total_layers })
                  : $t('archives.card.layers', { count: archive.total_layers })}
              </span>
            {/if}
            {#if archive.total_layers && archive.layer_height}
              <span class="text-bambu-gray/50">·</span>
            {/if}
            {#if archive.layer_height}
              <span>{archive.layer_height}mm</span>
            {/if}
          </div>
        {/if}
        {#if archive.object_count != null && archive.object_count > 0}
          <div
            class="flex items-center gap-1.5 text-bambu-gray"
            title={archive.object_count === 1
              ? $t('archives.card.object', { count: archive.object_count })
              : $t('archives.card.objects', { count: archive.object_count })}
          >
            <Box class="w-3 h-3" />
            {archive.object_count === 1
              ? $t('archives.card.object', { count: archive.object_count })
              : $t('archives.card.objects', { count: archive.object_count })}
          </div>
        {/if}
        {#if archive.sliced_for_model}
          <div
            class="flex items-center gap-1.5 text-bambu-gray"
            title={$t('archives.card.slicedFor', { model: archive.sliced_for_model })}
          >
            <Printer class="w-3 h-3" />
            {archive.sliced_for_model}
          </div>
        {/if}
        {#if archive.filament_type}
          <div class="flex items-center gap-1.5 col-span-2">
            <span class="text-bambu-gray text-xs">{archive.filament_type}</span>
            {#if archive.filament_color}
              <div class="flex items-center gap-0.5 flex-wrap">
                {#each archive.filament_color.split(',') as color}
                  <div
                    class="w-3 h-3 rounded-full border border-black/20"
                    style:background-color={color}
                    title={color}
                  ></div>
                {/each}
              </div>
            {/if}
          </div>
        {/if}
      </div>
      <!-- Tags & Notes -->
      {#if archive.tags || archive.notes}
        <div class="flex flex-wrap items-center gap-1.5 mb-3">
          {#if archive.notes}
            <div
              class="flex items-center gap-1 px-1.5 py-0.5 bg-blue-100 dark:bg-blue-500/20 text-blue-700 dark:text-blue-400 rounded text-xs"
              title={archive.notes}
            >
              <StickyNote class="w-3 h-3" />
            </div>
          {/if}
          {#each archive.tags?.split(',') as tag}
            <span class="px-1.5 py-0.5 bg-bambu-dark-tertiary text-bambu-gray-light rounded text-xs">
              {tag.trim()}
            </span>
          {/each}
        </div>
      {/if}
      <!-- Spacer to push content to bottom -->
      <div class="flex-1"></div>
      <!-- Date, Size & Creator -->
      <div
        class="flex items-center justify-between text-xs text-bambu-gray border-t border-bambu-dark-tertiary pt-3"
      >
        <span>{formatDateTime(archive.created_at, timeFormat)}</span>
        <div class="flex items-center gap-2">
          {#if archive.created_by_username ?? archive.reprinted_by_username}
            <span
              class="flex items-center gap-1"
              title={$t('archives.card.uploadedBy', {
                name: archive.created_by_username ?? archive.reprinted_by_username,
              })}
            >
              <User class="w-3 h-3" />
              {archive.created_by_username ?? archive.reprinted_by_username}
            </span>
          {/if}
          <span>{archive.file_size ? formatFileSize(archive.file_size) : $t('archives.card.noFile')}</span>
        </div>
      </div>
      <!-- Actions -->
      <div class="flex gap-1 mt-3">
        {#if isGcodeFile}
          <Button
            variant="primary"
            size="sm"
            class="flex-1 min-w-0 overflow-hidden"
            aria-label={$t('common.print')}
            onclick={() => (showReprint = true)}
            disabled={!archive.file_path ||
              !hasPermission('queue:create') ||
              !archiveAction('reprint').allowed}
            title={!archive.file_path
              ? $t('archives.card.noFileForReprint')
              : !hasPermission('queue:create')
                ? $t('archives.permission.noAddToQueue')
                : !archiveAction('reprint').allowed
                  ? $t('archives.card.noPermissionReprint')
                  : undefined}
          >
            <Printer class="w-3 h-3 flex-shrink-0" />
            <span class="truncate">{$t('common.print')}</span>
          </Button>
          <Button
            variant="secondary"
            size="sm"
            class="min-w-0 p-1 sm:p-1.5"
            onclick={() => {
              const filename = archive.print_name || archive.filename || 'model';
              openInSlicerWithToken(archive.id, filename, 'file', preferredSlicer, archive.filename);
            }}
            title={$t('archives.card.openInBambuStudio')}
          >
            <ExternalLink class="w-3 h-3 sm:w-4 sm:h-4" />
          </Button>
        {:else}
          <Button
            variant="primary"
            size="sm"
            class="flex-1 min-w-0 overflow-hidden"
            onclick={() => {
              if (useWorkbench) {
                navigate(`/slicer/workbench?archive=${archive.id}`);
              } else if (useSlicerApi) {
                showSliceModal = true;
              } else {
                const filename = archive.print_name || archive.filename || 'model';
                openInSlicerWithToken(archive.id, filename, 'file', preferredSlicer, archive.filename);
              }
            }}
            title={useSlicerApi ? $t('slice.title') : $t('archives.card.openInBambuStudioToSlice')}
          >
            {#if useSlicerApi}
              <Cog class="w-3 h-3 flex-shrink-0" />
            {:else}
              <ExternalLink class="w-3 h-3 flex-shrink-0" />
            {/if}
            <span class="hidden xl:inline truncate">{$t('archives.card.slice')}</span>
          </Button>
        {/if}
        <Button
          variant="secondary"
          size="sm"
          class="min-w-0 p-1 sm:p-1.5"
          onclick={() => {
            const url = archive.external_url || archive.makerworld_url;
            if (url) window.open(url, '_blank', 'noopener,noreferrer');
          }}
          disabled={!archive.external_url && !archive.makerworld_url}
          title={archive.external_url
            ? $t('archives.card.externalLink')
            : archive.makerworld_url
              ? $t('archives.card.makerWorld', {
                  designer: archive.designer || $t('archives.card.viewProject'),
                })
              : $t('archives.card.noExternalLink')}
        >
          <Globe
            class={`w-3 h-3 sm:w-4 sm:h-4 ${!archive.external_url && !archive.makerworld_url ? 'opacity-20' : ''}`}
          />
        </Button>
        <Button
          variant="secondary"
          size="sm"
          class="min-w-0 p-1 sm:p-1.5"
          onclick={() => {
            api.downloadArchive(archive.id, `${archive.print_name || archive.filename}.3mf`).catch((err) => {
              console.error('Archive download failed:', err);
            });
          }}
          title={$t('archives.card.download')}
        >
          <Download class="w-3 h-3 sm:w-4 sm:h-4" />
        </Button>
        <Button
          variant="ghost"
          size="sm"
          class="min-w-0 p-1 sm:p-1.5"
          onclick={() => (showDeleteConfirm = true)}
          disabled={!archiveAction('delete').allowed}
          title={!archiveAction('delete').allowed
            ? $t('archives.card.noPermissionDelete')
            : $t('archives.card.delete')}
        >
          <Trash2 class="w-3 h-3 sm:w-4 sm:h-4 text-red-600 dark:text-red-400" />
        </Button>
      </div>
    </div>
    {@render actionsMenu()}
  </div>
{/if}

<!-- Edit Modal -->
{#if showEdit}
  <EditArchiveModal {archive} onClose={() => (showEdit = false)} />
{/if}
<!-- Print Log Modal — opened from the "N prints" badge or context menu (#1378) -->
{#if showPrintLog}
  <PrintLogModal
    archiveId={archive.id}
    archiveName={archive.print_name || archive.filename}
    onClose={() => (showPrintLog = false)}
  />
{/if}
<!-- Plate picker — shown only for multi-plate archives on 3D Preview click -->
{#if platePickerPlates}
  <PlatePickerModal
    plates={platePickerPlates}
    onSelect={(plateIndex) => {
      platePickerPlates = null;
      navigate(`/gcode-viewer?archive=${archive.id}&plate=${plateIndex}`);
    }}
    onClose={() => (platePickerPlates = null)}
  />
{/if}
<!-- Reprint Modal -->
{#if showReprint}
  <PrintModal
    onSuccess={() => queryClient.invalidateQueries({ queryKey: ['archives'] })}
    mode="create"
    archiveId={archive.id}
    archiveName={archive.print_name || archive.filename}
    onClose={() => (showReprint = false)}
  />
{/if}
<!-- Slice Modal -->
{#if showSliceModal}
  <SliceModal
    source={{ kind: 'archive', id: archive.id, filename: archive.print_name || archive.filename || 'model' }}
    onClose={() => (showSliceModal = false)}
  />
{/if}
{#if showRunPipeline}
  <RunWithPipelineModal
    source={{ kind: 'archive', id: archive.id, filename: archive.print_name || archive.filename || 'model' }}
    onClose={() => (showRunPipeline = false)}
  />
{/if}
<!-- Delete Confirmation -->
{#if showDeleteConfirm}
  <ConfirmModal
    title={$t('archives.modal.deleteArchive')}
    message={$t('archives.modal.deleteConfirm', { name: archive.print_name || archive.filename })}
    confirmText={$t('archives.modal.deleteButton')}
    variant="danger"
    confirmDisabled={(deleteImpactQuery.data?.currently_printing ?? 0) > 0}
    onConfirm={() => {
      deleteMutation.mutate(deletePurgeStats);
      showDeleteConfirm = false;
      deletePurgeStats = false;
    }}
    onCancel={() => {
      showDeleteConfirm = false;
      deletePurgeStats = false;
    }}
  >
    {#if (deleteImpactQuery.data?.related_queue_items ?? 0) > 0}
      <div
        class={(deleteImpactQuery.data?.currently_printing ?? 0) > 0
          ? 'text-sm text-red-600 dark:text-red-400 mb-2'
          : 'text-sm text-amber-600 dark:text-amber-400 mb-2'}
      >
        {(deleteImpactQuery.data?.currently_printing ?? 0) > 0
          ? $t('archives.modal.deleteBlockedByPrinting', {
              count: deleteImpactQuery.data!.currently_printing,
            })
          : $t('archives.modal.deleteQueueItemsWarning', {
              count: deleteImpactQuery.data!.related_queue_items,
            })}
      </div>
    {/if}
    <label class="flex items-start gap-2 cursor-pointer text-sm text-bambu-gray">
      <input
        type="checkbox"
        class="mt-0.5 accent-red-500"
        checked={deletePurgeStats}
        onchange={(e) => (deletePurgeStats = e.currentTarget.checked)}
      />
      <span>{$t('archives.modal.deletePurgeStats')}</span>
    </label>
  </ConfirmModal>
{/if}
<!-- Delete Source 3MF Confirmation -->
{#if showDeleteSource3mfConfirm}
  <ConfirmModal
    title={$t('archives.modal.removeSource3mf')}
    message={$t('archives.modal.removeSource3mfConfirm', { name: archive.print_name || archive.filename })}
    confirmText={$t('archives.modal.removeButton')}
    variant="danger"
    onConfirm={() => {
      source3mfDeleteMutation.mutate();
      showDeleteSource3mfConfirm = false;
    }}
    onCancel={() => (showDeleteSource3mfConfirm = false)}
  />
{/if}
<!-- Delete F3D Confirmation -->
{#if showDeleteF3dConfirm}
  <ConfirmModal
    title={$t('archives.modal.removeF3d')}
    message={$t('archives.modal.removeF3dConfirm', { name: archive.print_name || archive.filename })}
    confirmText={$t('archives.modal.removeButton')}
    variant="danger"
    onConfirm={() => {
      f3dDeleteMutation.mutate();
      showDeleteF3dConfirm = false;
    }}
    onCancel={() => (showDeleteF3dConfirm = false)}
  />
{/if}
<!-- Delete Timelapse Confirmation -->
{#if showDeleteTimelapseConfirm}
  <ConfirmModal
    title={$t('archives.modal.removeTimelapse')}
    message={$t('archives.modal.removeTimelapseConfirm', { name: archive.print_name || archive.filename })}
    confirmText={$t('archives.modal.removeButton')}
    variant="danger"
    onConfirm={() => {
      timelapseDeleteMutation.mutate();
      showDeleteTimelapseConfirm = false;
    }}
    onCancel={() => (showDeleteTimelapseConfirm = false)}
  />
{/if}
<!-- Timelapse Viewer Modal -->
{#if showTimelapse && archive.timelapse_path}
  <TimelapseViewer
    canEdit={archiveAction('update').allowed}
    src={api.getArchiveTimelapse(archive.id)}
    title={$t('archives.modal.timelapse', { name: archive.print_name || archive.filename })}
    downloadFilename={`${archive.print_name || archive.filename}_timelapse.mp4`}
    archiveId={archive.id}
    onClose={() => (showTimelapse = false)}
    onEdit={() => {
      queryClient.invalidateQueries({ queryKey: ['archives'] });
      showTimelapse = false; // Close viewer to reload fresh video
    }}
  />
{/if}
<!-- Timelapse Selection Modal -->
{#if showTimelapseSelect && availableTimelapses.length > 0}
  <Dialog label={$t('archives.modal.selectTimelapse')} onClose={() => (showTimelapseSelect = false)}>
    <div class="bg-card-dark rounded-lg max-w-lg w-full max-h-[80vh] flex flex-col">
      <div class="flex items-center justify-between p-4 border-b border-gray-700">
        <div>
          <h3 class="text-lg font-semibold text-white">{$t('archives.modal.selectTimelapse')}</h3>
          <p class="text-sm text-gray-400 mt-1">{$t('archives.modal.selectTimelapseDesc')}</p>
        </div>
        <button
          onclick={() => {
            showTimelapseSelect = false;
            availableTimelapses = [];
          }}
          class="text-gray-400 hover:text-white p-1"
        >
          <X class="w-5 h-5" />
        </button>
      </div>
      <div class="overflow-y-auto flex-1 p-2">
        {#each availableTimelapses as file (file.name)}
          <button
            onclick={() => timelapseSelectMutation.mutate(file.name)}
            disabled={timelapseSelectMutation.isPending}
            class="w-full text-left p-3 rounded-lg hover:bg-gray-700 transition-colors flex items-center gap-3 disabled:opacity-50"
          >
            <Film class="w-8 h-8 text-bambu-green flex-shrink-0" />
            <div class="flex-1 min-w-0">
              <p class="text-white font-medium truncate">{file.name}</p>
              <p class="text-sm text-gray-400">
                {formatFileSize(file.size)}
                {file.mtime && ` • ${formatDateTime(file.mtime, timeFormat)}`}
              </p>
            </div>
          </button>
        {/each}
      </div>
      <div class="p-4 border-t border-gray-700">
        <Button
          variant="secondary"
          onclick={() => {
            showTimelapseSelect = false;
            availableTimelapses = [];
          }}
          class="w-full"
        >
          Cancel
        </Button>
      </div>
    </div>
  </Dialog>
{/if}
<!-- QR Code Modal -->
{#if showQRCode}
  <QRCodeModal
    archiveId={archive.id}
    archiveName={archive.print_name || archive.filename}
    returnFocusTo={archiveRef?.querySelector<HTMLButtonElement>('[data-archive-menu]')}
    onClose={() => (showQRCode = false)}
  />
{/if}
<!-- Photo Gallery Modal -->
{#if showPhotos && archive.photos && archive.photos.length > 0}
  <PhotoGalleryModal
    archiveId={archive.id}
    archiveName={archive.print_name || archive.filename}
    photos={archive.photos}
    onClose={() => (showPhotos = false)}
    onDelete={archiveAction('update').allowed
      ? async (filename) => {
          try {
            await api.deleteArchivePhoto(archive.id, filename);
            queryClient.invalidateQueries({ queryKey: ['archives'] });
            showToast($t('archives.toast.photoDeleted'));
          } catch {
            showToast($t('archives.toast.failedDeletePhoto'), 'error');
          }
        }
      : undefined}
  />
{/if}
<!-- Project Page Modal -->
{#if showProjectPage}
  <ProjectPageModal
    canEdit={archiveAction('update').allowed}
    archiveId={archive.id}
    archiveName={archive.print_name || archive.filename}
    returnFocusTo={archiveRef?.querySelector<HTMLButtonElement>('[data-archive-menu]')}
    onClose={() => (showProjectPage = false)}
  />
{/if}
<!-- Hidden file input for source 3MF upload -->
<input
  bind:this={source3mfInputRef}
  type="file"
  accept=".3mf"
  class="hidden"
  onchange={(e) => {
    const file = e.currentTarget.files?.[0];
    if (file) {
      source3mfUploadMutation.mutate(file);
    }
    e.currentTarget.value = '';
  }}
/>
<!-- Hidden file input for F3D upload -->
<input
  bind:this={f3dInputRef}
  type="file"
  accept=".f3d"
  class="hidden"
  onchange={(e) => {
    const file = e.currentTarget.files?.[0];
    if (file) {
      f3dUploadMutation.mutate(file);
    }
    e.currentTarget.value = '';
  }}
/>
<!-- Hidden file input for timelapse upload -->
<input
  bind:this={timelapseInputRef}
  type="file"
  accept=".mp4,.avi,.mkv"
  class="hidden"
  onchange={(e) => {
    const file = e.currentTarget.files?.[0];
    if (file) {
      timelapseUploadMutation.mutate(file);
    }
    e.currentTarget.value = '';
  }}
/>
