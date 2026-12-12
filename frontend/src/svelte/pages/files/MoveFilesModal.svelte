<script lang="ts">
  import { FolderOpen, Loader2 } from '@lucide/svelte';
  import { t } from '../../i18n';
  import Button from '../../Button.svelte';
  import { folderOptions } from './folders';
  import { dialog } from './dialog';

  import type { LibraryFolderTree } from '../../../api/client';
  const uid = $props.id();
  interface MoveFilesModalProps {
    folders: LibraryFolderTree[];
    selectedFiles: number[];
    currentFolderId: number | null;
    onClose: () => void;
    onMove: (folderId: number | null) => void;
    isLoading: boolean;
  }

  let { folders, selectedFiles, currentFolderId, onClose, onMove, isLoading }: MoveFilesModalProps = $props();
  let targetFolder = $state<number | null>(null);

  const flatFolders = $derived([
    { id: null, name: $t('fileManager.rootNoFolder'), depth: 0 },
    ...folderOptions(folders).map(({ folder, depth }) => ({ id: folder.id, name: folder.name, depth })),
  ]);
</script>

<div
  role="dialog"
  aria-modal="true"
  aria-labelledby={uid}
  tabindex="-1"
  use:dialog={{ close: onClose, busy: isLoading }}
  class="fixed inset-0 bg-black/70 flex items-center justify-center z-50 p-4"
>
  <div class="bg-bambu-dark-secondary rounded-lg w-full max-w-sm border border-bambu-dark-tertiary">
    <div class="p-4 border-b border-bambu-dark-tertiary">
      <h2 id={uid} class="text-lg font-semibold text-white">
        {$t('fileManager.moveFiles', { count: selectedFiles.length })}
      </h2>
    </div>
    <div class="p-4 space-y-4">
      <div class="max-h-64 overflow-y-auto space-y-1">
        {#each flatFolders as folder (folder.id ?? 'root')}
          <button
            onclick={() => (targetFolder = folder.id)}
            disabled={folder.id === currentFolderId}
            class={`w-full text-left px-3 py-2 rounded transition-colors flex items-center gap-2 ${
              targetFolder === folder.id
                ? 'bg-bambu-green/20 text-bambu-green'
                : folder.id === currentFolderId
                  ? 'opacity-50 cursor-not-allowed text-bambu-gray'
                  : 'hover:bg-bambu-dark text-white'
            }`}
            style:padding-left={`${12 + folder.depth * 16}px`}
          >
            <FolderOpen class="w-4 h-4" />
            {folder.name}
            {#if folder.id === currentFolderId}<span class="text-xs text-bambu-gray ml-auto">
                ({$t('fileManager.current')})
              </span>{/if}
          </button>
        {/each}
      </div>
      <div class="flex justify-end gap-2 pt-2">
        <Button type="button" variant="secondary" onclick={onClose}>
          {$t('common.cancel')}
        </Button>
        <Button onclick={() => onMove(targetFolder)} disabled={isLoading}>
          {#if isLoading}<Loader2 class="w-4 h-4 animate-spin" />{:else}{$t('common.move')}{/if}
        </Button>
      </div>
    </div>
  </div>
</div>
