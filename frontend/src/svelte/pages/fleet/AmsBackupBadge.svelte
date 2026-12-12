<script lang="ts">
  import { Repeat } from '@lucide/svelte';
  import { type AmsBackupBadgeProps } from './PrintersPageData';
  import { t } from '../../i18n';

  let { state, onClick }: AmsBackupBadgeProps = $props();
  const known = $derived(state !== null);
  const { className, title } = $derived.by(() => {
    let className =
      'flex items-center justify-center w-[18px] h-[18px] rounded text-[10px] transition-colors ';
    let title: string;
    if (state === true) {
      className += known
        ? 'bg-blue-100 dark:bg-blue-500/20 text-blue-700 dark:text-blue-400 hover:bg-blue-500/30 cursor-pointer'
        : 'bg-blue-100 dark:bg-blue-500/20 text-blue-700 dark:text-blue-400 cursor-default';
      title = $t('printers.amsBackup.titleOn');
    } else if (state === false) {
      className += known
        ? 'bg-bambu-dark text-bambu-gray hover:text-white hover:bg-bambu-dark/80 cursor-pointer'
        : 'bg-bambu-dark text-bambu-gray cursor-default';
      title = $t('printers.amsBackup.titleOff');
    } else {
      className += 'bg-bambu-dark text-bambu-gray/50 cursor-default';
      title = $t('printers.amsBackup.titleUnknown');
    }
    return { className, title };
  });
</script>

<button
  type="button"
  disabled={!known}
  onclick={() => known && onClick()}
  class={className}
  {title}
  aria-label={title}
>
  {#if known}<Repeat class="w-3 h-3" />{:else}<span>?</span>{/if}
</button>
