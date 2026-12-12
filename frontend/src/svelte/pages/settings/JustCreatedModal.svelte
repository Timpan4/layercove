<script lang="ts">
  import { Copy, AlertTriangle } from '@lucide/svelte';
  import { type LongLivedCameraToken } from '../../../api/client';
  import { t } from '../../i18n';
  import { showToast } from '../../toast.svelte';

  interface JustCreatedModalProps {
    token: LongLivedCameraToken;
    onClose: () => void;
  }

  let { token, onClose }: JustCreatedModalProps = $props();

  const plaintext = $derived(token.token ?? '');

  const handleCopy = async () => {
    if (!plaintext) return;
    try {
      // Modern clipboard API requires a secure context (HTTPS or localhost).
      // Fall back to a hidden textarea + execCommand so users on plain HTTP
      // (LAN deployments) can still copy the token.
      if (navigator.clipboard && window.isSecureContext) {
        await navigator.clipboard.writeText(plaintext);
      } else {
        const ta = document.createElement('textarea');
        ta.value = plaintext;
        ta.style.position = 'fixed';
        ta.style.opacity = '0';
        document.body.appendChild(ta);
        try {
          ta.select();
          document.execCommand('copy');
        } finally {
          document.body.removeChild(ta);
        }
      }
      showToast($t('cameraTokens.toast.copied', 'Copied to clipboard'));
    } catch {
      showToast($t('cameraTokens.toast.copyFailed', 'Copy failed — select and copy manually'), 'error');
    }
  };
</script>

<div class="fixed inset-0 bg-black/60 flex items-center justify-center z-50 p-4">
  <div class="bg-bambu-dark-secondary rounded-lg p-6 max-w-2xl w-full border border-bambu-green/40">
    <div class="flex items-start gap-3 mb-4">
      <AlertTriangle class="w-6 h-6 text-yellow-600 dark:text-yellow-400 flex-shrink-0 mt-0.5" />
      <div>
        <h2 class="text-lg font-semibold text-white">
          {$t('cameraTokens.created.title', 'Token created — copy it now')}
        </h2>
        <p class="text-sm text-bambu-gray mt-1">
          {$t(
            'cameraTokens.created.warning',
            'This is the only time this token will be visible. After you close this dialog you can never view it again.',
          )}
        </p>
      </div>
    </div>
    <div class="flex items-center gap-2 mb-4">
      <code
        class="flex-1 px-3 py-2 bg-bambu-dark rounded-md text-bambu-green text-xs break-all font-mono select-all"
      >
        {plaintext}
      </code>
      <button
        type="button"
        onclick={handleCopy}
        class="flex items-center gap-2 px-3 py-2 bg-bambu-green text-white rounded-md hover:bg-bambu-green/90"
      >
        <Copy class="w-4 h-4" />
        {$t('cameraTokens.created.copy', 'Copy')}
      </button>
    </div>
    <div class="flex justify-end">
      <button
        type="button"
        onclick={onClose}
        class="px-4 py-2 bg-bambu-dark-tertiary text-white rounded-md hover:bg-bambu-dark-tertiary/80"
      >
        {$t('cameraTokens.created.dismiss', "I've saved it")}
      </button>
    </div>
  </div>
</div>
