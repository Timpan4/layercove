<script lang="ts">
  import { ChevronDown } from '@lucide/svelte';
  import { t as translations } from '../../i18n';
  import { type SearchableSelectProps } from './BulkEditSpoolsModalTypes';

  let { id, value, onChange, options, allowCustom, placeholderKey, disabled }: SearchableSelectProps =
    $props();
  const t = $derived($translations);
  let ref = $state.raw<HTMLDivElement | null>(null);
  let inputRef = $state.raw<HTMLInputElement | null>(null);
  let skipOpenOnFocus = false;
  let open = $state.raw(false);
  let search = $state.raw('');
  const returnFocusToInput = () => {
    if (document.activeElement === inputRef) return;
    skipOpenOnFocus = true;
    requestAnimationFrame(() => inputRef?.focus());
  };
  $effect(() => {
    if (!open) return;
    const onDocClick = (e: MouseEvent) => {
      if (ref && !ref.contains(e.target as Node)) {
        open = false;
        search = '';
      }
    };
    const onEsc = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        open = false;
        search = '';
      }
    };
    document.addEventListener('mousedown', onDocClick);
    document.addEventListener('keydown', onEsc);
    return () => {
      document.removeEventListener('mousedown', onDocClick);
      document.removeEventListener('keydown', onEsc);
    };
  });
  const displayValue = $derived.by(() => {
    if (open) return search;
    const match = options.find((o) => o.value === value);
    return match?.label ?? value;
  });
  const filteredOptions = $derived.by(() => {
    if (!open) return options;
    const q = search.trim().toLowerCase();
    if (!q) return options;
    return options.filter((o) => o.label.toLowerCase().includes(q) || o.value.toLowerCase().includes(q));
  });
  const noOptionMatch = $derived(
    open && search.trim() && !options.some((o) => o.value.toLowerCase() === search.trim().toLowerCase()),
  );
  function closeOptions(event: KeyboardEvent) {
    if (event.key === 'Escape' && open) {
      event.preventDefault();
      event.stopPropagation();
      open = false;
      search = '';
      returnFocusToInput();
    }
  }
</script>

<div role="group" class="relative" bind:this={ref}>
  <input
    onclick={() => (open = true)}
    onkeydown={(event) => {
      if (event.key === 'ArrowDown') {
        event.preventDefault();
        open = true;
      } else closeOptions(event);
    }}
    {id}
    bind:this={inputRef}
    type="text"
    {disabled}
    value={displayValue}
    oninput={(e) => {
      search = e.currentTarget.value;
      open = true;
      if (allowCustom) onChange(e.currentTarget.value);
    }}
    onfocus={() => {
      if (skipOpenOnFocus) {
        skipOpenOnFocus = false;
        return;
      }
      open = true;
      search = '';
    }}
    placeholder={placeholderKey ? t(placeholderKey) : undefined}
    class="w-full px-3 py-2 pr-9 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white placeholder-bambu-gray/50 focus:border-bambu-green focus:outline-none"
  />
  <ChevronDown
    class="absolute right-3 top-1/2 -translate-y-1/2 w-4 h-4 text-bambu-gray/50 pointer-events-none"
  />
  {#if open && !disabled}<div
      class="absolute z-50 left-0 right-0 mt-1 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg shadow-lg max-h-64 overflow-y-auto"
    >
      {#if filteredOptions.length === 0 && !allowCustom}<div class="px-3 py-2 text-sm text-bambu-gray">
          {t('inventory.noResults')}
        </div>{/if}
      {#each filteredOptions as opt (opt.value)}
        <button
          type="button"
          onkeydown={closeOptions}
          class={`w-full px-3 py-2 text-left text-sm hover:bg-bambu-dark-tertiary ${
            value === opt.value ? 'bg-bambu-green/10 text-bambu-green' : 'text-white'
          }`}
          onclick={() => {
            onChange(opt.value);
            open = false;
            search = '';
            returnFocusToInput();
          }}
        >
          {opt.label}
        </button>
      {/each}
      {#if allowCustom && noOptionMatch}<button
          type="button"
          onkeydown={closeOptions}
          class="w-full px-3 py-2 text-left text-sm hover:bg-bambu-dark-tertiary text-bambu-green border-t border-bambu-dark-tertiary"
          onclick={() => {
            onChange(search.trim());
            open = false;
            search = '';
            returnFocusToInput();
          }}
        >
          {t('inventory.bulk.useCustom', { value: search.trim() })}
        </button>{/if}
    </div>{/if}
</div>
