<script lang="ts">
  import { type Snippet } from 'svelte';

  let {
    icon,
    label,
    value,
  }: {
    icon: Snippet;
    label: string;
    value: string;
  } = $props();
</script>

<div class="rounded-xl bg-bambu-dark-tertiary/25 dark:bg-black/25 px-3 py-2.5">
  <div class="mb-1 flex items-center gap-1.5 text-[0.6875rem] font-medium text-bambu-gray">
    {@render icon?.()}{label}
  </div>
  <div class="text-sm font-semibold tabular-nums text-white">{value}</div>
</div>
