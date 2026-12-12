<script lang="ts">
  import { X, Loader2 } from '@lucide/svelte';
  import { api } from '../../../api/client';
  import { createQuery } from '../inventory/query.svelte';
  import { type OrcaPresetDetailModalProps } from './orcaProfiles';
  let { setting, onClose, t }: OrcaPresetDetailModalProps = $props();
  const detailQuery = createQuery(() => ({
    queryKey: ['orcaCloudProfileDetail', setting.setting_id],
    queryFn: () => api.orcaCloudGetProfile(setting.setting_id),
    retry: false,
  }));
  const { data: detail, isLoading, error } = $derived(detailQuery.current);
</script>

<svelte:window
  onkeydown={(e) => {
    if (e.key === 'Escape') onClose();
  }}
/>

<div
  class="fixed inset-0 bg-black/60 z-50 flex items-center justify-center p-4"
  role="dialog"
  tabindex="-1"
  aria-modal="true"
  aria-label={setting.name}
  onpointerdown={(e) => {
    if (e.target === e.currentTarget) onClose();
  }}
>
  <div
    class="bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg shadow-2xl max-w-4xl w-full max-h-[90vh] flex flex-col"
  >
    <div class="flex items-center justify-between p-4 border-b border-bambu-dark-tertiary">
      <div>
        <h2 class="text-lg font-bold text-white">{setting.name}</h2>
        <p class="text-xs text-bambu-gray mt-0.5">{setting.type}</p>
      </div>
      <button onclick={onClose} class="text-bambu-gray hover:text-white p-1"> <X class="w-5 h-5" /> </button>
    </div>
    <div class="flex-1 overflow-y-auto p-4">
      {#if isLoading}
        <div class="flex items-center justify-center py-16">
          <Loader2 class="w-8 h-8 text-bambu-green animate-spin" />
        </div>
      {:else}
        {#if error}
          <p class="text-center text-bambu-gray py-16">{(error as Error).message}</p>
        {:else}
          {#if detail}<pre
              class="text-xs font-mono text-bambu-gray bg-bambu-dark p-3 rounded overflow-x-auto whitespace-pre"> {JSON.stringify(
                detail.setting,
                null,
                2,
              )} </pre>
          {:else}
            <p class="text-center text-bambu-gray py-16">{t('profiles.cloudView.noPresetsFound')}</p>
          {/if}
        {/if}
      {/if}
    </div>
  </div>
</div>
