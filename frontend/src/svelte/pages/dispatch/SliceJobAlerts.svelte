<script lang="ts">
  import { AlertTriangle } from '@lucide/svelte';
  import { t } from '../../i18n';
  import { sliceAlerts } from './sliceJobTracker.svelte';
  import { modal } from './modal';

  const alert = $derived(sliceAlerts[0]);
  function dismiss() {
    sliceAlerts.shift();
  }
</script>

{#if alert}
  {#key alert}
    <dialog use:modal aria-labelledby="slice-alert-title" onclose={dismiss}
      class="m-auto w-full max-w-md rounded-lg border border-bambu-dark-tertiary bg-bambu-dark-secondary p-6 text-white backdrop:bg-black/50">
      <div class="flex items-start gap-4">
        <div class="p-2 rounded-full bg-bambu-dark {alert.warning ? 'text-yellow-600 dark:text-yellow-400' : 'text-red-600 dark:text-red-400'}">
          <AlertTriangle class="w-6 h-6" />
        </div>
        <div class="flex-1 min-w-0">
          <h3 id="slice-alert-title" class="text-lg font-semibold mb-1">{$t(alert.warning ? 'slice.embeddedSettingsTitle' : 'slice.failedTitle')}</h3>
          <p class="text-xs text-bambu-gray mb-2 truncate">{alert.name}</p>
          <p class="text-bambu-gray text-sm whitespace-pre-line break-words">{alert.detail}</p>
        </div>
      </div>
      <form method="dialog" class="mt-6">
        <button class="w-full rounded-lg bg-bambu-green px-4 py-2 text-white">{$t('common.close')}</button>
      </form>
    </dialog>
  {/key}
{/if}
