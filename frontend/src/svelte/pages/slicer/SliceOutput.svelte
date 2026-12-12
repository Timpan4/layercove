<script lang="ts">
  import { t } from '../../i18n';
  import { Loader2 } from '@lucide/svelte';
  import { api, type SliceJobState } from '../../../api/client';
  import Button from '../../Button.svelte';
  let { result, stale = false }: { result: NonNullable<SliceJobState['result']>; stale?: boolean } = $props();
  let downloading = $state(false);
  let error = $state<string | null>(null);
  const inLibrary = $derived('library_file_id' in result);
  const download = async () => {
    downloading = true;
    error = null;
    try {
      if ('library_file_id' in result) await api.downloadLibraryFile(result.library_file_id, result.name);
      else await api.downloadArchive(result.archive_id, result.name);
    } catch (caught) {
      error = caught instanceof Error ? caught.message : $t('slicerReview.downloadError');
    } finally {
      downloading = false;
    }
  };
</script>

<section
  aria-label={$t('slicerReview.output')}
  class="flex shrink-0 flex-wrap items-center gap-3 rounded-md border border-white/10 bg-bambu-dark p-3 text-sm text-white"
>
  <div class="min-w-0 flex-1">
    <p class="font-medium">{inLibrary ? $t('slicerReview.savedLibrary') : $t('slicerReview.savedArchive')}</p>
    <p class="break-all text-bambu-gray-light">{result.name}</p>
  </div>
  <a
    href={inLibrary ? '/files' : '/archives'}
    class="rounded text-bambu-green underline focus-visible:outline focus-visible:outline-2 focus-visible:outline-bambu-green"
  >
    {inLibrary ? $t('slicerReview.openLibrary') : $t('slicerReview.openArchive')}
  </a>
  <Button variant="secondary" onclick={() => void download()} disabled={downloading}>
    {#if downloading}
      <Loader2 aria-hidden="true" class="h-4 w-4 animate-spin" />
    {/if}{$t('slicerReview.download')}
  </Button>
  {#if stale}
    <p class="w-full text-amber-300">{$t('slicerReview.stale')}</p>
  {/if}
  {#if error}
    <p role="alert" class="w-full text-red-300">{error}</p>
  {/if}
</section>
