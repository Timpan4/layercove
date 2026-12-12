<script lang="ts">
  import { ChevronDown, Loader2, Package } from '@lucide/svelte';
  import { type SpoolmanFilamentEntry } from '../../../api/client';
  import { styles } from './styles';
  import { onMount } from 'svelte';
  import { t as translations } from '../../i18n';

  interface SpoolmanFilamentPickerProps {
    filaments: SpoolmanFilamentEntry[];
    isLoading: boolean;
    selectedId: number | null;
    onSelect: (filament: SpoolmanFilamentEntry) => void;
  }
  let { filaments, isLoading, selectedId, onSelect }: SpoolmanFilamentPickerProps = $props();
  const t = $derived($translations);
  let isOpen = $state.raw(false);
  let search = $state.raw('');
  let containerRef = $state.raw<HTMLDivElement | null>(null);
  let inputRef = $state.raw<HTMLInputElement | null>(null);
  const selected = $derived.by(() => filaments.find((f) => f.id === selectedId) ?? null);
  onMount(() => {
    const handleClick = (e: MouseEvent) => {
      if (containerRef && !containerRef.contains(e.target as Node)) {
        isOpen = false;
        search = '';
      }
    };
    document.addEventListener('mousedown', handleClick);
    return () => document.removeEventListener('mousedown', handleClick);
  });
  const filtered = $derived.by(() => {
    const q = search.toLowerCase().trim();
    if (!q) return filaments;
    return filaments.filter(
      (f) =>
        f.name.toLowerCase().includes(q) ||
        (f.material?.toLowerCase().includes(q) ?? false) ||
        (f.vendor?.name.toLowerCase().includes(q) ?? false) ||
        (f.color_name?.toLowerCase().includes(q) ?? false),
    );
  });
  $effect(() => {
    if (isOpen) inputRef?.focus();
  });
  const handleOpen = () => {
    isOpen = true;
    search = '';
  };
  const handleSelect = (filament: SpoolmanFilamentEntry) => {
    onSelect(filament);
    isOpen = false;
    search = '';
  };
  const colorStyle = (hex: string | null): string => (hex ? `#${hex.replace('#', '')}` : '#808080');
</script>

<div bind:this={containerRef} class="relative">
  <label for="filament-picker" class="block text-sm font-medium text-bambu-gray mb-1">
    {t('inventory.pickFromSpoolmanCatalog')}
  </label>

  <button
    id="filament-picker"
    type="button"
    onclick={handleOpen}
    class="w-full flex items-center gap-2 px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-left focus:outline-none focus:border-bambu-green hover:border-bambu-gray transition-colors"
  >
    {#if isLoading}<Loader2 class="w-4 h-4 text-bambu-gray animate-spin shrink-0" />{:else if selected}
      <span
        class="w-4 h-4 rounded-full shrink-0 border border-white/20"
        use:styles={{ backgroundColor: colorStyle(selected.color_hex) }}
        aria-label={t('inventory.spoolmanFilamentColorSwatch')}
      ></span>
      <span class="text-white text-sm truncate flex-1">
        {selected.vendor?.name ? `${selected.vendor.name} — ` : ''}
        {selected.name}
      </span>
    {:else}
      <Package class="w-4 h-4 text-bambu-gray shrink-0" />
      <span class="text-bambu-gray text-sm flex-1">
        {t('inventory.spoolmanFilamentCatalog')}
      </span>
    {/if}
    <ChevronDown class="w-4 h-4 text-bambu-gray shrink-0 ml-auto" />
  </button>

  {#if isOpen}<div
      class="absolute z-50 w-full mt-1 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg shadow-xl"
    >
      <div class="p-2 border-b border-bambu-dark-tertiary">
        <input
          bind:this={inputRef}
          type="text"
          value={search}
          oninput={(e) => (search = e.currentTarget.value)}
          placeholder={t('inventory.pickFromSpoolmanCatalog')}
          class="w-full px-2 py-1.5 bg-bambu-dark border border-bambu-dark-tertiary rounded text-white text-sm placeholder-bambu-gray focus:outline-none focus:border-bambu-green"
        />
      </div>

      <ul class="max-h-56 overflow-y-auto py-1">
        {#if isLoading}<li class="flex items-center justify-center gap-2 py-4 text-bambu-gray text-sm">
            <Loader2 class="w-4 h-4 animate-spin" />
            <span>{t('common.loading', 'Loading…')}</span>
          </li>{:else if filtered.length === 0}<li class="py-4 text-center text-bambu-gray text-sm">
            {t('inventory.noSpoolmanFilaments')}
          </li>{:else}{#each filtered as f (f.id)}
            <li>
              <button
                type="button"
                onclick={() => handleSelect(f)}
                class={`w-full flex items-center gap-2 px-3 py-2 text-left hover:bg-bambu-dark-tertiary transition-colors ${
                  f.id === selectedId ? 'bg-bambu-dark-tertiary' : ''
                }`}
              >
                <span
                  class="w-4 h-4 rounded-full shrink-0 border border-white/20"
                  use:styles={{ backgroundColor: colorStyle(f.color_hex) }}
                  aria-label={t('inventory.spoolmanFilamentColorSwatch')}
                ></span>
                <span class="flex-1 min-w-0">
                  <span class="block text-white text-sm truncate">
                    {f.vendor?.name ? `${f.vendor.name} — ` : ''}
                    {f.name}
                  </span>
                  <span class="block text-bambu-gray text-xs truncate">
                    {[f.material, f.color_name].filter(Boolean).join(' · ')}
                    {f.weight ? ` · ${f.weight}g` : ''}
                  </span>
                </span>
              </button>
            </li>
          {/each}{/if}
      </ul>
    </div>{/if}
</div>
