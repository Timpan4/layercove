<script lang="ts">
  import { Trash2, Search, X, Pencil, Tag, Loader2, AlertTriangle, Check } from '@lucide/svelte';
  import { api } from '../../../api/client';
  import { t } from '../../i18n';
  import { showToast } from '../../toast.svelte';
  import { queryClient, createQuery, createMutation } from '../fleet/queries.svelte';
  import Button from '../../Button.svelte';
  import Dialog from './Dialog.svelte';
  import type { TagInfo } from '../../../api/client';

  let { onClose }: { onClose: () => void } = $props();

  let search = $state('');
  let editingTag = $state<string | null>(null);
  let editValue = $state('');
  let deleteConfirm = $state<string | null>(null);
  let sortBy = $state<'count' | 'name'>('count');

  const tagsQuery = createQuery(() => ({
    queryKey: ['tags'],
    queryFn: api.getTags,
  }));
  const tags = $derived(tagsQuery.data);
  const isLoading = $derived(tagsQuery.current.isLoading);

  const renameMutation = createMutation({
    mutationFn: ({ oldName, newName }: { oldName: string; newName: string }) =>
      api.renameTag(oldName, newName),
    onSuccess: (data, { oldName, newName }) => {
      queryClient.invalidateQueries({ queryKey: ['tags'] });
      queryClient.invalidateQueries({ queryKey: ['archives'] });
      showToast(
        `Renamed "${oldName}" to "${newName}" in ${data.affected} archive${data.affected !== 1 ? 's' : ''}`,
      );
      editingTag = null;
    },
    onError: (error: Error) => {
      showToast(error.message || 'Failed to rename tag', 'error');
    },
  });

  const deleteMutation = createMutation({
    mutationFn: (name: string) => api.deleteTag(name),
    onSuccess: (data, name) => {
      queryClient.invalidateQueries({ queryKey: ['tags'] });
      queryClient.invalidateQueries({ queryKey: ['archives'] });
      showToast(`Deleted "${name}" from ${data.affected} archive${data.affected !== 1 ? 's' : ''}`);
      deleteConfirm = null;
    },
    onError: (error: Error) => {
      showToast(error.message || 'Failed to delete tag', 'error');
    },
  });

  const startEdit = (tag: TagInfo) => {
    editingTag = tag.name;
    editValue = tag.name;
    deleteConfirm = null;
  };

  const cancelEdit = () => {
    editingTag = null;
    editValue = '';
  };

  const submitEdit = () => {
    if (!editingTag || !editValue.trim()) return;
    const newName = editValue.trim();
    if (newName === editingTag) {
      cancelEdit();
      return;
    }
    renameMutation.mutate({ oldName: editingTag, newName });
  };

  const handleEditKeyDown = (e: KeyboardEvent) => {
    if (e.key === 'Enter') {
      e.preventDefault();
      submitEdit();
    } else if (e.key === 'Escape') {
      e.preventDefault();
      cancelEdit();
    }
  };

  const confirmDelete = (name: string) => {
    deleteConfirm = name;
    editingTag = null;
  };

  const executeDelete = () => {
    if (deleteConfirm) {
      deleteMutation.mutate(deleteConfirm);
    }
  };
  const filteredTags = $derived(
    tags
      ?.filter((t) => t.name.toLowerCase().includes(search.toLowerCase()))
      .sort((a, b) => {
        if (sortBy === 'count') {
          return b.count - a.count || a.name.localeCompare(b.name);
        }
        return a.name.localeCompare(b.name);
      }),
  );
  const totalUsage = $derived(tags?.reduce((sum, t) => sum + t.count, 0) || 0);
  function close() {
    if (editingTag) cancelEdit();
    else if (deleteConfirm) deleteConfirm = null;
    else onClose();
  }
</script>

<Dialog label={'Manage Tags'} onClose={close}>
  <div
    class="bg-bambu-dark-secondary rounded-xl border border-bambu-dark-tertiary card-shadow w-full max-w-lg max-h-[80vh] flex flex-col"
  >
    <div class="p-0 flex flex-col min-h-0">
      <!-- Header -->
      <div class="flex items-center justify-between p-4 border-b border-bambu-dark-tertiary flex-shrink-0">
        <div class="flex items-center gap-2">
          <Tag class="w-5 h-5 text-bambu-green" />
          <h2 class="text-xl font-semibold text-white">Manage Tags</h2>
        </div>
        <button
          aria-label={$t('common.close')}
          onclick={onClose}
          class="text-bambu-gray hover:text-white transition-colors"
        >
          <X class="w-5 h-5" />
        </button>
      </div>
      <!-- Search and sort -->
      <div class="p-4 border-b border-bambu-dark-tertiary flex-shrink-0">
        <div class="flex gap-2">
          <div class="relative flex-1">
            <Search class="absolute left-3 top-1/2 -translate-y-1/2 w-4 h-4 text-bambu-gray" />
            <input
              type="text"
              placeholder="Search tags..."
              class="w-full pl-9 pr-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white text-sm focus:border-bambu-green focus:outline-none"
              value={search}
              oninput={(e) => (search = e.currentTarget.value)}
            />
          </div>
          <select
            class="px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white text-sm focus:border-bambu-green focus:outline-none"
            value={sortBy}
            onchange={(e) => (sortBy = e.currentTarget.value as 'count' | 'name')}
          >
            <option value="count">Sort by Count</option>
            <option value="name">Sort by Name</option>
          </select>
        </div>
        {#if tags}
          <p class="text-xs text-bambu-gray mt-2">
            {tags.length} tag{tags.length !== 1 ? 's' : ''} across {totalUsage} usage{totalUsage !== 1
              ? 's'
              : ''}
          </p>
        {/if}
      </div>
      <!-- Tags list -->
      <div class="flex-1 overflow-y-auto min-h-0 p-4">
        {#if isLoading}
          <div class="flex items-center justify-center py-8">
            <Loader2 class="w-6 h-6 animate-spin text-bambu-gray" />
          </div>
        {:else}
          {#if !filteredTags?.length}
            <div class="text-center py-8 text-bambu-gray">
              {search ? 'No tags match your search' : 'No tags found'}
            </div>
          {:else}
            <div class="space-y-2">
              {#each filteredTags as tag (tag.name)}
                <div
                  class="flex items-center gap-2 p-2 rounded-lg bg-bambu-dark hover:bg-bambu-dark-tertiary transition-colors group"
                >
                  {#if editingTag === tag.name}
                    <div class="flex-1 flex items-center gap-2">
                      <input
                        type="text"
                        class="flex-1 px-2 py-1 bg-bambu-dark-tertiary border border-bambu-green rounded text-white text-sm focus:outline-none"
                        value={editValue}
                        oninput={(e) => (editValue = e.currentTarget.value)}
                        onkeydown={handleEditKeyDown}
                      />
                      <Button
                        size="sm"
                        variant="primary"
                        onclick={submitEdit}
                        disabled={!editValue.trim() || renameMutation.isPending}
                        class="p-1.5"
                      >
                        {#if renameMutation.isPending}
                          <Loader2 class="w-4 h-4 animate-spin" />
                        {:else}
                          <Check class="w-4 h-4" />
                        {/if}
                      </Button>
                      <Button size="sm" variant="ghost" onclick={cancelEdit} class="p-1.5">
                        <X class="w-4 h-4" />
                      </Button>
                    </div>
                  {:else}
                    {#if deleteConfirm === tag.name}
                      <div class="flex-1 flex items-center gap-2">
                        <AlertTriangle class="w-4 h-4 text-yellow-600 dark:text-yellow-400 flex-shrink-0" />
                        <span class="text-sm text-bambu-gray-light flex-1">
                          Delete "{tag.name}" from {tag.count} archive{tag.count !== 1 ? 's' : ''}?
                        </span>
                        <Button
                          size="sm"
                          variant="danger"
                          onclick={executeDelete}
                          disabled={deleteMutation.isPending}
                          class="p-1.5"
                        >
                          {#if deleteMutation.isPending}
                            <Loader2 class="w-4 h-4 animate-spin" />
                          {:else}
                            <Trash2 class="w-4 h-4" />
                          {/if}
                        </Button>
                        <Button
                          size="sm"
                          variant="ghost"
                          onclick={() => (deleteConfirm = null)}
                          class="p-1.5"
                        >
                          <X class="w-4 h-4" />
                        </Button>
                      </div>
                    {:else}
                      <Tag class="w-4 h-4 text-bambu-gray flex-shrink-0" />
                      <span class="text-white flex-1 truncate">{tag.name}</span>
                      <span class="px-2 py-0.5 rounded-full bg-bambu-dark-tertiary text-bambu-gray text-xs">
                        {tag.count}
                      </span>
                      <div
                        class="flex items-center gap-1 opacity-0 group-hover:opacity-100 transition-opacity"
                      >
                        <button
                          onclick={() => startEdit(tag)}
                          class="p-1.5 rounded hover:bg-bambu-dark text-bambu-gray hover:text-white transition-colors"
                          title="Rename tag"
                        >
                          <Pencil class="w-4 h-4" />
                        </button>
                        <button
                          onclick={() => confirmDelete(tag.name)}
                          class="p-1.5 rounded hover:bg-bambu-dark text-bambu-gray hover:text-red-700 dark:hover:text-red-400 transition-colors"
                          title="Delete tag"
                        >
                          <Trash2 class="w-4 h-4" />
                        </button>
                      </div>
                    {/if}
                  {/if}
                </div>
              {/each}
            </div>
          {/if}
        {/if}
      </div>
      <!-- Footer -->
      <div class="flex gap-3 p-4 border-t border-bambu-dark-tertiary flex-shrink-0">
        <Button variant="secondary" onclick={onClose} class="flex-1">Close</Button>
      </div>
    </div>
  </div>
</Dialog>
