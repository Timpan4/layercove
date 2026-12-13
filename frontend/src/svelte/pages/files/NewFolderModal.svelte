<script lang="ts">
  import { Loader2 } from '@lucide/svelte';
  import { t } from '../../i18n';
  import Button from '../../Button.svelte';
  import { dialog } from './dialog';

  import type { LibraryFolderCreate } from '../../../api/client';
  const uid = $props.id();
  interface NewFolderModalProps {
    parentId: number | null;
    onClose: () => void;
    onSave: (data: LibraryFolderCreate) => void;
    isLoading: boolean;
  }

  let { parentId, onClose, onSave, isLoading }: NewFolderModalProps = $props();
  let name = $state('');

  const handleSubmit = (e: SubmitEvent) => {
    e.preventDefault();
    onSave({ name: name.trim(), parent_id: parentId });
  };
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
      <h2 id={uid} class="text-lg font-semibold text-white">{$t('fileManager.newFolder')}</h2>
    </div>
    <form onsubmit={handleSubmit} class="p-4 space-y-4">
      <div>
        <label for={uid + '-name'} class="block text-sm font-medium text-white mb-1">
          {$t('fileManager.folderName')}
        </label>
        <input
          type="text"
          id={uid + '-name'}
          value={name}
          oninput={(e) => (name = e.currentTarget.value)}
          class="w-full bg-bambu-dark border border-bambu-dark-tertiary rounded px-3 py-2 text-white placeholder-bambu-gray focus:outline-none focus:border-bambu-green"
          placeholder={$t('fileManager.folderNamePlaceholder')}
          required
        />
      </div>
      <div class="flex justify-end gap-2 pt-2">
        <Button type="button" variant="secondary" onclick={onClose}>
          {$t('common.cancel')}
        </Button>
        <Button type="submit" disabled={!name.trim() || isLoading}>
          {#if isLoading}<Loader2 class="w-4 h-4 animate-spin" />{:else}{$t('common.create')}{/if}
        </Button>
      </div>
    </form>
  </div>
</div>
