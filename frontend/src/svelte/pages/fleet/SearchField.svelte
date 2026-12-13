<script lang="ts">
  import { Search } from '@lucide/svelte';

  let {
    value,
    onChange,
    className = '',
  }: {
    value: string;
    onChange: (value: string) => void;
    className?: string;
  } = $props();
</script>

<label class={`relative block ${className}`}>
  <span class="sr-only">Search printers</span>
  <Search class="pointer-events-none absolute left-3 top-1/2 h-4 w-4 -translate-y-1/2 text-bambu-gray" />
  <input
    type="search"
    {value}
    oninput={(event) => onChange(event.currentTarget.value)}
    placeholder="Search printers"
    class="h-10 w-full rounded-xl border border-white/10 bg-bambu-dark-tertiary/25 dark:bg-black/25 pl-9 pr-3 text-sm text-white outline-none transition placeholder:text-bambu-gray/70 focus:border-bambu-green/70 focus:ring-2 focus:ring-bambu-green/15"
  />
</label>
