<script lang="ts">
  import { t } from '../../i18n';
  import { type Props } from './bedStatus';
  let { profileName, revisionId, loading, failed, issue, parentIssue, onRetry }: Props = $props();
</script>

{#if !profileName}
  <p role="status" class="p-5 text-sm text-bambu-gray-light">{$t('slicerBed.selectPrinter')}</p>
{:else}
  {#if loading}
    <p role="status" class="p-5 text-sm text-bambu-gray-light">{$t('slicerBed.loading')}</p>
  {:else}
    <div role="alert" class="space-y-2 p-5 text-sm text-bambu-gray-light">
      <p>{$t(failed ? 'slicerBed.loadFailed' : 'slicerBed.unavailable', { profile: profileName })}</p>
      {#if revisionId === undefined}
        <p>{$t('slicerBed.missingRevision')}</p>
      {:else}
        {#if !failed && parentIssue}
          <p>{$t(`slicerBed.parentIssues.${parentIssue}`)}</p>
        {:else}
          {#if !failed && issue}
            <p>{$t(`slicerBed.${issue}`)}</p>
          {/if}
        {/if}
      {/if}
      {#if revisionId !== undefined}
        <p class="text-xs">{$t('slicerBed.revision', { revision: revisionId })}</p>
      {/if}
      {#if revisionId !== undefined}
        <button
          type="button"
          onclick={onRetry}
          class="rounded border border-white/20 px-3 py-2 text-white hover:bg-white/10"
        >
          {$t('slicerBed.retry')}
        </button>
      {/if}
    </div>
  {/if}
{/if}
