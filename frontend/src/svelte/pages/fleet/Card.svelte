<script lang="ts">
  import type { HTMLAttributes } from 'svelte/elements';
  let { children, class: classes, ...rest }: HTMLAttributes<HTMLDivElement> = $props();
</script>

<div
  class={['bg-bambu-dark-secondary rounded-xl border border-bambu-dark-tertiary card-shadow', classes]}
  {...rest}
>
  {@render children?.()}
</div>
