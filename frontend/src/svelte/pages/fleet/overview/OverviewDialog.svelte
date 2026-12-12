<script lang="ts">
  import { onMount, type Snippet } from 'svelte';
  import { X } from '@lucide/svelte';
  import { t } from '../../../i18n';
  let { title, close, wide = false, children }: {
    title: string; close: () => void; wide?: boolean; children: Snippet
  } = $props();
  let dialog = $state<HTMLDialogElement>();
  onMount(() => {
    const node = dialog;
    node?.showModal();
    return () => node?.close();
  });
</script>

<dialog bind:this={dialog} class="po-dialog" class:po-wide={wide} aria-label={title} oncancel={close}
  onpointerdown={e => { if (e.target === dialog) close(); }}>
  <div>
    <header><h2>{title}</h2><button class="po-icon" aria-label={$t('common.close')} onclick={close}><X /></button></header>
    {@render children()}
  </div>
</dialog>
