<script lang="ts">
  import { Globe } from '@lucide/svelte';
  import { api } from '../../../api/client';
  import { type OIDCProvider } from '../../../api/client';

  let { provider, revision = 0 }: { provider: OIDCProvider; revision?: number } = $props();

  let failedUrl = $state<string>();
  const iconUrl = $derived(`${api.oidcProviderIconUrl(provider.id)}?v=${revision}`);
  const showIcon = $derived(provider.has_icon && failedUrl !== iconUrl);
</script>

{#if showIcon}
  <img
    src={iconUrl}
    alt={provider.name}
    class="w-8 h-8 rounded object-contain"
    onerror={() => (failedUrl = iconUrl)}
  />
{:else}
  <div class="w-8 h-8 rounded-full bg-bambu-dark-tertiary flex items-center justify-center">
    <Globe class="w-4 h-4 text-bambu-gray" />
  </div>
{/if}
