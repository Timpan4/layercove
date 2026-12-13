<script lang="ts">
  import { getContext, type Snippet } from 'svelte';

  let {
    children,
    className = '',
    dense,
  }: { children: Snippet; className?: string; dense?: boolean } = $props();
  const compact = getContext<boolean>('settings-dense');
</script>

<div
  class={[(dense ?? compact) ? 'px-4 py-2.5' : 'px-6 py-4', 'border-b border-bambu-dark-tertiary', className]}
>
  {@render children()}
</div>
