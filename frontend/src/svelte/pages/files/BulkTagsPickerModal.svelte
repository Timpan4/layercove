<script lang="ts">
  import { Tag, Loader2, Plus, X } from '@lucide/svelte';
  import { t } from '../../i18n';
  import Button from '../../Button.svelte';
  import { dialog } from './dialog';
  import { api, type LibraryTag } from '../../../api/client';
  import { showToast } from '../../toast.svelte';
  let {
    fileIds,
    tags,
    isLoading,
    onClose,
    onChange,
  }: {
    fileIds: number[];
    tags: LibraryTag[];
    isLoading: boolean;
    onClose: () => void;
    onChange: () => void;
  } = $props();
  const titleId = $props.id();
  let action = $state<'add' | 'remove'>('add');
  let selected = $state.raw(new Set<number>());
  let filter = $state('');
  let newTagName = $state('');
  let busy = $state(false);
  let creating = $state(false);
  const filteredTags = $derived(
    tags.filter((tag) => tag.name.toLowerCase().includes(filter.trim().toLowerCase())),
  );
  const createDisabled = $derived(
    !newTagName.trim() ||
      creating ||
      busy ||
      tags.some((tag) => tag.name.toLowerCase() === newTagName.trim().toLowerCase()),
  );
  function toggleTag(id: number) {
    const next = new Set(selected);
    if (next.has(id)) next.delete(id);
    else next.add(id);
    selected = next;
  }
  async function createTag() {
    if (createDisabled) return;
    creating = true;
    try {
      const tag = await api.createLibraryTag(newTagName.trim());
      selected = new Set(selected).add(tag.id);
      newTagName = '';
      onChange();
    } catch (err) {
      showToast(err instanceof Error ? err.message : $t('fileManager.tags.saveFailed'), 'error');
    } finally {
      creating = false;
    }
  }
  async function apply() {
    if (busy || !selected.size) return;
    busy = true;
    const mode = action;
    try {
      const result = await api.bulkAssignLibraryTags(fileIds, Array.from(selected), mode);
      showToast(
        mode === 'add'
          ? $t('fileManager.tags.applyAddSuccess', {
              count: result.associations_added,
              files: result.files_updated,
            })
          : $t('fileManager.tags.applyRemoveSuccess', {
              count: result.associations_removed,
              files: result.files_updated,
            }),
        'success',
      );
      onChange();
      onClose();
    } catch (err) {
      showToast(err instanceof Error ? err.message : $t('fileManager.tags.applyFailed'), 'error');
    } finally {
      busy = false;
    }
  }
</script>

<div class="fixed inset-0 z-[60] flex items-center justify-center">
  <div role="presentation" class="absolute inset-0 bg-black/60" onclick={() => !busy && onClose()}></div>
  <div
    class="relative w-full max-w-md mx-4 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-xl shadow-2xl max-h-[90vh] flex flex-col"
    role="dialog"
    use:dialog={{ close: onClose, busy }}
    tabindex={-1}
    aria-modal="true"
    aria-labelledby={titleId}
  >
    <div class="flex items-center justify-between gap-4 px-5 py-4 border-b border-bambu-dark-tertiary">
      <h3 id={titleId} class="text-base font-semibold text-white flex items-center gap-2">
        <Tag class="w-4 h-4 text-bambu-green" />
        {$t('fileManager.tags.bulkTitle', { count: fileIds.length })}
      </h3>
      <button
        type="button"
        class="p-1.5 text-bambu-gray hover:text-white rounded"
        disabled={busy}
        onclick={onClose}
        aria-label={$t('common.close')}
      >
        <X class="w-5 h-5" />
      </button>
    </div>

    <div class="px-5 py-3 border-b border-bambu-dark-tertiary flex gap-4 text-sm">
      <label class="flex items-center gap-2 cursor-pointer">
        <input
          type="radio"
          name="bulk-action"
          checked={action === 'add'}
          onchange={() => (action = 'add')}
          class="accent-bambu-green"
        />
        <span class="text-white">{$t('fileManager.tags.actionAdd')}</span>
      </label>
      <label class="flex items-center gap-2 cursor-pointer">
        <input
          type="radio"
          name="bulk-action"
          checked={action === 'remove'}
          onchange={() => (action = 'remove')}
          class="accent-bambu-green"
        />
        <span class="text-white">{$t('fileManager.tags.actionRemove')}</span>
      </label>
    </div>

    <div class="px-5 py-3 border-b border-bambu-dark-tertiary">
      <input
        type="text"
        value={filter}
        oninput={(e) => (filter = e.currentTarget.value)}
        placeholder={$t('fileManager.tags.searchPlaceholder')}
        class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded text-sm text-white placeholder-bambu-gray focus:outline-none focus:border-bambu-green"
      />
    </div>

    <div class="overflow-y-auto flex-1 min-h-[8rem] max-h-[24rem]">
      {#if isLoading}<div class="flex items-center justify-center py-12 text-bambu-gray">
          <Loader2 class="w-5 h-5 animate-spin mr-2" />
          {$t('common.loading')}
        </div>{:else if filteredTags.length === 0}<div class="py-12 text-center text-bambu-gray text-sm">
          {tags.length === 0 ? $t('fileManager.tags.empty') : $t('fileManager.tags.noMatches')}
        </div>{:else}<ul class="divide-y divide-bambu-dark-tertiary/40">
          {#each filteredTags as tg (tg.id)}
            <li>
              <label class="flex items-center gap-3 px-5 py-2 hover:bg-bambu-dark-tertiary/30 cursor-pointer">
                <input
                  type="checkbox"
                  checked={selected.has(tg.id)}
                  onchange={() => toggleTag(tg.id)}
                  class="accent-bambu-green"
                />
                <span class="text-sm text-white truncate flex-1">{tg.name}</span>
                <span class="text-xs text-bambu-gray">{tg.file_count}</span>
              </label>
            </li>
          {/each}
        </ul>{/if}
    </div>

    {#if action === 'add'}<div class="px-5 py-3 border-t border-bambu-dark-tertiary flex gap-2">
        <input
          type="text"
          value={newTagName}
          oninput={(e) => (newTagName = e.currentTarget.value)}
          placeholder={$t('fileManager.tags.createPlaceholder')}
          maxlength={64}
          class="flex-1 px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded text-sm text-white placeholder-bambu-gray focus:outline-none focus:border-bambu-green"
          onkeydown={(e) => {
            if (e.key === 'Enter' && !createDisabled) {
              e.preventDefault();
              createTag();
            }
          }}
        />
        <Button type="button" variant="secondary" onclick={() => createTag()} disabled={createDisabled}>
          {#if creating}<Loader2 class="w-4 h-4 animate-spin" />{:else}<Plus class="w-4 h-4" />{/if}
          {$t('fileManager.tags.createButton')}
        </Button>
      </div>{/if}

    <div class="px-5 py-4 border-t border-bambu-dark-tertiary flex justify-end gap-2">
      <Button type="button" variant="secondary" onclick={onClose} disabled={busy}>
        {$t('common.cancel')}
      </Button>
      <Button
        type="button"
        onclick={() => apply()}
        disabled={selected.size === 0 || busy || fileIds.length === 0}
      >
        {#if busy}<Loader2 class="w-4 h-4 animate-spin" />{/if}
        {action === 'add' ? $t('fileManager.tags.applyAdd') : $t('fileManager.tags.applyRemove')}
      </Button>
    </div>
  </div>
</div>
