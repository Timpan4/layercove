<script lang="ts">
  import { t } from '../../i18n';
  import { Printer as PrinterIcon } from '@lucide/svelte';

  let {
    isLoading,
  }: {
    isLoading: boolean;
  } = $props();
</script>

<div class="lc-glass rounded-[1.375rem] border border-white/10 px-6 py-16 text-center text-bambu-gray">
  <PrinterIcon class="mx-auto mb-3 h-8 w-8 opacity-50" />
  {isLoading ? $t('common.loading') : $t('printers.noSearchResults')}
</div>
