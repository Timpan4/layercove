<script lang="ts">
  import { Copy } from '@lucide/svelte';
  import { copyTextToClipboard } from '../../../utils/clipboard';
  import { t } from '../../i18n';
  import { showToast } from '../../toast.svelte';

  let { label, command }: { label: string; command: string } = $props();

  const copy = async () => {
    const copied = await copyTextToClipboard(command);
    showToast(copied ? $t('common.copied') : $t('networkSites.copyFailed'), copied ? 'success' : 'error');
  };
</script>

<div class="space-y-1">
  <p class="text-xs font-medium text-bambu-gray">{label}</p>
  <div class="flex items-start gap-2 rounded-lg bg-bambu-dark p-2">
    <code class="min-w-0 flex-1 whitespace-pre-wrap break-all text-xs text-white">{command}</code>
    <button
      type="button"
      onclick={copy}
      class="shrink-0 rounded p-1 text-bambu-gray hover:text-white"
      aria-label={$t('common.copy')}
    >
      <Copy class="h-4 w-4" />
    </button>
  </div>
</div>
