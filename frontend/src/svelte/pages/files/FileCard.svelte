<script lang="ts">
  import { actionMenu } from './actionMenu';
  import { t } from '../../i18n';
  import type { LibraryFileListItem } from '../../../api/client';
  import { hasPermission } from '../../auth.svelte';
  import { api } from '../../../api/client';
  import { formatFileSize } from '../../../utils/file';
  import { formatDuration } from '../../../utils/date';
  import { isSliceableFilename, isSlicedFilename } from './filenames';
  import { auth } from '../../auth.svelte';
  import {
    Trash2,
    Download,
    MoreVertical,
    FileBox,
    Clock,
    Cog,
    Play,
    Printer,
    Pencil,
    Image,
    User,
    Box,
    Tag as TagIcon,
  } from '@lucide/svelte';

  interface FileCardProps {
    file: LibraryFileListItem;
    isSelected: boolean;
    isMobile: boolean;
    onSelect: (id: number) => void;
    onDelete: (id: number) => void;
    onDownload: (id: number) => void;
    onPrint?: (file: LibraryFileListItem) => void;
    onSlice?: (file: LibraryFileListItem) => void;
    onEditSlice?: (file: LibraryFileListItem) => void;
    onRunPipeline?: (file: LibraryFileListItem, trigger: HTMLElement | null) => void;
    useSlicerApi?: boolean;
    onPreview3d?: (file: LibraryFileListItem) => void;
    onRename?: (file: LibraryFileListItem) => void;
    onGenerateThumbnail?: (file: LibraryFileListItem) => void;
    onTagClick?: (tagId: number) => void;
    thumbnailVersion?: number;
  }

  let {
    file,
    isSelected,
    isMobile,
    onSelect,
    onDelete,
    onDownload,
    onPrint,
    onSlice,
    onEditSlice,
    onRunPipeline,
    useSlicerApi,
    onPreview3d,
    onRename,
    onGenerateThumbnail,
    onTagClick,
    thumbnailVersion,
  }: FileCardProps = $props();
  const canLibraryFileAction = $derived(auth.authorization.libraryFileAction);
  const authEnabled = $derived(auth.authEnabled);
  let showActions = $state(false);
  let actionsRef = $state<HTMLButtonElement | null>(null);
</script>

<div
  class={`group relative bg-bambu-dark-secondary rounded-lg border transition-all cursor-pointer ${
    isSelected
      ? 'border-bambu-green ring-1 ring-bambu-green'
      : 'border-bambu-dark-tertiary hover:border-bambu-green/50'
  }`}
  role="presentation"
  onclick={() => onSelect(file.id)}
>
  <div class="aspect-square rounded-t-lg bg-bambu-dark flex items-center justify-center overflow-hidden">
    {#if file.thumbnail_path}<img
        src={`${api.getLibraryFileThumbnailUrl(file.id)}${thumbnailVersion ? (api.getLibraryFileThumbnailUrl(file.id).includes('?') ? '&' : '?') + `v=${thumbnailVersion}` : ''}`}
        alt={file.filename}
        class="w-full h-full object-cover"
      />{:else}<FileBox class="w-12 h-12 text-bambu-gray/30" />{/if}

    <div
      class={`absolute top-2 right-2 text-xs px-1.5 py-0.5 rounded font-medium ${
        file.file_type === '3mf'
          ? 'bg-bambu-green/90 text-white'
          : file.file_type === 'gcode' || file.file_type === 'gcode.3mf'
            ? 'bg-blue-500/90 text-white'
            : file.file_type === 'stl'
              ? 'bg-purple-500/90 text-white'
              : 'bg-bambu-gray/90 text-white'
      }`}
    >
      {file.file_type.toUpperCase()}
    </div>
  </div>

  <div class="p-3">
    <h3 class="text-sm font-medium text-white truncate" title={file.print_name || file.filename}>
      {file.print_name || file.filename}
    </h3>
    <div class="flex items-center gap-3 mt-1 text-xs text-bambu-gray">
      <span>{formatFileSize(file.file_size)}</span>
      {#if file.print_time_seconds}<span class="flex items-center gap-1">
          <Clock class="w-3 h-3" />
          {formatDuration(file.print_time_seconds)}
        </span>{/if}
    </div>
    {#if file.sliced_for_model}<div class="mt-1 text-xs text-bambu-gray flex items-center gap-1">
        <Printer class="w-3 h-3" />
        {file.sliced_for_model}
      </div>{/if}
    {#if file.print_count > 0}<div class="mt-1 text-xs text-bambu-green">
        {$t('fileManager.printedCount', { count: file.print_count })}
      </div>{/if}
    {#if authEnabled && file.created_by_username}<div
        class="mt-1 text-xs text-bambu-gray flex items-center gap-1"
      >
        <User class="w-3 h-3" />
        {file.created_by_username}
      </div>{/if}
    {#if (file.tags?.length ?? 0) > 0}<div
        class="mt-2 flex flex-wrap gap-1"
        role="presentation"
        onclick={(e) => e.stopPropagation()}
      >
        {#each file.tags as tg (tg.id)}
          <button
            type="button"
            onclick={() => onTagClick?.(tg.id)}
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
    class={`absolute bottom-2 right-2 transition-opacity ${isMobile || showActions ? 'opacity-100' : 'opacity-0 group-hover:opacity-100 group-focus-within:opacity-100'}`}
    role="presentation"
    onclick={(e) => e.stopPropagation()}
  >
    <button
      aria-label={`${$t('common.actions')}: ${file.print_name || file.filename}`}
      bind:this={actionsRef}
      aria-expanded={showActions}
      onclick={() => (showActions = !showActions)}
      class="p-1.5 rounded bg-bambu-dark-secondary/90 hover:bg-bambu-dark-tertiary"
    >
      <MoreVertical class="w-4 h-4 text-bambu-gray" />
    </button>
    {#if showActions}
      <div
        popover="manual"
        use:actionMenu={{ trigger: actionsRef, close: () => (showActions = false) }}
        class="fixed inset-auto m-0 w-max max-w-[calc(100vw-1rem)] max-h-[calc(100dvh-1rem)] overflow-y-auto bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg shadow-xl py-1 min-w-[140px]"
      >
        {#if onPrint && isSlicedFilename(file.filename)}<button
            class={`w-full px-3 py-1.5 text-left text-sm flex items-center gap-2 ${
              hasPermission('queue:create')
                ? 'text-bambu-green hover:bg-bambu-dark'
                : 'text-bambu-gray cursor-not-allowed'
            }`}
            onclick={() => {
              if (hasPermission('queue:create')) {
                onPrint(file);
                showActions = false;
              }
            }}
            disabled={!hasPermission('queue:create')}
            title={!hasPermission('queue:create') ? $t('fileManager.noPermissionAddToQueue') : undefined}
          >
            <Printer class="w-3.5 h-3.5" />
            {$t('common.print')}
          </button>{/if}
        {#if onSlice && useSlicerApi && isSliceableFilename(file.filename)}<button
            class={`w-full px-3 py-1.5 text-left text-sm flex items-center gap-2 ${
              hasPermission('library:upload')
                ? 'text-white hover:bg-bambu-dark'
                : 'text-bambu-gray cursor-not-allowed'
            }`}
            onclick={() => {
              if (hasPermission('library:upload')) {
                onSlice(file);
                showActions = false;
              }
            }}
            disabled={!hasPermission('library:upload')}
            title={!hasPermission('library:upload') ? $t('fileManager.noPermissionSlice') : undefined}
          >
            <Cog class="w-3.5 h-3.5" />
            {$t('slice.quickAction', { defaultValue: 'Quick slice' })}
          </button>{/if}
        {#if onEditSlice && useSlicerApi && isSliceableFilename(file.filename)}<button
            class={`w-full px-3 py-1.5 text-left text-sm flex items-center gap-2 ${hasPermission('library:upload') ? 'text-white hover:bg-bambu-dark' : 'text-bambu-gray cursor-not-allowed'}`}
            onclick={() => {
              if (hasPermission('library:upload')) {
                onEditSlice(file);
                showActions = false;
              }
            }}
            disabled={!hasPermission('library:upload')}
            title={!hasPermission('library:upload') ? $t('fileManager.noPermissionSlice') : undefined}
          >
            <Cog class="w-3.5 h-3.5" />
            {$t('slice.workbenchAction', { defaultValue: 'Edit in workbench' })}
          </button>{/if}
        {#if onRunPipeline && useSlicerApi && isSliceableFilename(file.filename)}<button
            class={`w-full px-3 py-1.5 text-left text-sm flex items-center gap-2 ${
              hasPermission('pipelines:run')
                ? 'text-white hover:bg-bambu-dark'
                : 'text-bambu-gray cursor-not-allowed'
            }`}
            onclick={() => {
              if (hasPermission('pipelines:run')) {
                onRunPipeline(file, actionsRef);
                showActions = false;
              }
            }}
            disabled={!hasPermission('pipelines:run')}
            title={!hasPermission('pipelines:run') ? $t('library.runWithPipeline.noPermission') : undefined}
          >
            <Play class="w-3.5 h-3.5" />
            {$t('library.runWithPipeline.actionLabel')}
          </button>{/if}
        {#if onPreview3d && (file.file_type === '3mf' || file.file_type === 'gcode' || file.file_type === 'stl' || file.file_type === 'gcode.3mf')}<button
            class={`w-full px-3 py-1.5 text-left text-sm flex items-center gap-2 ${
              hasPermission('library:read')
                ? 'text-white hover:bg-bambu-dark'
                : 'text-bambu-gray cursor-not-allowed'
            }`}
            onclick={() => {
              if (hasPermission('library:read')) {
                onPreview3d(file);
                showActions = false;
              }
            }}
            disabled={!hasPermission('library:read')}
            title={!hasPermission('library:read') ? 'You do not have permission to preview files' : undefined}
          >
            <Box class="w-3.5 h-3.5" />
            3D Preview
          </button>{/if}
        <button
          class={`w-full px-3 py-1.5 text-left text-sm flex items-center gap-2 ${
            hasPermission('library:read')
              ? 'text-white hover:bg-bambu-dark'
              : 'text-bambu-gray cursor-not-allowed'
          }`}
          onclick={() => {
            if (hasPermission('library:read')) {
              onDownload(file.id);
              showActions = false;
            }
          }}
          disabled={!hasPermission('library:read')}
          title={!hasPermission('library:read') ? $t('fileManager.noPermissionDownload') : undefined}
        >
          <Download class="w-3.5 h-3.5" />
          {$t('common.download')}
        </button>
        {#if onRename}<button
            class={`w-full px-3 py-1.5 text-left text-sm flex items-center gap-2 ${
              canLibraryFileAction('update', file.created_by_id).allowed
                ? 'text-white hover:bg-bambu-dark'
                : 'text-bambu-gray cursor-not-allowed'
            }`}
            onclick={() => {
              if (canLibraryFileAction('update', file.created_by_id).allowed) {
                onRename(file);
                showActions = false;
              }
            }}
            disabled={!canLibraryFileAction('update', file.created_by_id).allowed}
            title={!canLibraryFileAction('update', file.created_by_id).allowed
              ? $t('fileManager.noPermissionRenameFile')
              : undefined}
          >
            <Pencil class="w-3.5 h-3.5" />
            {$t('common.rename')}
          </button>{/if}
        {#if onGenerateThumbnail && file.file_type === 'stl'}<button
            class={`w-full px-3 py-1.5 text-left text-sm flex items-center gap-2 ${
              canLibraryFileAction('update', file.created_by_id).allowed
                ? 'text-white hover:bg-bambu-dark'
                : 'text-bambu-gray cursor-not-allowed'
            }`}
            onclick={() => {
              if (canLibraryFileAction('update', file.created_by_id).allowed) {
                onGenerateThumbnail(file);
                showActions = false;
              }
            }}
            disabled={!canLibraryFileAction('update', file.created_by_id).allowed}
            title={!canLibraryFileAction('update', file.created_by_id).allowed
              ? $t('fileManager.noPermissionGenerateThumbnail')
              : undefined}
          >
            <Image class="w-3.5 h-3.5" />
            {$t('fileManager.generateThumbnail')}
          </button>{/if}
        <button
          class={`w-full px-3 py-1.5 text-left text-sm flex items-center gap-2 ${
            canLibraryFileAction('delete', file.created_by_id).allowed
              ? 'text-red-700 dark:text-red-400 hover:bg-bambu-dark'
              : 'text-bambu-gray cursor-not-allowed'
          }`}
          onclick={() => {
            if (canLibraryFileAction('delete', file.created_by_id).allowed) {
              onDelete(file.id);
              showActions = false;
            }
          }}
          disabled={!canLibraryFileAction('delete', file.created_by_id).allowed}
          title={!canLibraryFileAction('delete', file.created_by_id).allowed
            ? $t('fileManager.noPermissionDeleteFile')
            : undefined}
        >
          <Trash2 class="w-3.5 h-3.5" />
          {$t('common.delete')}
        </button>
      </div>
    {/if}
  </div>

  <input
    type="checkbox"
    aria-label={file.print_name || file.filename}
    checked={isSelected}
    onchange={() => onSelect(file.id)}
    onclick={(event) => event.stopPropagation()}
    class="absolute top-2 left-2 w-5 h-5 rounded border-2 border-white/30 bg-bambu-dark text-bambu-green cursor-pointer focus:ring-bambu-green"
  />
</div>
