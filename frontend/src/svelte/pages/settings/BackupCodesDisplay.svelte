<script lang="ts">
  import { copyTextToClipboard } from '../../../utils/clipboard';
  import { Copy } from '@lucide/svelte';
  import Button from '../../Button.svelte';
  import { t } from '../../i18n';

  let { codes, onDone }: { codes: string[]; onDone: () => void } = $props();

  let copied = $state(false);

  let failed = $state(false);
  async function handleCopy() {
    copied = await copyTextToClipboard(codes.join('\n'));
    failed = !copied;
    if (copied) setTimeout(() => (copied = false), 2000);
  }
</script>

<div class="space-y-4">
  {#if failed}<p role="alert">{$t('cameraTokens.toast.copyFailed', 'Copy failed. Select and copy manually.')}</p>{/if}
  <div
    class="bg-amber-50 dark:bg-amber-500/10 border border-amber-300 dark:border-amber-500/30 rounded-lg p-4"
  >
    <p class="text-amber-700 dark:text-amber-400 text-sm font-medium">
      {$t('settings.twoFa.backupCodesWarning')}
    </p>
  </div>
  <div class="grid grid-cols-2 gap-2">
    {#each codes as code, index (index)}
      <code
        class="bg-bambu-dark-secondary rounded px-3 py-2 text-center font-mono text-sm text-white tracking-widest"
      >
        {code}
      </code>
    {/each}
  </div>
  <div class="flex gap-3">
    <Button variant="secondary" size="sm" onclick={handleCopy} class="flex items-center gap-2">
      <Copy class="w-4 h-4" />
      {copied ? $t('common.copied') : $t('common.copy')}
    </Button>
    <Button variant="primary" size="sm" onclick={onDone} class="flex-1">
      {$t('settings.twoFa.savedCodes')}
    </Button>
  </div>
</div>
