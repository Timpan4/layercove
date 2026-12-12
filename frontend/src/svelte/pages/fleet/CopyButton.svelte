<script lang="ts">
  import { onDestroy } from 'svelte';
  import { Copy, Check } from '@lucide/svelte';
  import { t } from '../../i18n';

  let {
    value,
  }: {
    value: string;
  } = $props();
  let copied = $state.raw(false);
  let timer: ReturnType<typeof setTimeout> | undefined;
  let disposed = false;
  onDestroy(() => {
    disposed = true;
    clearTimeout(timer);
  });
  const handleCopy = async () => {
    try {
      if (navigator.clipboard && window.isSecureContext) {
        await navigator.clipboard.writeText(value);
      } else {
        const ta = document.createElement('textarea');
        ta.value = value;
        ta.style.position = 'fixed';
        ta.style.opacity = '0';
        document.body.appendChild(ta);
        try {
          ta.select();
          const ok = document.execCommand('copy');
          if (!ok) return;
        } finally {
          document.body.removeChild(ta);
        }
      }
      if (disposed) return;
      clearTimeout(timer);
      copied = true;
      timer = setTimeout(() => (copied = false), 2000);
    } catch {}
  };
</script>

<button
  onclick={handleCopy}
  class="ml-2 p-1 rounded hover:bg-bambu-dark-tertiary text-bambu-gray hover:text-white transition-colors"
  title={copied ? $t('printers.copied') : $t('printers.copyToClipboard')}
>
  {#if copied}<Check class="w-3.5 h-3.5 text-bambu-green" />{:else}<Copy class="w-3.5 h-3.5" />{/if}
</button>
