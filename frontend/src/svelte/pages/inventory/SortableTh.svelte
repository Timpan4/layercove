<script lang="ts">
  import { ArrowUp, ArrowDown, ArrowUpDown } from '@lucide/svelte';
  import { type Snippet } from 'svelte';
  import { type SortKey, type SortDir } from './ForecastPanelTypes';

  let {
    col,
    active,
    dir,
    onSort,
    children,
  }: {
    col: SortKey;
    active: SortKey;
    dir: SortDir;
    onSort: (k: SortKey) => void;
    children: Snippet;
  } = $props();
  const isActive = $derived(active === col);
</script>

<th
  class="px-4 py-3 text-left text-xs font-medium text-bambu-gray uppercase tracking-wide cursor-pointer select-none hover:text-white transition-colors"
  aria-sort={isActive ? (dir === 'asc' ? 'ascending' : 'descending') : undefined}
>
  <button type="button" class="inline-flex items-center uppercase" onclick={() => onSort(col)}>
    {@render children()}
    {#if isActive}{#if dir === 'asc'}<ArrowUp class="w-3 h-3 ml-1 text-bambu-green" />{:else}<ArrowDown
          class="w-3 h-3 ml-1 text-bambu-green"
        />{/if}{:else}<ArrowUpDown class="w-3 h-3 ml-1 opacity-40" />{/if}
  </button>
</th>
