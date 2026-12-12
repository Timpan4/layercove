<script lang="ts">
  import { Search, Clock, ChevronDown, ChevronUp, Sparkles } from '@lucide/svelte';
  import type { ColorCatalogEntry } from '../../../api/client';
  import { type ColorSectionProps, type CatalogDisplayColor } from '../../../components/spool-form/types';
  import { QUICK_COLORS, ALL_COLORS } from '../../../components/spool-form/constants';
  import FilamentSwatch from './FilamentSwatch.svelte';
  import {
    buildFilamentBackground,
    FILAMENT_EFFECT_OPTIONS,
  } from '../../../components/filamentSwatchHelpers';
  import { getSwatchStyle } from '../../../utils/colors';
  import { styles } from './styles';
  import { untrack } from 'svelte';
  import { t as translations } from '../../i18n';

  /** Parse user paste from 3dfilamentprofiles.com etc.: split on commas/whitespace,
   *  drop the leading `#`, accept 6/8-char hex, lowercase. Returns null when no
   *  valid stops are found. Mirrors the server-side validator output. */
  function normalizeExtraColorsInput(raw: string): { value: string; invalid: string[] } {
    const tokens = raw
      .split(/[\s,]+/)
      .map((t) => t.trim().replace(/^#/, ''))
      .filter(Boolean);
    const valid: string[] = [];
    const invalid: string[] = [];
    for (const tok of tokens) {
      if ((tok.length === 6 || tok.length === 8) && /^[0-9a-fA-F]+$/.test(tok)) {
        valid.push(tok.toLowerCase());
      } else {
        invalid.push(tok);
      }
    }
    return { value: valid.join(','), invalid };
  }
  let { formData, updateField, recentColors, onColorUsed, catalogColors }: ColorSectionProps = $props();
  const t = $derived($translations);
  let showAllColors = $state.raw(false);
  let colorSearch = $state.raw('');
  // Current rgba in canonical 8-char uppercase form (RRGGBBAA). Used both for
  // preset selection matching and to derive the 6-char hex shown in the
  // native picker / draft input. #1545: alpha is tracked end-to-end so the
  // `Clear` preset (00000000) stays distinct from black (000000FF).
  const currentRgba = $derived((formData.rgba.replace('#', '') + 'FF').substring(0, 8).toUpperCase());
  const currentHex = $derived(currentRgba.substring(0, 6));
  const currentAlpha = $derived(currentRgba.substring(6, 8));
  const isTransparent = $derived(currentAlpha === '00');
  // Draft state for the manual hex input. Decoupled from `formData.rgba` so
  // mid-typing values (1–7 chars) don't trigger the immediate auto-pad
  // that used to drop every keystroke past the first (#1407). The draft is
  // committed to `formData.rgba` once it reaches 6 or 8 chars, or on blur
  // (where shorter drafts are padded with `0` so the backend never sees a
  // malformed rgba — preserves the #1055 invariant). The effect re-syncs
  // the draft whenever an external action (color picker, swatch click,
  // edit-mode load) changes the rgba.
  let hexDraft = $state.raw(untrack(() => (isTransparent ? currentRgba : currentHex)));
  $effect(() => {
    hexDraft = isTransparent ? currentRgba : currentHex;
  });
  // Match presets on the full rgba so 'Clear' (00000000) doesn't collide with
  // 'Black' (000000FF). A 6-char preset hex is treated as alpha=FF.
  const isSelected = (hex: string) => {
    const presetRgba = (hex.replace('#', '') + 'FF').substring(0, 8).toUpperCase();
    return currentRgba === presetRgba;
  };
  // Visual style for a swatch button — delegates to the shared helper so the
  // `Clear` preset (alpha=00) renders as a checkerboard everywhere the same
  // way instead of vanishing under a transparent backgroundColor (#1545).
  const swatchStyle = (hex: string) => getSwatchStyle(hex);
  const selectColor = (
    hex: string,
    name: string,
    // #1340: catalog entries carry an optional gradient + effect. Pass them in
    // (even as empty strings) to overwrite the spool's existing values — the
    // catalog entry is a complete preset, the user explicitly chose its look.
    // Pass `undefined` (the default, used by recent/fallback swatches) to
    // leave any existing gradient/effect untouched — those buttons are plain
    // hex pickers, not full presets.
    extraColors?: string | null,
    effectType?: string | null,
  ) => {
    // Store as RRGGBBAA. 6-char presets get alpha=FF appended; 8-char presets
    // (e.g. the `Clear` swatch, 00000000) are preserved as-is so the
    // transparency reaches the backend (#1545).
    const cleaned = hex.replace('#', '').toUpperCase();
    const rgba = cleaned.length === 8 ? cleaned : cleaned + 'FF';
    updateField('rgba', rgba);
    updateField('color_name', name);
    if (extraColors !== undefined) {
      const next = extraColors ?? '';
      extraColorsDraft = next;
      extraColorsErrors = [];
      lastCommittedExtraColorsRef = next;
      updateField('extra_colors', next);
    }
    if (effectType !== undefined) {
      updateField('effect_type', effectType ?? '');
    }
    onColorUsed({ name, hex });
  };
  // Several materials can share the same manufacturer, color name and RGB.
  function displayColor(entry: ColorCatalogEntry): CatalogDisplayColor {
    return {
      id: entry.id,
      name: entry.color_name,
      hex: entry.hex_color.replace('#', '').substring(0, 6),
      manufacturer: entry.manufacturer,
      material: entry.material ?? undefined,
      extra_colors: entry.extra_colors ?? null,
      effect_type: entry.effect_type ?? null,
    };
  }
  // Filter catalog colors by the selected brand + material + subtype
  // Brand matching is word-based: "mz - Bambu" matches "Bambu Lab" because both contain "Bambu"
  // Material matching: try exact "PETG Basic" first, fall back to base material "PETG" prefix
  const matchedCatalogColors = $derived.by<CatalogDisplayColor[]>(() => {
    if (catalogColors.length === 0) return [];
    const brand = formData.brand?.trim();
    const material = formData.material?.toLowerCase().trim();
    const subtype = formData.subtype?.toLowerCase().trim();
    if (!brand && !material) return [];

    // Split brand into words (>= 2 chars) for word-based matching
    const brandWords = brand
      ? brand
          .toLowerCase()
          .split(/[\s\-_]+/)
          .filter((w) => w.length >= 2)
      : [];

    const brandMatches = (manufacturer: string) => {
      if (brandWords.length === 0) return true; // no brand filter
      const mfrLower = manufacturer.toLowerCase();
      // Any significant brand word found in manufacturer name
      return brandWords.some((w) => mfrLower.includes(w));
    };

    // If only brand is provided, return all colors for that manufacturer
    if (brand && !material) {
      const byBrand = catalogColors.filter((c) => brandMatches(c.manufacturer));
      if (byBrand.length > 0) {
        return byBrand.map(displayColor);
      }
    }

    // Build the combined material+subtype string to match catalog entries
    const fullMaterial = material && subtype ? `${material} ${subtype}` : '';

    // First pass: try exact fullMaterial match (e.g. "PETG Basic")
    if (fullMaterial) {
      const exact = catalogColors.filter(
        (c) => brandMatches(c.manufacturer) && c.material?.toLowerCase() === fullMaterial,
      );
      if (exact.length > 0) {
        return exact.map(displayColor);
      }
      // Try without trailing "+" (e.g. "PLA Silk+" -> "PLA Silk")
      const normalized = fullMaterial.replace(/\+$/, '');
      if (normalized !== fullMaterial) {
        const normMatch = catalogColors.filter(
          (c) => brandMatches(c.manufacturer) && c.material?.toLowerCase() === normalized,
        );
        if (normMatch.length > 0) {
          return normMatch.map(displayColor);
        }
      }
    }

    // Second pass: match base material prefix (e.g. "PETG" matches "PETG Basic", "PETG-HF")
    if (material) {
      const byMaterial = catalogColors.filter(
        (c) => brandMatches(c.manufacturer) && (!c.material || c.material.toLowerCase().startsWith(material)),
      );
      if (byMaterial.length > 0) {
        return byMaterial.map(displayColor);
      }
    }

    return [];
  });
  const catalogSearchResults = $derived.by<CatalogDisplayColor[]>(() => {
    if (!colorSearch) return matchedCatalogColors;
    if (matchedCatalogColors.length === 0) return [];
    const q = colorSearch.toLowerCase();
    const matches = matchedCatalogColors.filter(
      (c) =>
        c.name.toLowerCase().includes(q) ||
        (c.manufacturer?.toLowerCase().includes(q) ?? false) ||
        (c.material?.toLowerCase().includes(q) ?? false),
    );
    return matches;
  });
  // Only show catalog section if there are matched catalog colors
  const showCatalogSection = $derived(matchedCatalogColors.length > 0);
  // Fallback hardcoded colors for search/expand
  const filteredFallbackColors = $derived.by(() => {
    if (colorSearch) {
      return ALL_COLORS.filter((c) => c.name.toLowerCase().includes(colorSearch.toLowerCase()));
    }
    return showAllColors ? ALL_COLORS : QUICK_COLORS;
  });
  // #1154: editable buffer for the multi-colour paste field. We keep the raw
  // text the user typed/pasted so they can still see invalid tokens — only
  // commit the canonical form to formData on blur or when valid.
  let extraColorsDraft = $state.raw<string>(untrack(() => formData.extra_colors));
  let extraColorsErrors = $state.raw<string[]>([]);
  // Hydrate from the edited spool after mount, without overwriting an
  // in-progress color draft when we receive our own update.
  let lastCommittedExtraColorsRef: string = untrack(() => formData.extra_colors);
  $effect(() => {
    if (formData.extra_colors !== lastCommittedExtraColorsRef) {
      extraColorsDraft = formData.extra_colors;
      extraColorsErrors = [];
      lastCommittedExtraColorsRef = formData.extra_colors;
    }
  });
  const previewBackground = $derived.by(() =>
    buildFilamentBackground({
      rgba: formData.rgba,
      extraColors: formData.extra_colors,
      effectType: formData.effect_type,
      subtype: formData.subtype,
      effectSize: 'bar',
    }),
  );
  const commitExtraColors = (text: string) => {
    extraColorsDraft = text;
    if (!text.trim()) {
      extraColorsErrors = [];
      lastCommittedExtraColorsRef = '';
      updateField('extra_colors', '');
      return;
    }
    const { value, invalid } = normalizeExtraColorsInput(text);
    extraColorsErrors = invalid;
    lastCommittedExtraColorsRef = value;
    updateField('extra_colors', value);
  };
</script>

<div class="space-y-3">
  <div
    class="h-10 rounded-lg border border-bambu-dark-tertiary"
    use:styles={previewBackground}
    data-testid="color-preview-banner"
  ></div>

  {#if recentColors.length > 0}<div class="flex items-center gap-2">
      <div class="flex items-center gap-1.5 text-xs text-bambu-gray shrink-0">
        <Clock class="w-3 h-3" />
        <span>{t('inventory.recentColors')}</span>
      </div>
      <div class="flex flex-wrap gap-1.5">
        {#each recentColors as color (color.hex)}
          <button
            type="button"
            onclick={() => selectColor(color.hex, color.name)}
            class={`w-6 h-6 rounded border-2 transition-all hover:scale-110 ${
              isSelected(color.hex)
                ? 'border-bambu-green ring-1 ring-bambu-green/30 scale-110'
                : 'border-bambu-dark-tertiary'
            }`}
            use:styles={swatchStyle(color.hex)}
            title={color.name}
          ></button>
        {/each}
      </div>
    </div>{/if}

  <div class="relative">
    <Search class="absolute left-3 top-1/2 -translate-y-1/2 w-4 h-4 text-bambu-gray/50 pointer-events-none" />
    <input
      type="text"
      class="w-full pl-9 pr-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white text-sm placeholder:text-bambu-gray/50 focus:outline-none focus:border-bambu-green"
      aria-label={t('inventory.searchColors')}
      placeholder={t('inventory.searchColors')}
      value={colorSearch}
      oninput={(e) => (colorSearch = e.currentTarget.value)}
    />
  </div>

  {#if showCatalogSection}<div class="space-y-1.5">
      <span class="text-xs text-bambu-gray">
        {colorSearch
          ? t('inventory.searchResults')
          : `${formData.brand}${formData.material ? ` ${formData.material}` : ''}`}
      </span>
      <div class="flex flex-wrap gap-1.5">
        {#each catalogSearchResults as color (color.id)}
          <button
            type="button"
            onclick={() => selectColor(color.hex, color.name, color.extra_colors, color.effect_type)}
            class={`w-6 h-6 rounded border-2 transition-all hover:scale-110 hover:z-20 relative group ${
              isSelected(color.hex)
                ? 'border-bambu-green ring-1 ring-bambu-green/30 scale-110'
                : 'border-bambu-dark-tertiary'
            }`}
            use:styles={swatchStyle(color.hex)}
            title={color.manufacturer && color.material
              ? `${color.name} (${color.manufacturer} — ${color.material})`
              : color.manufacturer
                ? `${color.name} (${color.manufacturer})`
                : color.name}
          >
            <span
              class="absolute -bottom-7 left-1/2 -translate-x-1/2 px-2 py-0.5 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded text-xs whitespace-nowrap opacity-0 group-hover:opacity-100 transition-opacity pointer-events-none z-20 shadow-lg text-white"
            >
              {color.manufacturer && color.material
                ? `${color.name} (${color.manufacturer} — ${color.material})`
                : color.manufacturer
                  ? `${color.name} (${color.manufacturer})`
                  : color.name}
            </span>
          </button>
        {/each}
        {#if catalogSearchResults.length === 0}<p class="text-sm text-bambu-gray py-1">
            {t('inventory.noColorsFound')}
          </p>{/if}
      </div>
    </div>{:else}<div class="space-y-1.5">
      <div class="flex items-center justify-between text-xs text-bambu-gray">
        <span
          >{colorSearch
            ? t('inventory.searchResults')
            : showAllColors
              ? t('inventory.allColors')
              : t('inventory.commonColors')}</span
        >
        {#if !colorSearch}<button
            type="button"
            onclick={() => (showAllColors = !showAllColors)}
            class="flex items-center gap-1 hover:text-white transition-colors"
          >
            {#if showAllColors}{t('inventory.showLess')} <ChevronUp class="w-3 h-3" />{:else}{t(
                'inventory.showAll',
              )}
              <ChevronDown class="w-3 h-3" />{/if}
          </button>{/if}
      </div>
      <div class="flex flex-wrap gap-1.5">
        {#each filteredFallbackColors as color (color)}
          <button
            type="button"
            onclick={() => selectColor(color.hex, color.name)}
            class={`w-6 h-6 rounded border-2 transition-all hover:scale-110 hover:z-20 relative group ${
              isSelected(color.hex)
                ? 'border-bambu-green ring-1 ring-bambu-green/30 scale-110'
                : 'border-bambu-dark-tertiary'
            }`}
            use:styles={swatchStyle(color.hex)}
            title={color.name}
          >
            <span
              class="absolute -bottom-7 left-1/2 -translate-x-1/2 px-2 py-0.5 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded text-xs whitespace-nowrap opacity-0 group-hover:opacity-100 transition-opacity pointer-events-none z-20 shadow-lg text-white"
            >
              {color.name}
            </span>
          </button>
        {/each}
        {#if filteredFallbackColors.length === 0}<p class="text-sm text-bambu-gray py-1">
            {t('inventory.noColorsFound')}
          </p>{/if}
      </div>
    </div>{/if}

  <div class="grid grid-cols-2 gap-3">
    <div>
      <label for="spool-color-name" class="block text-sm font-medium text-bambu-gray mb-1"
        >{t('inventory.colorName')}</label
      >
      <input
        id="spool-color-name"
        type="text"
        class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white text-sm placeholder:text-bambu-gray/50 focus:outline-none focus:border-bambu-green"
        placeholder={t('inventory.colorNamePlaceholder')}
        value={formData.color_name}
        oninput={(e) => updateField('color_name', e.currentTarget.value)}
      />
    </div>
    <div>
      <label for="spool-hex-color" class="block text-sm font-medium text-bambu-gray mb-1"
        >{t('inventory.hexColor')}</label
      >
      <div class="flex gap-2">
        <div class="relative flex-1">
          <span class="absolute left-3 top-1/2 -translate-y-1/2 text-bambu-gray">#</span>
          <input
            id="spool-hex-color"
            type="text"
            class="w-full pl-7 pr-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white text-sm font-mono uppercase focus:outline-none focus:border-bambu-green"
            placeholder="RRGGBB"
            value={hexDraft.toUpperCase()}
            oninput={(e) => {
              // Sanitize: drop `#`, non-hex chars, uppercase. Accept up to
              // 8 chars so power users can type an alpha byte (e.g.
              // `00000000` for transparent / `00FF00FF` for opaque) —
              // #1545. The Clear preset button covers the common case; the
              // input handles arbitrary alphas. Draft holds 0–8 chars; we
              // commit when the value is a complete 6-char (alpha defaults
              // to FF) or 8-char hex, preserving the #1055/#1407
              // invariants.
              const sanitized = e.currentTarget.value
                .replace('#', '')
                .replace(/[^0-9A-Fa-f]/g, '')
                .toUpperCase();
              const next = sanitized.length > 8 ? sanitized.substring(0, 8) : sanitized;
              hexDraft = next;
              if (next.length === 6) {
                updateField('rgba', next + 'FF');
              } else if (next.length === 8) {
                updateField('rgba', next);
              }
            }}
            onblur={() => {
              // User left the field with a partial value — pad RGB to 6
              // chars (alpha defaults to FF) and commit so the form state
              // always carries a valid rgba when submitted. 7-char drafts
              // (RGB + 1 alpha digit) pad the alpha nibble to 0 to reach
              // a complete 8-char hex.
              if (hexDraft.length === 7) {
                const padded = hexDraft + '0';
                hexDraft = padded;
                updateField('rgba', padded);
              } else if (hexDraft.length > 0 && hexDraft.length < 6) {
                const padded = hexDraft.padEnd(6, '0');
                hexDraft = padded;
                updateField('rgba', padded + 'FF');
              }
            }}
          />
        </div>
        <input
          type="color"
          class="w-11 h-[38px] rounded-lg cursor-pointer border border-bambu-dark-tertiary shrink-0 bg-transparent"
          value={`#${currentHex}`}
          oninput={(e) => {
            const hex = e.currentTarget.value.replace('#', '').toUpperCase();
            updateField('rgba', hex + 'FF');
          }}
          aria-label={t('inventory.pickColor')}
          title={t('inventory.pickColor')}
        />
      </div>
    </div>
  </div>

  <div class="grid grid-cols-1 sm:grid-cols-2 gap-3 pt-2 border-t border-bambu-dark-tertiary/50">
    <div>
      <label for="spool-extra-colors" class="block text-sm font-medium text-bambu-gray mb-1">
        {t('inventory.extraColorsLabel')}
      </label>
      <input
        id="spool-extra-colors"
        type="text"
        class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white text-sm font-mono placeholder:text-bambu-gray/50 focus:outline-none focus:border-bambu-green"
        placeholder={t('inventory.extraColorsPlaceholder')}
        value={extraColorsDraft}
        oninput={(e) => commitExtraColors(e.currentTarget.value)}
        data-testid="extra-colors-input"
      />
      {#if extraColorsErrors.length > 0}<p class="text-xs text-red-700 dark:text-red-400 mt-1">
          {t('inventory.extraColorsInvalid', { tokens: extraColorsErrors.join(', ') })}
        </p>{/if}
      {#if !extraColorsErrors.length}<p class="text-xs text-bambu-gray/70 mt-1">
          {t('inventory.extraColorsHint')}
        </p>{/if}
    </div>
    <div>
      <label
        for="spool-color-effect"
        class="block text-sm font-medium text-bambu-gray mb-1 flex items-center gap-1.5"
      >
        <Sparkles class="w-3.5 h-3.5" />
        {t('inventory.colorEffectLabel')}
      </label>
      <div class="flex gap-2 items-stretch">
        <select
          id="spool-color-effect"
          class="flex-1 px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white text-sm focus:outline-none focus:border-bambu-green"
          value={formData.effect_type}
          onchange={(e) => updateField('effect_type', e.currentTarget.value)}
          data-testid="effect-type-select"
        >
          {#each FILAMENT_EFFECT_OPTIONS as opt (opt.value || 'none')}
            <option value={opt.value}>
              {t(opt.labelKey)}
            </option>
          {/each}
        </select>
        <FilamentSwatch
          rgba={formData.rgba}
          extraColors={formData.extra_colors}
          effectType={formData.effect_type}
          subtype={formData.subtype}
          effectSize="preview"
          className="w-10 h-10"
          shape="square"
        />
      </div>
    </div>
  </div>
</div>
