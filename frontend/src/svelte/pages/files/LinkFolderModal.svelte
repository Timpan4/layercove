<script lang="ts">
  import { Loader2, FileBox, X, Link2, Unlink, Archive as ArchiveIcon, Briefcase } from '@lucide/svelte';
  import { t } from '../../i18n';
  import Button from '../../Button.svelte';
  import { dialog } from './dialog';
  import { untrack } from 'svelte';
  import type { LibraryFolderTree, LibraryFolderUpdate } from '../../../api/client';
  import { resource } from './resource.svelte';
  import { api } from '../../../api/client';
  const uid = $props.id();
  interface LinkFolderModalProps {
    folder: LibraryFolderTree;
    onClose: () => void;
    onLink: (update: LibraryFolderUpdate) => void;
    isLoading: boolean;
  }

  let { folder, onClose, onLink, isLoading }: LinkFolderModalProps = $props();
  let linkType = $state<'project' | 'archive'>(untrack(() => (folder.archive_id ? 'archive' : 'project')));
  let selectedId = $state<number | null>(untrack(() => folder.project_id || folder.archive_id || null));
  const projectList = resource(() => api.getProjects());
  const archiveList = resource(() => api.getArchives(undefined, undefined, 100));
  const projects = $derived(projectList.data?.slice().sort((a, b) => a.name.localeCompare(b.name)));
  const archives = $derived(archiveList.data);
  const handleSave = () => {
    if (linkType === 'project') {
      onLink({
        project_id: selectedId,
        archive_id: 0, // Unlink archive
      });
    } else {
      onLink({
        project_id: 0, // Unlink project
        archive_id: selectedId,
      });
    }
  };

  const handleUnlink = () => {
    onLink({
      project_id: 0,
      archive_id: 0,
    });
  };

  const isLinked = $derived(folder.project_id || folder.archive_id);
</script>

<div
  role="dialog"
  aria-modal="true"
  aria-labelledby={uid}
  tabindex="-1"
  use:dialog={{ close: onClose, busy: isLoading }}
  class="fixed inset-0 bg-black/70 flex items-center justify-center z-50 p-4"
>
  <div class="bg-bambu-dark-secondary rounded-lg w-full max-w-md border border-bambu-dark-tertiary">
    <div class="p-4 border-b border-bambu-dark-tertiary flex items-center justify-between">
      <h2 id={uid} class="text-lg font-semibold text-white flex items-center gap-2">
        <Link2 class="w-5 h-5 text-bambu-green" />
        {$t('fileManager.linkFolder')}
      </h2>
      <button onclick={onClose} class="p-1 hover:bg-bambu-dark rounded">
        <X class="w-5 h-5 text-bambu-gray" />
      </button>
    </div>

    <div class="p-4 space-y-4">
      <p class="text-sm text-bambu-gray">
        {$t('fileManager.linkFolderDescription', { name: folder.name })}
      </p>

      <div class="flex gap-2">
        <button
          onclick={() => {
            linkType = 'project';
            selectedId = null;
          }}
          class={`flex-1 flex items-center justify-center gap-2 px-3 py-2 rounded-lg border transition-colors ${
            linkType === 'project'
              ? 'border-bambu-green bg-bambu-green/10 text-bambu-green'
              : 'border-bambu-dark-tertiary text-bambu-gray hover:text-white'
          }`}
        >
          <Briefcase class="w-4 h-4" />
          {$t('fileManager.project')}
        </button>
        <button
          onclick={() => {
            linkType = 'archive';
            selectedId = null;
          }}
          class={`flex-1 flex items-center justify-center gap-2 px-3 py-2 rounded-lg border transition-colors ${
            linkType === 'archive'
              ? 'border-bambu-green bg-bambu-green/10 text-bambu-green'
              : 'border-bambu-dark-tertiary text-bambu-gray hover:text-white'
          }`}
        >
          <ArchiveIcon class="w-4 h-4" />
          {$t('fileManager.archive')}
        </button>
      </div>

      <div class="max-h-64 overflow-y-auto space-y-1 bg-bambu-dark rounded-lg p-2">
        {#if linkType === 'project'}{#if projects && projects.length > 0}{#each projects as project (project.id)}
              <button
                onclick={() => (selectedId = project.id)}
                class={`w-full text-left px-3 py-2 rounded transition-colors flex items-center gap-2 ${
                  selectedId === project.id
                    ? 'bg-bambu-green/20 text-bambu-green'
                    : 'hover:bg-bambu-dark-tertiary text-white'
                }`}
              >
                <div
                  class="w-3 h-3 rounded-full flex-shrink-0"
                  style:background-color={project.color || '#00ae42'}
                ></div>
                <span class="truncate">{project.name}</span>
              </button>
            {/each}{:else}<p class="text-sm text-bambu-gray text-center py-4">
              {$t('fileManager.noProjectsFound')}
            </p>{/if}{:else if archives && archives.length > 0}{#each archives as archive (archive.id)}
            <button
              onclick={() => (selectedId = archive.id)}
              class={`w-full text-left px-3 py-2 rounded transition-colors flex items-center gap-2 ${
                selectedId === archive.id
                  ? 'bg-bambu-green/20 text-bambu-green'
                  : 'hover:bg-bambu-dark-tertiary text-white'
              }`}
            >
              <FileBox class="w-4 h-4 text-bambu-gray flex-shrink-0" />
              <span class="truncate">{archive.print_name || archive.filename}</span>
            </button>
          {/each}{:else}<p class="text-sm text-bambu-gray text-center py-4">
            {$t('fileManager.noArchivesFound')}
          </p>{/if}
      </div>
    </div>

    <div class="p-4 border-t border-bambu-dark-tertiary flex justify-between">
      {#if isLinked}<Button variant="danger" onclick={handleUnlink} disabled={isLoading}>
          <Unlink class="w-4 h-4 mr-2" />
          {$t('fileManager.unlink')}
        </Button>{/if}
      <div class={`flex gap-2 ${!isLinked ? 'ml-auto' : ''}`}>
        <Button variant="secondary" onclick={onClose}>
          {$t('common.cancel')}
        </Button>
        <Button onclick={handleSave} disabled={!selectedId || isLoading}>
          {#if isLoading}<Loader2 class="w-4 h-4 animate-spin" />{:else}{$t('fileManager.link')}{/if}
        </Button>
      </div>
    </div>
  </div>
</div>
