<script lang="ts">
  import { Loader2, FolderSymlink } from '@lucide/svelte';
  import { t } from '../../i18n';
  import Button from '../../Button.svelte';
  import { dialog } from './dialog';

  import type { ExternalFolderCreate } from '../../../api/client';
  const uid = $props.id();
  interface ExternalFolderModalProps {
    onClose: () => void;
    onSave: (data: ExternalFolderCreate) => void;
    isLoading: boolean;
  }

  let { onClose, onSave, isLoading }: ExternalFolderModalProps = $props();
  let name = $state('');
  let path = $state('');
  let readonly = $state(true);
  let showHidden = $state(false);

  const handleSubmit = (e: SubmitEvent) => {
    e.preventDefault();
    onSave({
      name: name.trim(),
      external_path: path.trim(),
      readonly,
      show_hidden: showHidden,
    });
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
  <div class="bg-bambu-dark-secondary rounded-lg w-full max-w-md border border-bambu-dark-tertiary">
    <div class="p-4 border-b border-bambu-dark-tertiary">
      <h2 id={uid} class="text-lg font-semibold text-white flex items-center gap-2">
        <FolderSymlink class="w-5 h-5 text-bambu-green" />
        {$t('fileManager.linkExternalFolder')}
      </h2>
      <p class="text-sm text-bambu-gray mt-1">{$t('fileManager.linkExternalFolderDescription')}</p>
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
          placeholder={$t('fileManager.externalFolderNamePlaceholder')}
          required
        />
      </div>
      <div>
        <label for={uid + '-path'} class="block text-sm font-medium text-white mb-1">
          {$t('fileManager.externalPath')}
        </label>
        <input
          type="text"
          id={uid + '-path'}
          value={path}
          oninput={(e) => (path = e.currentTarget.value)}
          class="w-full bg-bambu-dark border border-bambu-dark-tertiary rounded px-3 py-2 text-white placeholder-bambu-gray focus:outline-none focus:border-bambu-green font-mono text-sm"
          placeholder="/mnt/nas/3d-prints"
          required
        />
        <p class="text-xs text-bambu-gray mt-1">{$t('fileManager.externalPathHelp')}</p>
      </div>
      <div class="space-y-2">
        <label class="flex items-center gap-2 cursor-pointer">
          <input
            type="checkbox"
            checked={readonly}
            onchange={(e) => (readonly = e.currentTarget.checked)}
            class="rounded border-bambu-dark-tertiary bg-bambu-dark text-bambu-green focus:ring-bambu-green"
          />
          <span class="text-sm text-white">{$t('fileManager.readOnly')}</span>
          <span class="text-xs text-bambu-gray">({$t('fileManager.readOnlyHelp')})</span>
        </label>
        <label class="flex items-center gap-2 cursor-pointer">
          <input
            type="checkbox"
            checked={showHidden}
            onchange={(e) => (showHidden = e.currentTarget.checked)}
            class="rounded border-bambu-dark-tertiary bg-bambu-dark text-bambu-green focus:ring-bambu-green"
          />
          <span class="text-sm text-white">{$t('fileManager.showHiddenFiles')}</span>
        </label>
      </div>
      <div class="flex justify-end gap-2 pt-2">
        <Button type="button" variant="secondary" onclick={onClose}>
          {$t('common.cancel')}
        </Button>
        <Button type="submit" disabled={!name.trim() || !path.trim() || isLoading}>
          {#if isLoading}<Loader2 class="w-4 h-4 animate-spin" />{:else}{$t('fileManager.linkFolder')}{/if}
        </Button>
      </div>
    </form>
  </div>
</div>
