<script lang="ts">
  import { Package } from '@lucide/svelte';
  import { focusInput } from './dialog';
  import Modal from '../../Modal.svelte';
  import Button from '../../Button.svelte';
  import { untrack } from 'svelte';

  interface GroupBatchModalProps {
    itemCount: number;
    defaultName: string;
    isSaving: boolean;
    onSave: (name: string) => void;
    onClose: () => void;
    t: (key: string, options?: Record<string, unknown>) => string;
  }
  let { itemCount, defaultName, isSaving, onSave, onClose, t }: GroupBatchModalProps = $props();
  let name = $state(untrack(() => defaultName));
</script>

<Modal label={t('queue.batch.groupAsBatch')} close={onClose} class="p-6">
  <h3 class="text-lg font-semibold text-white mb-2 flex items-center gap-2">
    <Package class="w-5 h-5 text-cyan-700 dark:text-cyan-300" />
    {t('queue.batch.groupAsBatch')}
  </h3>
  <p class="text-sm text-bambu-gray mb-4">{t('queue.batch.groupAsBatchDescription', { count: itemCount })}</p>
  <label for="queue-group-name" class="block text-sm font-medium text-white mb-2">
    {t('queue.batch.nameLabel')}
  </label>
  <input
    id="queue-group-name"
    type="text"
    use:focusInput
    value={name}
    oninput={(e) => (name = e.currentTarget.value)}
    placeholder={t('queue.batch.namePlaceholder')}
    maxlength={120}
    class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none mb-5"
  />
  <div class="flex justify-end gap-2">
    <Button variant="ghost" size="sm" onclick={onClose} disabled={isSaving}>{t('common.cancel')}</Button>
    <Button
      variant="primary"
      size="sm"
      onclick={() => {
        const trimmed = name.trim();
        if (trimmed) onSave(trimmed);
      }}
      disabled={isSaving || !name.trim()}
    >
      {isSaving ? t('common.saving') : t('queue.batch.create')}
    </Button>
  </div>
</Modal>
