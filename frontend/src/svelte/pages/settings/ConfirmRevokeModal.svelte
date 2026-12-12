<script lang="ts">
  import Modal from '../../Modal.svelte';
  import { AlertTriangle } from '@lucide/svelte';
  import { type LongLivedCameraToken } from '../../../api/client';
  import { t } from '../../i18n';

  interface ConfirmRevokeModalProps {
    token: LongLivedCameraToken;
    onConfirm: () => void;
    onCancel: () => void;
  }

  let { token, onConfirm, onCancel }: ConfirmRevokeModalProps = $props();
</script>

<Modal label={$t('cameraTokens.confirmRevoke.title', 'Revoke this token?')} close={onCancel} class="p-6">
    <div class="flex items-start gap-3 mb-4">
      <AlertTriangle class="w-6 h-6 text-red-600 dark:text-red-400 flex-shrink-0 mt-0.5" />
      <div>
        <h2 class="text-lg font-semibold text-white">
          {$t('cameraTokens.confirmRevoke.title', 'Revoke this token?')}
        </h2>
        <p class="text-sm text-bambu-gray mt-1">
          {$t(
            'cameraTokens.confirmRevoke.body',
            'Any device using "{{name}}" will lose access immediately. This cannot be undone.',
            { name: token.name },
          )}
        </p>
      </div>
    </div>
    <div class="flex justify-end gap-2">
      <button
        type="button"
        onclick={onCancel}
        class="px-4 py-2 bg-bambu-dark-tertiary text-white rounded-md hover:bg-bambu-dark-tertiary/80"
      >
        {$t('cameraTokens.confirmRevoke.cancel', 'Cancel')}
      </button>
      <button
        type="button"
        onclick={onConfirm}
        class="px-4 py-2 bg-red-500 text-white rounded-md hover:bg-red-600"
      >
        {$t('cameraTokens.confirmRevoke.confirm', 'Revoke')}
      </button>
    </div>
</Modal>
