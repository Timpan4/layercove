<script lang="ts">
  import { t } from '../../i18n';
  import { type SlicerFooterProps } from './footer';
  let { status, plateName, objectCount, engine, shortcutHint }: SlicerFooterProps = $props();
</script>

<footer
  class="flex h-8 shrink-0 items-center gap-4 rounded-md border border-white/10 bg-[#292a2e] px-3 text-[10px] text-bambu-gray-light"
>
  {#if status}
    <span class="text-bambu-green">{status}</span>
  {/if} <span>{plateName}</span>
  {#if objectCount !== null}
    <span>{$t('slicerFooter.objectCount', { count: objectCount })}</span>
  {/if}
  {#if engine}
    <span title={engine.hash}>{engine.label}</span>
  {/if}
  {#if shortcutHint}
    <span class="ml-auto">{shortcutHint}</span>
  {/if}
</footer>
