<script lang="ts">
  import type { HTMLAttributes } from 'svelte/elements';
  let {
    children,
    className = '',
    ...rest
  }: HTMLAttributes<HTMLDivElement> & { className?: string } = $props();
</script>

<div
  class="bg-bambu-dark-secondary rounded-xl border border-bambu-dark-tertiary card-shadow {className}"
  {...rest}
>
  {@render children?.()}
</div>
