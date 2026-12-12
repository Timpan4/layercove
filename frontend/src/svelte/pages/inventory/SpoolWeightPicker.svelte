<script lang="ts">
  import { Scale } from '@lucide/svelte';
  import { untrack, onMount } from 'svelte';
  import { t as translations } from '../../i18n';

  let {
    catalog,
    value,
    onChange,
    catalogId,
    onCatalogIdChange,
  }: {
    catalog: { id: number; name: string; weight: number }[];
    value: number;
    onChange: (weight: number) => void;
    catalogId: number | null;
    onCatalogIdChange: (id: number | null) => void;
  } = $props();
  const t = $derived($translations);
  let isOpen = $state.raw(false);
  let search = $state.raw('');
  let dropdownRef = $state.raw<HTMLDivElement | null>(null);

  onMount(() => {
    const handleClick = (e: MouseEvent) => {
      if (dropdownRef && !dropdownRef.contains(e.target as Node)) {
        isOpen = false;
      }
    };
    document.addEventListener('mousedown', handleClick);
    return () => document.removeEventListener('mousedown', handleClick);
  });
  // When value changes, auto-select if there's only one matching entry or keep selection if it still matches
  $effect(() => {
    void value;
    void catalog;
    void catalogId;
    void onCatalogIdChange;
    return untrack(() => {
      // If no catalog loaded yet, skip matching logic
      if (catalog.length === 0) {
        return;
      }

      const matches = catalog.filter((e) => e.weight === value);

      // If currently selected entry still matches the weight, keep it selected
      if (catalogId) {
        const selected = catalog.find((e) => e.id === catalogId);
        if (selected && selected.weight === value) {
          return; // Keep current selection
        }
      }

      // If exactly one match, auto-select it
      if (matches.length === 1) {
        onCatalogIdChange(matches[0].id);
      } else if (matches.length === 0) {
        // No matches, clear selection to prevent stale catalog ID
        if (catalogId !== null) {
          onCatalogIdChange(null);
        }
      }
      // If multiple matches, don't auto-select - let user choose
    });
  });
  const filtered = $derived.by(() => {
    if (!search) return catalog;
    const s = search.toLowerCase();
    return catalog.filter((e) => e.name.toLowerCase().includes(s) || e.weight.toString().includes(s));
  });
  // Find all entries matching the current weight
  const matchingEntries = $derived.by(() => {
    return catalog.filter((e) => e.weight === value);
  });
  // Display value: show catalog name if selected by ID, otherwise show first match
  const displayValue = $derived.by(() => {
    if (isOpen) return search;

    // If a catalog ID is explicitly selected, use that
    if (catalogId) {
      const entry = catalog.find((e) => e.id === catalogId);
      if (entry) return entry.name;
    }

    // Otherwise, show the first matching entry as a suggestion
    if (matchingEntries.length > 0) {
      return matchingEntries[0].name;
    }

    // Leave empty if there are no matches
    return '';
  });
</script>

<div>
  <label for="spool-core-weight" class="block text-sm font-medium text-bambu-gray mb-1">
    <span class="flex items-center gap-2">
      <Scale class="w-3.5 h-3.5 text-bambu-gray" />
      {t('inventory.coreWeight')}
    </span>
  </label>
  <div class="flex gap-2 items-center">
    <div class="flex-1 min-w-0 relative" bind:this={dropdownRef}>
      <input
        aria-label={t('inventory.searchSpoolWeight')}
        type="text"
        class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white text-sm placeholder:text-bambu-gray/50 focus:outline-none focus:border-bambu-green"
        placeholder={t('inventory.searchSpoolWeight')}
        value={displayValue}
        onfocus={() => {
          isOpen = true;
          search = '';
        }}
        oninput={(e) => {
          search = e.currentTarget.value;
          isOpen = true;
        }}
      />
      {#if isOpen}<div
          class="absolute z-50 w-full mt-1 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg shadow-lg max-h-64 overflow-y-auto"
        >
          {#if filtered.length === 0}<div class="px-3 py-2 text-sm text-bambu-gray">
              {t('inventory.noResults')}
            </div>{:else}{#each filtered as entry (entry.id)}
              <button
                type="button"
                class={`w-full px-3 py-2 text-left text-sm hover:bg-bambu-dark-tertiary flex justify-between items-center ${
                  (catalogId ? entry.id === catalogId : entry.weight === value)
                    ? 'bg-bambu-green/10 text-bambu-green'
                    : 'text-white'
                }`}
                onclick={() => {
                  onCatalogIdChange(entry.id);
                  onChange(entry.weight);
                  isOpen = false;
                  search = '';
                }}
              >
                <span class="truncate">{entry.name}</span>
                <span class="font-mono text-xs text-bambu-gray ml-2 shrink-0">{entry.weight}g</span>
              </button>
            {/each}{/if}
        </div>{/if}
    </div>
    <div class="flex items-center gap-1 shrink-0">
      <input
        id="spool-core-weight"
        type="number"
        class="w-16 px-2 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white text-sm text-center font-mono focus:outline-none focus:border-bambu-green"
        {value}
        min={0}
        max={2000}
        oninput={(e) => {
          const val = parseInt(e.currentTarget.value);
          if (!isNaN(val) && val >= 0) onChange(val);
        }}
      />
      <span class="text-bambu-gray text-sm">g</span>
    </div>
  </div>
</div>
