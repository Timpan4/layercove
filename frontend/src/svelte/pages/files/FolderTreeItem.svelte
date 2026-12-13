<script lang="ts">
  import { actionMenu } from './actionMenu';
  import { t } from '../../i18n';
  import { untrack } from 'svelte';
  import type { LibraryFolderTree } from '../../../api/client';
  import { hasPermission } from '../../auth.svelte';
  import FolderTreeItem from './FolderTreeItem.svelte';
  import {
    FolderOpen,
    Trash2,
    MoreVertical,
    ChevronRight,
    Link2,
    Archive as ArchiveIcon,
    Briefcase,
    Pencil,
    Lock,
    FolderSymlink,
  } from '@lucide/svelte';
  interface FolderTreeItemProps {
    folder: LibraryFolderTree;
    selectedFolderId: number | null;
    onSelect: (id: number | null) => void;
    onDelete: (id: number) => void;
    onLink: (folder: LibraryFolderTree) => void;
    onRename: (folder: LibraryFolderTree) => void;
    depth?: number;
    wrapNames?: boolean;
    defaultExpanded?: boolean;
  }

  let {
    folder,
    selectedFolderId,
    onSelect,
    onDelete,
    onLink,
    onRename,
    depth = 0,
    wrapNames = false,
    defaultExpanded = true,
  }: FolderTreeItemProps = $props();
  let expanded = $state(untrack(() => defaultExpanded));
  let showActions = $state(false);
  let actionsRef = $state<HTMLButtonElement | null>(null);
  const hasChildren = $derived(folder.children.length > 0);
  const isLinked = $derived(folder.project_id || folder.archive_id);
  const isExternal = $derived(folder.is_external);
</script>

<div>
  <div
    class={`group flex items-center gap-1 px-2 py-1.5 rounded cursor-pointer transition-colors ${
      selectedFolderId === folder.id ? 'bg-bambu-green/20 text-bambu-green' : 'hover:bg-bambu-dark text-white'
    }`}
    style:padding-left={`${8 + depth * 12}px`}
    role="presentation"
    onclick={() => onSelect(folder.id)}
  >
    {#if hasChildren}<button
        onclick={(e) => {
          e.stopPropagation();
          expanded = !expanded;
        }}
        aria-expanded={expanded}
        aria-label={folder.name}
        class="p-0.5 hover:bg-bambu-dark-tertiary rounded"
      >
        <ChevronRight class={`w-3.5 h-3.5 transition-transform ${expanded ? 'rotate-90' : ''}`} />
      </button>{:else}<div class="w-4.5"></div>{/if}
    {#if isExternal}<FolderSymlink
        class="w-4 h-4 text-purple-600 dark:text-purple-400 flex-shrink-0"
      />{:else}<FolderOpen class="w-4 h-4 text-bambu-green flex-shrink-0" />{/if}
    <button
      type="button"
      class={`text-left text-sm flex-1 min-w-0 ${wrapNames ? 'break-all' : 'truncate'}`}
      title={folder.name}
    >
      {folder.name}
    </button>

    {#if isLinked}<button
        onclick={(e) => {
          e.stopPropagation();
          onLink(folder);
        }}
        class="flex-shrink-0 flex items-center gap-1 text-xs px-1.5 py-0.5 rounded bg-blue-100 dark:bg-blue-500/20 text-blue-700 dark:text-blue-400 hover:bg-blue-200 dark:hover:bg-blue-500/30 transition-colors"
        title={`${folder.project_name ? `Project: ${folder.project_name}` : `Archive: ${folder.archive_name}`} (click to change)`}
      >
        <Link2 class="w-3 h-3" />
        {#if folder.project_name}<Briefcase class="w-3 h-3" />{:else}<ArchiveIcon class="w-3 h-3" />{/if}
      </button>{/if}

    {#if isExternal && folder.external_readonly}<span title={$t('fileManager.readOnly')}>
        <Lock class="w-3 h-3 text-amber-600 dark:text-amber-400 flex-shrink-0" />
      </span>{/if}
    {#if folder.file_count > 0}<span class="flex-shrink-0 text-xs text-bambu-gray">
        {folder.file_count}
      </span>{/if}

    {#if !isLinked && !isExternal}<button
        onclick={(e) => {
          e.stopPropagation();
          onLink(folder);
        }}
        class="flex-shrink-0 p-1 rounded hover:bg-bambu-dark-tertiary"
        title={$t('fileManager.linkToProjectOrArchive')}
      >
        <Link2 class="w-3.5 h-3.5 text-bambu-gray hover:text-bambu-green" />
      </button>{/if}
    <div
      class={`flex-shrink-0 flex items-center gap-0.5 transition-opacity ${wrapNames ? '' : 'opacity-0 group-hover:opacity-100 group-focus-within:opacity-100'}`}
      role="presentation"
      onclick={(e) => e.stopPropagation()}
    >
      <div class="relative">
        <button
          aria-label={`${$t('common.actions')}: ${folder.name}`}
          bind:this={actionsRef}
          aria-expanded={showActions}
          onclick={() => (showActions = !showActions)}
          class="p-1 rounded hover:bg-bambu-dark-tertiary"
        >
          <MoreVertical class="w-3.5 h-3.5 text-bambu-gray" />
        </button>
        {#if showActions}
          <div
            popover="manual"
            use:actionMenu={{ trigger: actionsRef, close: () => (showActions = false) }}
            class="fixed inset-auto m-0 w-max max-w-[calc(100vw-1rem)] max-h-[calc(100dvh-1rem)] overflow-y-auto bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg shadow-xl py-1 min-w-[120px]"
          >
            <button
              class={`w-full px-3 py-1.5 text-left text-sm flex items-center gap-2 ${
                hasPermission('library:update_all')
                  ? 'text-white hover:bg-bambu-dark'
                  : 'text-bambu-gray cursor-not-allowed'
              }`}
              onclick={() => {
                if (hasPermission('library:update_all')) {
                  onRename(folder);
                  showActions = false;
                }
              }}
              disabled={!hasPermission('library:update_all')}
              title={!hasPermission('library:update_all')
                ? $t('fileManager.noPermissionRenameFolder')
                : undefined}
            >
              <Pencil class="w-3.5 h-3.5" />
              {$t('common.rename')}
            </button>
            <button
              class={`w-full px-3 py-1.5 text-left text-sm flex items-center gap-2 ${
                hasPermission('library:update_all')
                  ? 'text-white hover:bg-bambu-dark'
                  : 'text-bambu-gray cursor-not-allowed'
              }`}
              onclick={() => {
                if (hasPermission('library:update_all')) {
                  onLink(folder);
                  showActions = false;
                }
              }}
              disabled={!hasPermission('library:update_all')}
              title={!hasPermission('library:update_all')
                ? $t('fileManager.noPermissionLinkFolder')
                : undefined}
            >
              <Link2 class="w-3.5 h-3.5" />
              {isLinked ? $t('fileManager.changeLink') : $t('fileManager.linkTo')}
            </button>
            <button
              class={`w-full px-3 py-1.5 text-left text-sm flex items-center gap-2 ${
                hasPermission('library:delete_all')
                  ? 'text-red-700 dark:text-red-400 hover:bg-bambu-dark'
                  : 'text-bambu-gray cursor-not-allowed'
              }`}
              onclick={() => {
                if (hasPermission('library:delete_all')) {
                  onDelete(folder.id);
                  showActions = false;
                }
              }}
              disabled={!hasPermission('library:delete_all')}
              title={!hasPermission('library:delete_all')
                ? $t('fileManager.noPermissionDeleteFolder')
                : undefined}
            >
              <Trash2 class="w-3.5 h-3.5" />
              {$t('common.delete')}
            </button>
          </div>
        {/if}
      </div>
    </div>
  </div>
  {#if hasChildren && expanded}<div>
      {#each folder.children as child (child.id)}
        <FolderTreeItem
          folder={child}
          {selectedFolderId}
          {onSelect}
          {onDelete}
          {onLink}
          {onRename}
          depth={depth + 1}
          {wrapNames}
          {defaultExpanded}
        />
      {/each}
    </div>{/if}
</div>
