<script lang="ts">
  import { Cloud, ExternalLink, Loader2, Mail } from '@lucide/svelte';
  import { type ConnectFlowProps } from './connections';
  import Button from '../../Button.svelte';
  import Card from './Card.svelte';
  import CardContent from './CardContent.svelte';
  let { onPickProvider, onPickPassword, isStarting, canManage, t }: ConnectFlowProps = $props();
  // Orca's web sign-in offers four options: Google, Apple, GitHub (all
  // OAuth, paste-flow) and email+password (direct). We mirror that surface
  // so users with a non-Google account aren't blocked.
</script>

<Card>
  <CardContent className="p-8 text-center">
    <Cloud class="w-12 h-12 text-bambu-green mx-auto mb-4" />
    <h2 class="text-xl font-bold text-white mb-2">{t('profiles.orcaCloud.connect.title')}</h2>
    <p class="text-bambu-gray mb-6 max-w-xl mx-auto">{t('profiles.orcaCloud.connect.description')}</p>
    <div class="flex flex-col gap-2 max-w-sm mx-auto">
      <Button
        onclick={onPickPassword}
        disabled={isStarting || !canManage}
        title={!canManage ? t('profiles.orcaCloud.noConnectPermission') : undefined}
      >
        <Mail class="w-4 h-4" />
        {t('profiles.orcaCloud.providers.email')}
      </Button>
      <Button
        variant="secondary"
        onclick={() => onPickProvider('google')}
        disabled={isStarting || !canManage}
        title={!canManage ? t('profiles.orcaCloud.noConnectPermission') : undefined}
      >
        {#if isStarting}
          <Loader2 class="w-4 h-4 animate-spin" />
        {:else}
          <ExternalLink class="w-4 h-4" />
        {/if}
        {t('profiles.orcaCloud.providers.google')}
      </Button>
      <Button
        variant="secondary"
        onclick={() => onPickProvider('github')}
        disabled={isStarting || !canManage}
        title={!canManage ? t('profiles.orcaCloud.noConnectPermission') : undefined}
      >
        <ExternalLink class="w-4 h-4" />
        {t('profiles.orcaCloud.providers.github')}
      </Button>
      <Button
        variant="secondary"
        onclick={() => onPickProvider('apple')}
        disabled={isStarting || !canManage}
        title={!canManage ? t('profiles.orcaCloud.noConnectPermission') : undefined}
      >
        <ExternalLink class="w-4 h-4" />
        {t('profiles.orcaCloud.providers.apple')}
      </Button>
    </div>
  </CardContent>
</Card>
