<script lang="ts">
  import { Box } from '@lucide/svelte';
  import { withMediaToken } from '../../../api/client';
  import { currentMediaToken } from './live.svelte';
  import { t } from '../../i18n';
  import { auth } from '../../auth.svelte';
  import Modal from '../../Modal.svelte';

  let {
    url,
    printName,
    className = 'w-20 h-20',
    radiusClass = 'rounded-lg',
  }: {
    url: string | null;
    printName?: string;
    className?: string;
    radiusClass?: string;
  } = $props();
  const authEnabled = $derived(auth.authEnabled);
  const authLoading = $derived(auth.loading);
  const mediaToken = $derived(currentMediaToken());
  const cacheBustedUrl = $derived.by(() => {
    if (!url) return null;
    const sep = url.includes('?') ? '&' : '?';
    return `${url}${sep}v=${encodeURIComponent(printName || Date.now().toString())}`;
  });
  const imageUrl = $derived(
    !authLoading && (!authEnabled || mediaToken) && cacheBustedUrl ? withMediaToken(cacheBustedUrl) : null,
  );
  let loaded = $state.raw(false);
  let error = $state.raw(false);
  let showOverlay = $state.raw(false);
  $effect.pre(() => {
    void imageUrl;
    loaded = false;
    error = false;
    showOverlay = false;
  });
</script>

<button
  type="button"
  disabled={!imageUrl || !loaded}
  aria-label={$t('printers.printPreview')}
  class={`${className} flex-shrink-0 ${radiusClass} overflow-hidden bg-bambu-dark-tertiary flex items-center justify-center ${imageUrl && loaded ? 'cursor-pointer' : ''}`}
  onclick={() => imageUrl && loaded && (showOverlay = true)}
>
  {#if imageUrl && !error}
    {#key imageUrl}
    <img
      src={imageUrl}
      alt={$t('printers.printPreview')}
      class={`w-full h-full object-cover ${loaded ? 'block' : 'hidden'}`}
      onload={(event) => { if (event.currentTarget.isConnected) loaded = true; }}
      onerror={(event) => { if (event.currentTarget.isConnected) error = true; }}
    />
    {/key}
    {#if !loaded}<Box class="w-8 h-8 text-bambu-gray" />{/if}
  {:else}<Box class="w-8 h-8 text-bambu-gray" />{/if}
</button>

{#if showOverlay && imageUrl}
  <Modal label={$t('printers.printPreview')} close={() => (showOverlay = false)} class="max-w-2xl p-4">
    <button class="block ml-auto mb-2 text-white" onclick={() => (showOverlay = false)}>
      {$t('common.close')}
    </button>
    <button class="block mx-auto" onclick={() => (showOverlay = false)}>
      <img
        src={imageUrl}
        alt={$t('printers.printPreview')}
        class="max-w-full max-h-[80vh] rounded-lg shadow-2xl"
      />
    </button>
      {#if printName}<p class="text-white text-center mt-4 text-lg">{printName}</p>{/if}
  </Modal>
{/if}
