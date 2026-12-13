<script lang="ts">
  import { Loader2 } from '@lucide/svelte';
  import { t } from '../../i18n';
  import Button from '../../Button.svelte';
  import { dialog } from './dialog';
  import { untrack } from 'svelte';

  const uid = $props.id();
  interface RenameModalProps {
    type: 'file' | 'folder';
    currentName: string;
    onClose: () => void;
    onSave: (newName: string) => void;
    isLoading: boolean;
  }

  let { type, currentName, onClose, onSave, isLoading }: RenameModalProps = $props();
  const INVALID_FILENAME_CHARS = '<>:"/\\|?*';
  function findInvalidFilenameChar(name: string): string | null {
    for (const ch of name) {
      if (INVALID_FILENAME_CHARS.includes(ch)) return ch;
      if (ch.charCodeAt(0) < 0x20) return ch;
    }
    return null;
  }
  // For files, separate the extension so users can only edit the base name
  // Handle compound extensions like .gcode.3mf
  const fileExtension = $derived(
    type === 'file' ? (currentName.match(/(\.gcode\.3mf|\.3mf|\.gcode)$/i)?.[1] ?? '') : '',
  );
  const baseName = $derived(
    type === 'file' && fileExtension ? currentName.slice(0, -fileExtension.length) : currentName,
  );
  let name = $state(untrack(() => baseName));

  const invalidChar = $derived(type === 'file' ? findInvalidFilenameChar(name) : null);
  const filenameError = $derived(
    invalidChar ? $t('fileManager.invalidFilenameChar', { char: invalidChar }) : null,
  );

  const handleSubmit = (e: SubmitEvent) => {
    e.preventDefault();
    if (filenameError) return;
    const fullName = type === 'file' ? name.trim() + fileExtension : name.trim();
    if (name.trim() && fullName !== currentName) {
      onSave(fullName);
    }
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
      <h2 id={uid} class="text-lg font-semibold text-white">
        {type === 'file' ? $t('fileManager.renameFile') : $t('fileManager.renameFolder')}
      </h2>
    </div>
    <form onsubmit={handleSubmit} class="p-4 space-y-4">
      <div>
        <label for={uid + '-name'} class="block text-sm font-medium text-white mb-1">
          {$t('common.name')}
        </label>
        <div
          class={`flex items-center bg-bambu-dark border rounded focus-within:border-bambu-green ${filenameError ? 'border-red-500' : 'border-bambu-dark-tertiary'}`}
        >
          <input
            type="text"
            id={uid + '-name'}
            value={name}
            oninput={(e) => (name = e.currentTarget.value)}
            class="flex-1 bg-transparent px-3 py-2 text-white placeholder-bambu-gray focus:outline-none min-w-0"
            required
          />
          {#if fileExtension}<span class="pr-3 text-bambu-gray text-sm select-none whitespace-nowrap">
              {fileExtension}
            </span>{/if}
        </div>
        {#if filenameError}<p class="mt-1 text-xs text-red-700 dark:text-red-400">{filenameError}</p>{/if}
      </div>
      <div class="flex justify-end gap-2 pt-2">
        <Button type="button" variant="secondary" onclick={onClose}>
          {$t('common.cancel')}
        </Button>
        <Button
          type="submit"
          disabled={!name.trim() || name.trim() === baseName || !!filenameError || isLoading}
        >
          {#if isLoading}<Loader2 class="w-4 h-4 animate-spin" />{:else}{$t('common.rename')}{/if}
        </Button>
      </div>
    </form>
  </div>
</div>
