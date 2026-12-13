<script lang="ts">
  import { dismissOutside } from './dialog';
  import { X, Loader2, Printer, CheckSquare, Square, Search } from '@lucide/svelte';
  import { api, type SpoolLabelTemplate, type InventorySpool } from '../../../api/client';
  import Button from '../../Button.svelte';
  import { getSwatchStyle } from '../../../utils/colors';
  import { showToast } from '../../toast.svelte';
  import { styles } from './styles';
  import { untrack } from 'svelte';

  import { t as translations } from '../../i18n';

  /** Subset of InventorySpool the modal needs for checkbox rendering. */
  type SpoolForLabel = Pick<InventorySpool, 'id' | 'material' | 'subtype' | 'brand' | 'color_name' | 'rgba'>;

  interface LabelTemplatePickerModalProps {
    isOpen: boolean;
    onClose: () => void;
    /** All spools the modal can choose from. Typically the page's current
     *  filter result so the modal stays consistent with what the user sees. */
    availableSpools: SpoolForLabel[];
    /** IDs to pre-check when the modal opens. Per-card icon passes a single ID;
     *  the bulk header button passes every visible ID so the user lands in
     *  "all checked" and refines downward. */
    initialSelectedIds: number[];
    spoolmanMode: boolean;
  }

  interface TemplateOption {
    value: SpoolLabelTemplate;
    i18nKey: string;
    fallbackLabel: string;
    fallbackHint: string;
  }

  const TEMPLATE_OPTIONS: TemplateOption[] = [
    {
      value: 'ams_holder_74x33',
      i18nKey: 'amsHolderSmall',
      fallbackLabel: 'AMS holder — small (74 × 33 mm)',
      fallbackHint:
        'Single label per page; matches the printable label from MakerWorld model 752566 (AMS Filament Label Holder).',
    },
    {
      value: 'ams_holder_75x55',
      i18nKey: 'amsHolderLarge',
      fallbackLabel: 'AMS holder — large (75 × 55 mm)',
      fallbackHint:
        'Single label per page; fits the cardstock-insert variant of the AMS Filament Label Holder. Roomy enough for swatch, brand, material, ID, and QR code.',
    },
    {
      value: 'box_40x30',
      i18nKey: 'box40x30',
      fallbackLabel: 'Box label (40 × 30 mm)',
      fallbackHint:
        'Single label per page; common DK/Brother roll size, good for filament-bag and storage-bin labels.',
    },
    {
      value: 'box_62x29',
      i18nKey: 'box',
      fallbackLabel: 'Box label (62 × 29 mm)',
      fallbackHint: 'Single label per page; sized for Brother PT/QL and Dymo small labels.',
    },
    {
      value: 'avery_l7160',
      i18nKey: 'averyL7160',
      fallbackLabel: 'Avery L7160 — A4 sheet (38.1 × 63.5 mm × 21)',
      fallbackHint: 'EU sheet stock; 21 labels per A4 page.',
    },
    {
      value: 'avery_5160',
      i18nKey: 'avery5160',
      fallbackLabel: 'Avery 5160 — US Letter sheet (25.4 × 66.7 mm × 30)',
      fallbackHint: 'US sheet stock; 30 labels per Letter page.',
    },
  ];

  function openBlobInNewTab(blob: Blob): void {
    const url = window.URL.createObjectURL(blob);
    // Do NOT pass `noopener,noreferrer`: per the WindowFeatures spec, `noopener`
    // forces window.open to return `null` even on success, which made the
    // `if (!win)` popup-block fallback below fire on EVERY click — so the blob
    // tab opened (downloading a random-named PDF on systems without an inline
    // viewer) AND the `<a download>` fallback fired (downloading a second copy
    // named bambuddy-labels.pdf). Two identical PDFs per click — issue #1628.
    // The blob is same-origin, the destination is a passive PDF tab with no
    // script context, and `noreferrer` is a no-op for blob URLs, so dropping
    // these flags has no security impact.
    const win = window.open(url, '_blank');
    if (!win) {
      const a = document.createElement('a');
      a.href = url;
      a.download = 'bambuddy-labels.pdf';
      document.body.appendChild(a);
      a.click();
      document.body.removeChild(a);
    }
    setTimeout(() => window.URL.revokeObjectURL(url), 60_000);
  }

  // Thin wrapper over `getSwatchStyle` from utils/colors so the modal's render
  // sites keep their existing call shape. Transparent (alpha=00) spools now
  // render as a checkerboard pattern instead of collapsing to solid black
  // (#1545).
  function swatchStyle(rgba: string | null | undefined): Partial<CSSStyleDeclaration> {
    return getSwatchStyle(rgba);
  }

  function spoolDisplayName(s: SpoolForLabel): string {
    const head = s.color_name ?? `${s.material}${s.subtype ? ` ${s.subtype}` : ''}`;
    const brand = s.brand ? ` · ${s.brand}` : '';
    return `${head}${brand}`;
  }

  /** Build a lowercased haystack that the search input matches against. */
  function searchableText(s: SpoolForLabel): string {
    return [s.color_name, s.material, s.subtype, s.brand, `#${s.id}`].filter(Boolean).join(' ').toLowerCase();
  }

  type SortMode = 'id' | 'color';

  /** Sort key for the "by colour" mode (#1410).
   *
   * Returns a 2-tuple so JS array compare does the right thing without us having
   * to spell out a comparator: ``[bucket, position]``. Chromatic colours
   * (saturation above the threshold) go in bucket 0 ordered by HSL hue, so the
   * sheet reads as a continuous rainbow. Achromatic colours (white / grey /
   * black, plus missing/invalid rgba) go in bucket 1 ordered by lightness so the
   * neutrals trail at the end of the rainbow going dark → light. Multi-colour
   * spools sort on their primary ``rgba``; their ``extra_colors`` stripe is
   * still rendered on the label itself but doesn't drive the sort.
   */
  function colorSortKey(rgba: string | null | undefined): [number, number] {
    if (!rgba) return [1, 0]; // unknown colour — bucket with the neutrals at black
    const cleaned = rgba.replace(/^#/, '').slice(0, 6);
    if (cleaned.length !== 6) return [1, 0];
    const r = parseInt(cleaned.slice(0, 2), 16);
    const g = parseInt(cleaned.slice(2, 4), 16);
    const b = parseInt(cleaned.slice(4, 6), 16);
    if ([r, g, b].some(Number.isNaN)) return [1, 0];

    const rn = r / 255;
    const gn = g / 255;
    const bn = b / 255;
    const max = Math.max(rn, gn, bn);
    const min = Math.min(rn, gn, bn);
    const l = (max + min) / 2;
    const delta = max - min;
    // Saturation in the HSL definition. Achromatic cutoff at 0.1 is generous —
    // matches what feels "grey enough" to a user picking colours, without
    // sending dark muted colours like deep navy into the neutrals bucket.
    const s = delta === 0 ? 0 : delta / (1 - Math.abs(2 * l - 1));
    if (s < 0.1) return [1, l]; // neutrals: ordered black → white

    let h = 0;
    if (max === rn) h = ((gn - bn) / delta) % 6;
    else if (max === gn) h = (bn - rn) / delta + 2;
    else h = (rn - gn) / delta + 4;
    h = h * 60;
    if (h < 0) h += 360;
    return [0, h]; // chromatic: ordered by hue 0..360
  }
  let { isOpen, onClose, availableSpools, initialSelectedIds, spoolmanMode }: LabelTemplatePickerModalProps =
    $props();
  const t = $derived($translations);
  let dialogRef = $state.raw<HTMLDivElement | null>(null);
  let searchRef = $state.raw<HTMLInputElement | null>(null);
  let pending = $state.raw<SpoolLabelTemplate | null>(null);
  let selectedIds = $state.raw<Set<number>>(new Set());
  let search = $state.raw('');
  let materialFilter = $state.raw<string>('');
  let sortMode = $state.raw<SortMode>('id');
  let monochrome = $state.raw(false);

  // Sync from caller and reset transient state on open. Intentionally not
  // reactive to props while open — once the user starts editing we don't want
  // a parent re-render to clobber their selection / filter / search.
  $effect(() => {
    void isOpen;
    return untrack(() => {
      if (isOpen) {
        const allowed = new Set(availableSpools.map((s) => s.id));
        selectedIds = new Set(initialSelectedIds.filter((id) => allowed.has(id)));
        search = '';
        materialFilter = '';
        sortMode = 'id';
        monochrome = false;
        pending = null;
      }
    });
  });
  $effect(() => {
    if (!isOpen) return;

    const previouslyFocused = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    searchRef?.focus();

    function handleKeyDown(event: KeyboardEvent) {
      if (event.key === 'Escape') {
        event.preventDefault();
        onClose();
        return;
      }
      if (event.key !== 'Tab') return;

      const dialog = dialogRef;
      if (!dialog) return;
      const focusable = Array.from(
        dialog.querySelectorAll<HTMLElement>(
          'a[href], button:not([disabled]), input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])',
        ),
      ).filter((element) => element.getClientRects().length > 0);
      const first = focusable[0];
      const last = focusable[focusable.length - 1];
      if (!first || !last) {
        event.preventDefault();
        dialog.focus();
      } else if (
        event.shiftKey &&
        (document.activeElement === first || !dialog.contains(document.activeElement))
      ) {
        event.preventDefault();
        last.focus();
      } else if (
        !event.shiftKey &&
        (document.activeElement === last || !dialog.contains(document.activeElement))
      ) {
        event.preventDefault();
        first.focus();
      }
    }

    document.addEventListener('keydown', handleKeyDown);
    return () => {
      document.removeEventListener('keydown', handleKeyDown);
      if (previouslyFocused?.isConnected) previouslyFocused.focus();
    };
  });
  const sortedSpools = $derived.by(() => {
    const copy = [...availableSpools];
    if (sortMode === 'color') {
      copy.sort((a, b) => {
        const ka = colorSortKey(a.rgba);
        const kb = colorSortKey(b.rgba);
        if (ka[0] !== kb[0]) return ka[0] - kb[0];
        if (ka[1] !== kb[1]) return ka[1] - kb[1];
        // Stable tiebreaker on ID so identical colours print in a deterministic
        // order across renders.
        return a.id - b.id;
      });
      return copy;
    }
    copy.sort((a, b) => a.id - b.id);
    return copy;
  });
  // Material chips are derived from the *full* available set so they stay
  // stable when search/material filter narrows the visible list.
  const materials = $derived.by(() => {
    const set = new Set<string>();
    for (const s of sortedSpools) {
      if (s.material) set.add(s.material.toUpperCase());
    }
    return [...set].sort();
  });
  const visibleSpools = $derived.by(() => {
    const q = search.trim().toLowerCase();
    return sortedSpools.filter((s) => {
      if (materialFilter && (s.material || '').toUpperCase() !== materialFilter) return false;
      if (q && !searchableText(s).includes(q)) return false;
      return true;
    });
  });
  const allVisibleChecked = $derived(
    visibleSpools.length > 0 && visibleSpools.every((s) => selectedIds.has(s.id)),
  );
  const selectedCount = $derived(selectedIds.size);
  const noSelection = $derived(selectedCount === 0);
  function toggleOne(id: number) {
    const next = new Set(selectedIds);
    if (next.has(id)) next.delete(id);
    else next.add(id);
    selectedIds = next;
  }
  function selectAllVisible() {
    const next = new Set(selectedIds);
    for (const s of visibleSpools) next.add(s.id);
    selectedIds = next;
  }
  function deselectVisible() {
    const next = new Set(selectedIds);
    for (const s of visibleSpools) next.delete(s.id);
    selectedIds = next;
  }
  function clearAll() {
    selectedIds = new Set();
  }
  async function handlePick(template: SpoolLabelTemplate) {
    if (noSelection || pending) return;
    // Order matters: the API prints labels in the same order
    // we send IDs. Use the sorted list so a "by colour" sort flows through to
    // the PDF instead of being clobbered by an ascending-ID re-sort.
    const ids = sortedSpools.filter((s) => selectedIds.has(s.id)).map((s) => s.id);
    pending = template;
    try {
      const blob = spoolmanMode
        ? await api.printSpoolmanSpoolLabels({ spool_ids: ids, template, monochrome })
        : await api.printSpoolLabels({ spool_ids: ids, template, monochrome });
      openBlobInNewTab(blob);
      onClose();
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      showToast(t('inventory.labels.error', 'Could not generate labels: {{msg}}', { msg }), 'error');
    } finally {
      pending = null;
    }
  }
</script>

{#if isOpen}<div
    class="fixed inset-0 z-50 flex items-start sm:items-center justify-center p-4 overflow-y-auto"
  >
    <div class="absolute inset-0 bg-black/60 backdrop-blur-sm" use:dismissOutside={onClose}></div>
    <div
      bind:this={dialogRef}
      role="dialog"
      aria-modal="true"
      aria-labelledby="label-template-picker-title"
      tabindex={-1}
      class="relative w-full max-w-3xl bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-xl shadow-2xl max-h-[90vh] overflow-hidden flex flex-col my-auto"
    >
      <div class="flex items-center justify-between p-4 border-b border-bambu-dark-tertiary">
        <div class="flex items-center gap-2">
          <Printer class="w-5 h-5 text-bambu-green" />
          <h2 id="label-template-picker-title" class="text-lg font-semibold text-white">
            {t('inventory.labels.title', 'Print spool labels')}
          </h2>
          {#if selectedCount > 0}<span class="text-sm text-bambu-gray">
              ({t('inventory.labels.selectedCount', '{{count}} selected', { count: selectedCount })})
            </span>{/if}
        </div>
        <button
          onclick={onClose}
          class="p-1 text-bambu-gray hover:text-white rounded transition-colors"
          aria-label={t('common.close', 'Close')}
        >
          <X class="w-5 h-5" />
        </button>
      </div>

      <div class="p-4 space-y-2 border-b border-bambu-dark-tertiary">
        <div class="relative">
          <Search
            class="absolute left-3 top-1/2 -translate-y-1/2 w-4 h-4 text-bambu-gray pointer-events-none"
          />
          <input
            bind:this={searchRef}
            type="search"
            value={search}
            oninput={(e) => (search = e.currentTarget.value)}
            placeholder={t('inventory.labels.searchPlaceholder', 'Search name, brand, or #ID')}
            class="w-full pl-9 pr-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white text-sm placeholder:text-bambu-gray focus:outline-none focus:border-bambu-green"
          />
        </div>
        {#if materials.length > 1}<div class="flex flex-wrap items-center gap-1.5">
            <span class="text-xs text-bambu-gray mr-1">
              {t('inventory.labels.filterByMaterial', 'Material:')}
            </span>
            <button
              type="button"
              onclick={() => (materialFilter = '')}
              class={`px-2 py-0.5 text-xs rounded-full border transition ${
                materialFilter === ''
                  ? 'bg-bambu-green text-bambu-dark border-bambu-green'
                  : 'bg-bambu-dark text-bambu-gray border-bambu-dark-tertiary hover:border-bambu-gray'
              }`}
            >
              {t('inventory.labels.allMaterials', 'All')}
            </button>
            {#each materials as m (m)}
              <button
                type="button"
                onclick={() => (materialFilter = m)}
                class={`px-2 py-0.5 text-xs rounded-full border transition ${
                  materialFilter === m
                    ? 'bg-bambu-green text-bambu-dark border-bambu-green'
                    : 'bg-bambu-dark text-bambu-gray border-bambu-dark-tertiary hover:border-bambu-gray'
                }`}
              >
                {m}
              </button>
            {/each}
          </div>{/if}
        <div class="flex flex-wrap items-center gap-1.5">
          <span class="text-xs text-bambu-gray mr-1">
            {t('inventory.labels.sortBy.label')}
          </span>
          <button
            type="button"
            onclick={() => (sortMode = 'id')}
            class={`px-2 py-0.5 text-xs rounded-full border transition ${
              sortMode === 'id'
                ? 'bg-bambu-green text-bambu-dark border-bambu-green'
                : 'bg-bambu-dark text-bambu-gray border-bambu-dark-tertiary hover:border-bambu-gray'
            }`}
          >
            {t('inventory.labels.sortBy.id')}
          </button>
          <button
            type="button"
            onclick={() => (sortMode = 'color')}
            class={`px-2 py-0.5 text-xs rounded-full border transition ${
              sortMode === 'color'
                ? 'bg-bambu-green text-bambu-dark border-bambu-green'
                : 'bg-bambu-dark text-bambu-gray border-bambu-dark-tertiary hover:border-bambu-gray'
            }`}
          >
            {t('inventory.labels.sortBy.color')}
          </button>
        </div>
      </div>

      <div class="px-4 pt-3 pb-2 flex items-center justify-between gap-3 flex-wrap">
        <span class="text-sm text-bambu-gray">
          {t('inventory.labels.pickSpools', 'Pick which spools to print labels for:')}
        </span>
        <div class="flex items-center gap-3 text-xs">
          <button
            type="button"
            onclick={allVisibleChecked ? deselectVisible : selectAllVisible}
            disabled={visibleSpools.length === 0}
            class="text-bambu-green hover:underline disabled:opacity-50 disabled:no-underline disabled:cursor-not-allowed"
          >
            {allVisibleChecked
              ? t('inventory.labels.deselectVisible', 'Deselect visible')
              : t('inventory.labels.selectVisible', 'Select all visible ({{count}})', {
                  count: visibleSpools.length,
                })}
          </button>
          <button
            type="button"
            onclick={clearAll}
            disabled={selectedCount === 0}
            class="text-bambu-gray hover:text-white hover:underline disabled:opacity-50 disabled:no-underline disabled:cursor-not-allowed"
          >
            {t('inventory.labels.clearAll', 'Clear all')}
          </button>
        </div>
      </div>

      <div class="flex-1 overflow-y-auto px-2 pb-2 min-h-0">
        {#if visibleSpools.length === 0}<div class="text-center text-sm text-bambu-gray py-6">
            {sortedSpools.length === 0
              ? t('inventory.labels.noSpoolsToShow', 'No spools to show. Adjust your filter and try again.')
              : t('inventory.labels.noMatches', 'No spools match the current search or filter.')}
          </div>{:else}<ul class="space-y-0.5">
            {#each visibleSpools as s}
              {@const checked = selectedIds.has(s.id)}
              <li>
                <label
                  class="flex items-center gap-3 px-2 py-1.5 rounded hover:bg-bambu-dark-tertiary/50 cursor-pointer"
                >
                  {#if checked}<CheckSquare class="w-4 h-4 text-bambu-green shrink-0" />{:else}<Square
                      class="w-4 h-4 text-bambu-gray shrink-0"
                    />{/if}
                  <input type="checkbox" {checked} onchange={() => toggleOne(s.id)} class="sr-only" />
                  <span
                    class="w-4 h-4 rounded border border-black/20 shrink-0"
                    use:styles={swatchStyle(s.rgba)}
                  ></span>
                  <span class="flex-1 min-w-0 truncate text-sm text-white">
                    {spoolDisplayName(s)}
                  </span>
                  <span class="text-xs font-mono text-bambu-gray shrink-0">
                    #{s.id}
                  </span>
                </label>
              </li>
            {/each}
          </ul>{/if}
      </div>

      <div class="px-4 pt-2 pb-1 border-t border-bambu-dark-tertiary">
        <label class="inline-flex items-center gap-2 cursor-pointer select-none">
          {#if monochrome}<CheckSquare class="w-4 h-4 text-bambu-green shrink-0" />{:else}<Square
              class="w-4 h-4 text-bambu-gray shrink-0"
            />{/if}
          <input
            type="checkbox"
            checked={monochrome}
            onchange={(e) => (monochrome = e.currentTarget.checked)}
            class="sr-only"
          />
          <span class="text-sm text-white">
            {t('inventory.labels.monochrome', 'Monochrome (black & white printer)')}
          </span>
          <span class="text-xs text-bambu-gray">
            {t('inventory.labels.monochromeHint', 'Drops the colour swatch and widens the text')}
          </span>
        </label>
      </div>

      <div class="px-3 pt-1 pb-2 grid grid-cols-1 sm:grid-cols-2 gap-2">
        {#each TEMPLATE_OPTIONS as opt}
          {@const isPending = pending === opt.value}
          {@const label = t(`inventory.labels.templates.${opt.i18nKey}.label`, opt.fallbackLabel)}
          {@const hint = t(`inventory.labels.templates.${opt.i18nKey}.hint`, opt.fallbackHint)}
          <button
            disabled={noSelection || pending !== null}
            onclick={() => handlePick(opt.value)}
            title={`${label} — ${hint}`}
            class="w-full text-left p-2.5 rounded-lg border border-bambu-dark-tertiary bg-bambu-dark hover:border-bambu-green hover:bg-bambu-green/10 disabled:opacity-50 disabled:cursor-not-allowed disabled:hover:border-bambu-dark-tertiary disabled:hover:bg-bambu-dark transition flex items-center gap-3"
          >
            <div class="flex-1 min-w-0">
              <div class="font-medium text-white text-sm truncate">{label}</div>
              <div class="text-xs text-bambu-gray mt-0.5 truncate">{hint}</div>
            </div>
            {#if isPending}<Loader2 class="w-4 h-4 animate-spin text-bambu-green shrink-0" />{/if}
          </button>
        {/each}
      </div>
      <div class="flex justify-end gap-2 px-5 py-2 border-t border-bambu-dark-tertiary">
        <Button variant="secondary" onclick={onClose} disabled={pending !== null}>
          {t('common.cancel', 'Cancel')}
        </Button>
      </div>
    </div>
  </div>{/if}
