<script lang="ts">
  import { getContext, type Snippet } from 'svelte';

  let {
    children,
    className = '',
    dense,
  }: { children: Snippet; className?: string; dense?: boolean } = $props();
  const compact = getContext<boolean>('settings-dense');
</script>

<div class={[(dense ?? compact) ? 'p-4' : 'p-6', className]}>
  {@render children()}
</div>
