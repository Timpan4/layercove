<script lang="ts">
  import { containFocus } from './focus';
  import { onMount, type Snippet } from 'svelte';

  let {
    label,
    children,
    close,
    class: classes = '',
  }: {
    label: string;
    children: Snippet;
    close: () => void;
    class?: string;
  } = $props();
  let panel = $state<HTMLDivElement>();

  onMount(() => {
    if (!panel) return;
    return containFocus(panel, close);
  });
</script>

<div
  class="fixed inset-0 bg-black/70 flex items-center justify-center z-[100] p-4"
  role="presentation"
  onclick={(event) => {
    if (event.target === event.currentTarget) close();
  }}
>
  <div
    bind:this={panel}
    role="dialog"
    aria-modal="true"
    aria-label={label}
    tabindex="-1"
    class={[
      !classes.split(/\s+/).some(token => token.startsWith('max-w-')) && 'max-w-md',
      'w-full bg-bambu-dark-secondary rounded-xl border border-bambu-dark-tertiary card-shadow max-h-full overflow-auto',
      classes,
    ]}
  >
    {@render children()}
  </div>
</div>
