<script lang="ts">
  import { X, Tag, Loader2, Plus } from '@lucide/svelte';
  import { api } from '../../../api/client';
  import { t } from '../../i18n';
  import { showToast } from '../../toast.svelte';
  import { queryClient, createMutation } from '../fleet/queries.svelte';
  import Button from '../../Button.svelte';
  import Dialog from './Dialog.svelte';
  interface BatchTagModalProps {
    selectedIds: number[];
    existingTags: string[];
    onClose: () => void;
  }
  let { selectedIds, existingTags, onClose }: BatchTagModalProps = $props();
  let newTag = $state('');
  let selectedTags = $state<Set<string>>(new Set());
  let mode = $state<'add' | 'remove'>('add');

  const batchTagMutation = createMutation({
    mutationFn: async () => {
      const tagsArray = Array.from(selectedTags);
      let successCount = 0;

      // Process sequentially to avoid SQLite database locks
      for (const id of selectedIds) {
        try {
          const archive = await api.getArchive(id);
          const currentTags = archive.tags
            ? archive.tags
                .split(',')
                .map((t) => t.trim())
                .filter(Boolean)
            : [];

          let newTags: string[];
          if (mode === 'add') {
            // Add tags that aren't already present
            newTags = [...new Set([...currentTags, ...tagsArray])];
          } else {
            // Remove selected tags
            newTags = currentTags.filter((t) => !selectedTags.has(t));
          }

          await api.updateArchive(id, { tags: newTags.join(', ') });
          successCount++;
        } catch (err) {
          console.error(`Failed to update archive ${id}:`, err);
          throw new Error(`Failed on archive ${id}: ${err instanceof Error ? err.message : 'Unknown error'}`);
        }
      }
      return { count: successCount, mode, tags: tagsArray };
    },
    onSettled: () => {
      void queryClient.invalidateQueries({ queryKey: ['archives'] });
      void queryClient.invalidateQueries({ queryKey: ['tags'] });
    },
    onSuccess: ({ count, mode, tags }) => {
      showToast(
        `${mode === 'add' ? 'Added' : 'Removed'} ${tags.length} tag${tags.length !== 1 ? 's' : ''} ${mode === 'add' ? 'to' : 'from'} ${count} archive${count !== 1 ? 's' : ''}`,
      );
      onClose();
    },
    onError: (error: Error) => {
      showToast(error.message || 'Failed to update tags', 'error');
    },
  });

  const toggleTag = (tag: string) => {
    const next = new Set(selectedTags);
    if (!next.delete(tag)) next.add(tag);
    selectedTags = next;
  };

  const addNewTag = () => {
    if (newTag.trim() && !selectedTags.has(newTag.trim())) {
      selectedTags = new Set([...selectedTags, newTag.trim()]);
      newTag = '';
    }
  };

  const handleKeyDown = (e: KeyboardEvent) => {
    if (e.key === 'Enter') {
      e.preventDefault();
      addNewTag();
    }
  };
</script>

<Dialog label={mode === 'add' ? 'Add Tags' : 'Remove Tags'} {onClose}>
  <div
    class="bg-bambu-dark-secondary rounded-xl border border-bambu-dark-tertiary card-shadow w-full max-w-md max-h-full overflow-y-auto"
  >
    <div class="p-0">
      <!-- Header -->
      <div class="flex items-center justify-between p-4 border-b border-bambu-dark-tertiary">
        <div class="flex items-center gap-2">
          <Tag class="w-5 h-5 text-bambu-green" />
          <h2 class="text-xl font-semibold text-white">{mode === 'add' ? 'Add Tags' : 'Remove Tags'}</h2>
        </div>
        <button
          aria-label={$t('common.close')}
          onclick={onClose}
          class="text-bambu-gray hover:text-white transition-colors"
        >
          <X class="w-5 h-5" />
        </button>
      </div>
      <!-- Content -->
      <div class="p-4 space-y-4">
        <p class="text-sm text-bambu-gray">
          {mode === 'add' ? 'Add' : 'Remove'} tags for {selectedIds.length} selected archive{selectedIds.length !==
          1
            ? 's'
            : ''}
        </p>
        <!-- Mode toggle -->
        <div class="flex gap-2">
          <Button size="sm" variant={mode === 'add' ? 'primary' : 'secondary'} onclick={() => (mode = 'add')}>
            Add Tags
          </Button>
          <Button
            size="sm"
            variant={mode === 'remove' ? 'primary' : 'secondary'}
            onclick={() => (mode = 'remove')}
          >
            Remove Tags
          </Button>
        </div>
        <!-- New tag input (only for add mode) -->
        {#if mode === 'add'}
          <div class="flex gap-2">
            <input
              type="text"
              placeholder="Enter new tag..."
              class="flex-1 px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white text-sm focus:border-bambu-green focus:outline-none"
              value={newTag}
              oninput={(e) => (newTag = e.currentTarget.value)}
              onkeydown={handleKeyDown}
            />
            <Button size="sm" variant="secondary" onclick={addNewTag} disabled={!newTag.trim()}>
              <Plus class="w-4 h-4" />
            </Button>
          </div>
        {/if}
        <!-- Existing tags -->
        {#if existingTags.length > 0}
          <div>
            <p class="text-xs text-bambu-gray mb-2">Existing tags:</p>
            <div class="flex flex-wrap gap-2">
              {#each existingTags as tag (tag)}
                <button
                  onclick={() => toggleTag(tag)}
                  class={`px-2 py-1 rounded text-sm transition-colors ${
                    selectedTags.has(tag)
                      ? 'bg-bambu-green text-white'
                      : 'bg-bambu-dark-tertiary text-bambu-gray-light hover:bg-bambu-dark'
                  }`}
                >
                  {tag}
                </button>
              {/each}
            </div>
          </div>
        {/if}
        <!-- Selected tags preview -->
        {#if selectedTags.size > 0}
          <div>
            <p class="text-xs text-bambu-gray mb-2">Tags to {mode === 'add' ? 'add' : 'remove'}:</p>
            <div class="flex flex-wrap gap-2">
              {#each Array.from(selectedTags) as tag (tag)}
                <span
                  class={`px-2 py-1 rounded text-sm flex items-center gap-1 ${
                    mode === 'add'
                      ? 'bg-green-100 dark:bg-green-500/20 text-green-700 dark:text-green-400'
                      : 'bg-red-100 dark:bg-red-500/20 text-red-700 dark:text-red-400'
                  }`}
                >
                  {tag}
                  <button onclick={() => toggleTag(tag)} class="hover:opacity-70">
                    <X class="w-3 h-3" />
                  </button>
                </span>
              {/each}
            </div>
          </div>
        {/if}
      </div>
      <!-- Footer -->
      <div class="flex gap-3 p-4 border-t border-bambu-dark-tertiary">
        <Button variant="secondary" onclick={onClose} class="flex-1">Cancel</Button>
        <Button
          onclick={() => batchTagMutation.mutate()}
          disabled={selectedTags.size === 0 || batchTagMutation.isPending}
          class="flex-1"
        >
          {#if batchTagMutation.isPending}
            <Loader2 class="w-4 h-4 animate-spin" />
            Processing...
          {:else}
            <Tag class="w-4 h-4" />
            {mode === 'add' ? 'Add Tags' : 'Remove Tags'}
          {/if}
        </Button>
      </div>
    </div>
  </div>
</Dialog>
