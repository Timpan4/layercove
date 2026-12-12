<script lang="ts">
  import { X, AlertTriangle } from '@lucide/svelte';
  import { buildApiKeyQrPayload } from '../../../utils/apiKeyQr';
  import Button from '../../Button.svelte';
  import { t } from '../../i18n';
  import QRCodeSVG from './QRCodeSVG.svelte';

  interface ApiKeyQRCodeModalProps {
    /** Raw API key string (only available in-memory right after creation). */
    apiKey: string;
    /** Base URL a client uses to reach Bambuddy. Defaults to the current origin. */
    baseUrl?: string;
    onClose: () => void;
  }

  let { apiKey, baseUrl, onClose }: ApiKeyQRCodeModalProps = $props();

  const origin = $derived(baseUrl ?? window.location.origin);

  const payload = $derived(buildApiKeyQrPayload(origin, apiKey));

  // Close on Escape key
  $effect(() => {
    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') onClose();
    };
    window.addEventListener('keydown', handleKeyDown);
    return () => window.removeEventListener('keydown', handleKeyDown);
  });
</script>

<div
  role="presentation"
  class="fixed inset-0 bg-black/70 flex items-center justify-center z-50 p-4"
  onclick={onClose}
>
  <div
    role="presentation"
    class="bg-bambu-dark-secondary rounded-xl border border-bambu-dark-tertiary w-full max-w-sm"
    onclick={(e) => e.stopPropagation()}
  >
    <!-- Header -->
    <div class="flex items-center justify-between px-6 py-4 border-b border-bambu-dark-tertiary">
      <h2 class="text-lg font-semibold text-white">{$t('settings.apiKeyQrTitle')}</h2>
      <button
        onclick={onClose}
        class="text-bambu-gray hover:text-white transition-colors"
        aria-label={$t('common.close')}
      >
        <X class="w-5 h-5" />
      </button>
    </div>

    <!-- Content -->
    <div class="p-6 flex flex-col items-center">
      <p class="text-sm text-bambu-gray mb-4 text-center">
        {$t('settings.apiKeyQrCaption')}
      </p>
      <div class="bg-white p-4 rounded-lg mb-4">
        <QRCodeSVG value={payload} size={256} />
      </div>
      <div class="flex items-start gap-2 text-xs text-amber-700 dark:text-amber-400 mb-4">
        <AlertTriangle class="w-4 h-4 flex-shrink-0 mt-0.5" />
        <span>{$t('settings.apiKeyQrWarning')}</span>
      </div>
      <Button onclick={onClose} class="w-full">
        {$t('common.close')}
      </Button>
    </div>
  </div>
</div>
