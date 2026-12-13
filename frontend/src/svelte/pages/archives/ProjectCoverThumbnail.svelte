<script lang="ts">
  import { api } from '../../../api/client';
  import { auth } from '../../auth.svelte';
  import { currentMediaToken } from '../fleet/live.svelte';
  let { projectId, altText }: { projectId: number; altText: string } = $props();
  const src = $derived(
    auth.authEnabled && !currentMediaToken() ? undefined : api.getProjectCoverImageUrl(projectId),
  );
  let hovered = $state(false);
  let pos = $state<{ left: number; top: number } | null>(null);

  const handleEnter = (event: MouseEvent & { currentTarget: HTMLDivElement }) => {
    const rect = event.currentTarget.getBoundingClientRect();
    // Anchor the 384px preview just to the right of the thumbnail (8px gap).
    // Clamp ``top`` so the preview never overflows the viewport vertically;
    // similar story for ``left`` if the card is near the right edge — flip
    // to the LEFT side of the thumbnail in that case.
    const PREVIEW = 384;
    const GAP = 8;
    const vw = window.innerWidth;
    const vh = window.innerHeight;
    let left = rect.right + GAP;
    if (left + PREVIEW > vw - 8) {
      left = rect.left - PREVIEW - GAP;
    }
    let top = rect.top;
    if (top + PREVIEW > vh - 8) {
      top = vh - PREVIEW - 8;
    }
    if (top < 8) top = 8;
    pos = { left: Math.max(8, left), top };
    hovered = true;
  };

  const handleLeave = () => (hovered = false);
</script>

<div
  class="relative z-[1] flex-shrink-0"
  onmouseenter={handleEnter}
  onmouseleave={handleLeave}
  role="presentation"
>
  <div class="w-10 h-10 rounded-lg overflow-hidden bg-bambu-dark border border-bambu-dark-tertiary">
    <img {src} alt={altText} class="w-full h-full object-cover" loading="lazy" />
  </div>
  {#if hovered && pos}
    <div
      class="fixed z-[100] w-96 max-w-[calc(100vw-16px)] h-96 rounded-lg overflow-hidden border border-bambu-dark-tertiary shadow-2xl bg-bambu-dark pointer-events-none"
      style:left={pos.left + 'px'}
      style:top={pos.top + 'px'}
      aria-hidden="true"
    >
      <img {src} alt="" class="w-full h-full object-contain" />
    </div>
  {/if}
</div>
