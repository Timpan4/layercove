<script lang="ts">
  import { Box } from '@lucide/svelte';
  import { withMediaToken } from '../../../api/client';
  import { currentMediaToken } from './live.svelte';
  import { t } from '../../i18n';
  import { auth } from '../../auth.svelte';
  import { untrack } from 'svelte';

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
  let loaded = $state.raw(false);
  let error = $state.raw(false);
  let showOverlay = $state.raw(false);
  const cacheBustedUrl = $derived.by(() => {
    if (!url) return null;
    const sep = url.includes('?') ? '&' : '?';
    return `${url}${sep}v=${encodeURIComponent(printName || Date.now().toString())}`;
  });
  const imageUrl = $derived(
    !authLoading && (!authEnabled || mediaToken) && cacheBustedUrl ? withMediaToken(cacheBustedUrl) : null,
  );
  $effect(() => {
    void [imageUrl];
    return untrack(() => {
      loaded = false;
      error = false;
    });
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
    <img
      src={imageUrl}
      alt={$t('printers.printPreview')}
      class={`w-full h-full object-cover ${loaded ? 'block' : 'hidden'}`}
      onload={() => (loaded = true)}
      onerror={() => (error = true)}
    />
    {#if !loaded}<Box class="w-8 h-8 text-bambu-gray" />{/if}
  {:else}<Box class="w-8 h-8 text-bambu-gray" />{/if}
</button>

{#if showOverlay && imageUrl}<div
    role="dialog"
    aria-modal="true"
    tabindex="-1"
    onkeydown={(event) => {
      if (event.key === 'Escape') showOverlay = false;
    }}
    {@attach (el) => {
      el.focus();
    }}
    class="fixed inset-0 bg-black/80 flex items-center justify-center z-50 p-8"
    onclick={() => (showOverlay = false)}
  >
    <div class="relative max-w-2xl max-h-full">
      <img
        src={imageUrl}
        alt={$t('printers.printPreview')}
        class="max-w-full max-h-[80vh] rounded-lg shadow-2xl"
      />
      {#if printName}<p class="text-white text-center mt-4 text-lg">{printName}</p>{/if}
    </div>
  </div>{/if}
