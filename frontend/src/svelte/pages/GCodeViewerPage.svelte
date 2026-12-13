<script lang="ts">
  import { ArrowLeft } from '@lucide/svelte';
  import { t } from '../i18n';
  import { url } from '../router';

  const fromArchive = $derived($url.searchParams.has('archive'));
  const fromFiles = $derived($url.searchParams.has('library_file'));
  const backLabel = $derived(
    $t(
      fromArchive ? 'gcodeViewer.backToArchives' : fromFiles ? 'gcodeViewer.backToFiles' : 'gcodeViewer.back',
    ),
  );
  function handleBack() {
    if (history.length > 1) history.back();
    else history.pushState(null, '', fromArchive ? '/archives' : fromFiles ? '/files' : '/');
  }
</script>

<!-- A missing static viewer may route back to the SPA. Never recursively embed it. -->
{#if window !== window.top}
  <div class="p-8 text-red-400">
    GCode viewer static files not found. Check the <code>gcode_viewer/</code> directory.
  </div>
{:else}
  <div class="h-[calc(100vh-3.5rem)] flex flex-col">
    <div
      class="flex items-center gap-2 px-4 py-2 border-b border-gray-200 dark:border-gray-700 bg-white dark:bg-gray-900"
    >
      <button
        type="button"
        onclick={handleBack}
        class="inline-flex items-center gap-1.5 text-sm text-gray-700 dark:text-gray-300 hover:text-gray-900 dark:hover:text-white transition-colors"
      >
        <ArrowLeft class="w-4 h-4" />
        {backLabel}
      </button>
    </div>
    <iframe src={`/gcode-viewer/${$url.search}`} title="GCode Viewer" class="block w-full flex-1 border-none"
    ></iframe>
  </div>
{/if}
