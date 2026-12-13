<script lang="ts">
  import type { HTMLAttributes } from 'svelte/elements';
  let {
    children,
    class: classes,
    dense,
    ...rest
  }: HTMLAttributes<HTMLDivElement> & { dense?: boolean } = $props();
</script>

<div class={[dense ? 'p-4' : 'p-6', classes]} {...rest}>
  {@render children?.()}
</div>
