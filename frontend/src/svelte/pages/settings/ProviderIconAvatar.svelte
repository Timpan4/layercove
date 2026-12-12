<script lang="ts">
  import { Globe } from '@lucide/svelte';
  import { api } from '../../../api/client';
  import { type OIDCProvider } from '../../../api/client';

  let { provider }: { provider: OIDCProvider } = $props();

  let iconFailed = $state(false);

  const showIcon = $derived(provider.has_icon && !iconFailed);
</script>

{#if showIcon}
  <img
    src={api.oidcProviderIconUrl(provider.id)}
    alt={provider.name}
    class="w-8 h-8 rounded object-contain"
    onerror={() => (iconFailed = true)}
  />
{:else}
  <div class="w-8 h-8 rounded-full bg-bambu-dark-tertiary flex items-center justify-center">
    <Globe class="w-4 h-4 text-bambu-gray" />
  </div>
{/if}
