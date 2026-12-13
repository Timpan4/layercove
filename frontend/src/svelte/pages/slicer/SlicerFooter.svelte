<script lang="ts">
  import { t } from '../../i18n';
  import { type SlicerFooterProps } from './footer';
  let { status, plateName, objectCount, engine, shortcutHint }: SlicerFooterProps = $props();
</script>

<footer
  class="flex h-8 shrink-0 items-center justify-between gap-4 border-t border-white/10 px-4 text-xs text-bambu-gray-light"
>
  {#if status}
    <span class="text-bambu-green">{status}</span>
  {/if} <span class="min-w-0 truncate">{plateName}</span>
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
