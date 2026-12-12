<script lang="ts">
  import { url, validExternalLink } from '../router';
  import { Loader2, AlertTriangle } from '@lucide/svelte';
  import { api } from '../../api/client';
  import { t } from '../i18n';
  import { theme } from '../theme.svelte';
  import { createQuery } from './inventory/query.svelte';

  const id = $derived($url.pathname.split('/')[2]);

  const linkRequest = createQuery(() => ({
    queryKey: ['external-link', id],
    queryFn: ({ queryKey }) => api.getExternalLink(Number(queryKey[1])),
    enabled: !!id,
  }));
  const { data: link, isLoading, error } = $derived(linkRequest.current);
</script>

{#if isLoading}
  <div class="flex items-center justify-center h-full">
    <Loader2 class="w-8 h-8 text-bambu-green animate-spin" />
  </div>
{:else}
  {#if error || !link || !validExternalLink(link.url)}
    <div class="flex flex-col items-center justify-center h-full gap-4 text-bambu-gray">
      <AlertTriangle class="w-12 h-12" />
      <p>{$t('common.linkNotFound')}</p>
    </div>
  {:else}
    <iframe
      src={link.url}
      class="h-full w-full border-0"
      style:color-scheme={theme.mode}
      title={link.name}
      sandbox="allow-scripts allow-same-origin allow-forms allow-popups allow-popups-to-escape-sandbox"
    ></iframe>
  {/if}
{/if}
