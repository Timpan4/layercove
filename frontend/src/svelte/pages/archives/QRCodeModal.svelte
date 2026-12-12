<script lang="ts">
  import { Download, X } from '@lucide/svelte';
  import { api } from '../../../api/client';
  import { t } from '../../i18n';
  import { auth } from '../../auth.svelte';
  import { currentMediaToken } from '../fleet/live.svelte';
  import Button from '../../Button.svelte';
  import Dialog from './Dialog.svelte';
  interface QRCodeModalProps {
    archiveId: number;
    archiveName: string;
    onClose: () => void;
    returnFocusTo?: HTMLElement | null;
  }
  let { archiveId, archiveName, onClose, returnFocusTo }: QRCodeModalProps = $props();
  const qrCodeUrl = $derived(
    auth.authEnabled && !currentMediaToken() ? undefined : api.getArchiveQRCodeUrl(archiveId, 300),
  );
  const handleDownload = () => {
    if (!qrCodeUrl) return;
    const link = document.createElement('a');
    link.href = qrCodeUrl;
    link.download = `${archiveName}_qrcode.png`;
    link.click();
  };
</script>

<Dialog label="QR Code" {onClose} {returnFocusTo}>
  <div class="bg-bambu-dark-secondary rounded-xl border border-bambu-dark-tertiary w-full max-w-sm">
    <div class="flex items-center justify-between px-6 py-4 border-b border-bambu-dark-tertiary">
      <h2 class="text-lg font-semibold text-white">QR Code</h2>
      <button
        onclick={onClose}
        aria-label={$t('common.close')}
        class="text-bambu-gray hover:text-white transition-colors"
      >
        <X class="w-5 h-5" />
      </button>
    </div>
    <!-- Content -->
    <div class="p-6 flex flex-col items-center">
      <p class="text-sm text-bambu-gray mb-4 text-center truncate max-w-full">{archiveName}</p>
      <div class="bg-white p-4 rounded-lg mb-4"><img src={qrCodeUrl} alt="QR Code" class="w-64 h-64" /></div>
      <p class="text-xs text-bambu-gray mb-4 text-center">Scan to open this archive</p>
      <Button onclick={handleDownload} class="w-full">
        <Download class="w-4 h-4" />
        Download QR Code
      </Button>
    </div>
  </div>
</Dialog>
