<script lang="ts">
  import { Tag, Plus, Loader2, Pencil, Trash2, X } from '@lucide/svelte';
  import { t } from '../../i18n';
  import Button from '../../Button.svelte';
  import { dialog } from './dialog';
  import ConfirmModal from './ConfirmModal.svelte';
  import { api, type LibraryTag } from '../../../api/client';
  import { showToast } from '../../toast.svelte';
  let {
    tags,
    isLoading,
    onPickTag,
    onClose,
    onChange,
  }: {
    tags: LibraryTag[];
    isLoading: boolean;
    onPickTag: (id: number) => void;
    onClose: () => void;
    onChange: () => void;
  } = $props();
  const modalTitleId = $props.id();
  const editorTitleId = modalTitleId + '-editor';
  let editorOpen = $state(false);
  let editing = $state<LibraryTag | null>(null);
  let name = $state('');
  let deleteTarget = $state<LibraryTag | null>(null);
  let busy = $state(false);
  function openCreate() {
    editing = null;
    name = '';
    editorOpen = true;
  }
  function openEdit(tag: LibraryTag) {
    editing = tag;
    name = tag.name;
    editorOpen = true;
  }
  function closeEditor() {
    if (!busy) editorOpen = false;
  }
  async function handleSave(event: SubmitEvent) {
    event.preventDefault();
    if (busy || !name.trim()) return;
    busy = true;
    try {
      if (editing) await api.updateLibraryTag(editing.id, name.trim());
      else await api.createLibraryTag(name.trim());
      showToast($t(editing ? 'fileManager.tags.updated' : 'fileManager.tags.created'), 'success');
      editorOpen = false;
      onChange();
    } catch (err) {
      showToast(err instanceof Error ? err.message : $t('fileManager.tags.saveFailed'), 'error');
    } finally {
      busy = false;
    }
  }
  async function deleteTag() {
    if (!deleteTarget || busy) return;
    busy = true;
    try {
      await api.deleteLibraryTag(deleteTarget.id);
      deleteTarget = null;
      showToast($t('fileManager.tags.deleted'), 'success');
      onChange();
    } catch (err) {
      showToast(err instanceof Error ? err.message : $t('fileManager.tags.deleteFailed'), 'error');
    } finally {
      busy = false;
    }
  }
</script>

<div class="fixed inset-0 z-50 flex items-center justify-center">
  <div
    role="presentation"
    class="absolute inset-0 bg-black/60"
    onclick={() => {
      if (busy) return;
      onClose();
    }}
  ></div>
  <div
    class="relative w-full max-w-4xl mx-4 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-xl shadow-2xl max-h-[90vh] flex flex-col"
    role="dialog"
    aria-modal="true"
    use:dialog={{ close: onClose, busy }}
    aria-labelledby={modalTitleId}
  >
    <div class="flex items-center justify-between gap-4 px-6 py-4 border-b border-bambu-dark-tertiary">
      <div class="min-w-0 flex-1">
        <h2 id={modalTitleId} class="text-lg font-semibold text-white flex items-center gap-2">
          <Tag class="w-5 h-5 text-bambu-green" />
          {$t('fileManager.tags.title')}
        </h2>
        <p class="text-bambu-gray text-sm mt-0.5">{$t('fileManager.tags.subtitle')}</p>
      </div>
      <div class="flex items-center gap-2">
        <Button onclick={openCreate}>
          <Plus class="w-4 h-4" />
          {$t('fileManager.tags.add')}
        </Button>
        <button
          type="button"
          class="p-1.5 text-bambu-gray hover:text-white rounded"
          onclick={onClose}
          aria-label={$t('common.close')}
        >
          <X class="w-5 h-5" />
        </button>
      </div>
    </div>

    <div class="overflow-y-auto">
      {#if isLoading}<div class="flex items-center justify-center py-16 text-bambu-gray">
          <Loader2 class="w-6 h-6 animate-spin mr-2" />
          {$t('common.loading')}
        </div>{:else if tags.length === 0}<div class="py-16 text-center text-bambu-gray">
          {$t('fileManager.tags.empty')}
        </div>{:else}<table class="w-full text-sm">
          <thead>
            <tr class="border-b border-bambu-dark-tertiary text-left text-bambu-gray">
              <th class="px-4 py-3 font-medium">{$t('fileManager.tags.name')}</th>
              <th class="px-4 py-3 font-medium text-right">{$t('fileManager.tags.fileCount')}</th>
              <th class="px-4 py-3 font-medium text-right w-32">{$t('common.actions')}</th>
            </tr>
          </thead>
          <tbody>
            {#each tags as tag (tag.id)}
              <tr class="border-b border-bambu-dark-tertiary/60 hover:bg-bambu-dark-tertiary/30">
                <td class="px-4 py-3 text-white font-medium">
                  <button
                    type="button"
                    class="w-full text-left"
                    onclick={() => {
                      onPickTag(tag.id);
                      onClose();
                    }}
                  >
                    {tag.name}
                  </button>
                </td>
                <td class="px-4 py-3 text-right text-bambu-gray">{tag.file_count}</td>
                <td class="px-4 py-3 text-right">
                  <div class="flex items-center justify-end gap-1">
                    <button
                      type="button"
                      class="p-1.5 text-bambu-gray hover:text-bambu-green rounded"
                      onclick={() => openEdit(tag)}
                      title={$t('common.edit')}
                      aria-label={$t('fileManager.tags.editAria', { name: tag.name })}
                    >
                      <Pencil class="w-4 h-4" />
                    </button>
                    <button
                      type="button"
                      class="p-1.5 text-bambu-gray hover:text-red-600 dark:hover:text-red-400 rounded"
                      onclick={() => (deleteTarget = tag)}
                      title={$t('common.delete')}
                      aria-label={$t('fileManager.tags.deleteAria', { name: tag.name })}
                    >
                      <Trash2 class="w-4 h-4" />
                    </button>
                  </div>
                </td>
              </tr>
            {/each}
          </tbody>
        </table>{/if}
    </div>
  </div>

  {#if editorOpen}<div class="fixed inset-0 z-[60] flex items-center justify-center">
      <div role="presentation" class="absolute inset-0 bg-black/60" onclick={closeEditor}></div>
      <div
        class="relative w-full max-w-md mx-4 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-xl p-6 shadow-2xl"
        role="dialog"
        aria-modal="true"
        use:dialog={{ close: closeEditor, busy }}
        aria-labelledby={editorTitleId}
      >
        <h3 id={editorTitleId} class="text-lg font-semibold text-white mb-4">
          {editing ? $t('fileManager.tags.edit') : $t('fileManager.tags.add')}
        </h3>
        <form onsubmit={handleSave}>
          <label class="block text-sm font-medium text-bambu-gray mb-1" for="library-tag-name">
            {$t('fileManager.tags.name')}
          </label>
          <input
            id="library-tag-name"
            type="text"
            maxlength={64}
            class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white text-sm focus:outline-none focus:border-bambu-green mb-4"
            placeholder={$t('fileManager.tags.createPlaceholder')}
            value={name}
            oninput={(e) => (name = e.currentTarget.value)}
          />
          <div class="flex justify-end gap-2">
            <Button type="button" variant="secondary" onclick={closeEditor}>
              {$t('common.cancel')}
            </Button>
            <Button type="submit" disabled={busy || !name.trim()}>
              {#if busy}<Loader2 class="w-4 h-4 animate-spin" />{/if}
              {$t('common.save')}
            </Button>
          </div>
        </form>
      </div>
    </div>{/if}

  {#if deleteTarget}<ConfirmModal
      title={$t('fileManager.tags.confirmDelete', { name: deleteTarget.name })}
      message={deleteTarget.file_count > 0
        ? $t('fileManager.tags.confirmDeleteInUseMessage', { count: deleteTarget.file_count })
        : $t('fileManager.tags.confirmDeleteMessage')}
      confirmText={$t('common.delete')}
      variant="danger"
      isLoading={busy}
      onConfirm={deleteTag}
      onCancel={() => (deleteTarget = null)}
    />{/if}
</div>
