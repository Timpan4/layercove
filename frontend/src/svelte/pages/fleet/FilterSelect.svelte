<script lang="ts">
  import { ChevronRight } from '@lucide/svelte';
  import { type Snippet } from 'svelte';

  let {
    label,
    value,
    onChange,
    children,
  }: {
    label: string;
    value: string;
    onChange: (value: string) => void;
    children: Snippet;
  } = $props();
</script>

<label class="relative">
  <span class="sr-only">{label}</span>
  <select
    {value}
    onchange={(event) => onChange(event.currentTarget.value)}
    class="h-10 appearance-none rounded-xl border border-white/10 bg-bambu-dark-tertiary/25 dark:bg-black/25 py-0 pl-3 pr-8 text-sm font-medium text-white outline-none transition focus:border-bambu-green/70 focus:ring-2 focus:ring-bambu-green/15"
  >
    {@render children?.()}
  </select>
  <ChevronRight
    class="pointer-events-none absolute right-2.5 top-1/2 h-3.5 w-3.5 -translate-y-1/2 rotate-90 text-bambu-gray"
  />
</label>
