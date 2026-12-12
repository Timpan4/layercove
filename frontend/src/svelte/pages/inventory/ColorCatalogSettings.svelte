<script lang="ts">
  import {
    Palette,
    Plus,
    Trash2,
    RotateCcw,
    Loader2,
    Pencil,
    Check,
    X,
    Search,
    Download,
    Upload,
    Cloud,
  } from '@lucide/svelte';
  import { api, getAuthToken, type ColorCatalogEntry } from '../../../api/client';
  import Card from './Card.svelte';
  import CardHeader from './CardHeader.svelte';
  import CardContent from './CardContent.svelte';
  import ConfirmModal from './ConfirmModal.svelte';
  import FilamentSwatch from './FilamentSwatch.svelte';
  import { FILAMENT_EFFECT_OPTIONS } from '../../../components/filamentSwatchHelpers';
  import { showToast } from '../../toast.svelte';

  import { t as translations } from '../../i18n';

  const t = $derived($translations);
  let catalog = $state.raw<ColorCatalogEntry[]>([]);
  let loading = $state.raw(true);
  let search = $state.raw('');
  let filterManufacturer = $state.raw<string>('');
  let fileInputRef = $state.raw<HTMLInputElement | null>(null);
  // Add/Edit form state
  let showAddForm = $state.raw(false);
  let editingId = $state.raw<number | null>(null);
  let formManufacturer = $state.raw('');
  let formColorName = $state.raw('');
  let formHexColor = $state.raw('#FFFFFF');
  let formMaterial = $state.raw('');
  let formExtraColors = $state.raw('');
  let formEffectType = $state.raw('');
  let saving = $state.raw(false);
  // Selection state
  let selectedIds = $state.raw<Set<number>>(new Set());
  let showBulkDeleteConfirm = $state.raw(false);
  // Sync state
  let syncing = $state.raw(false);
  let syncProgress = $state.raw<{ fetched: number; total: number } | null>(null);
  // Confirmation modals
  let deleteEntry = $state.raw<ColorCatalogEntry | null>(null);
  let showResetConfirm = $state.raw(false);
  const loadCatalog = async () => {
    try {
      const entries = await api.getColorCatalog();
      catalog = entries;
    } catch {
      showToast(t('settings.colorCatalog.loadFailed'), 'error');
    } finally {
      loading = false;
    }
  };
  $effect(() => {
    loadCatalog();
  });
  const manufacturers = $derived([...new Set(catalog.map((e) => e.manufacturer))].sort());
  const filteredCatalog = $derived(
    catalog.filter((entry) => {
      const matchesSearch =
        search === '' ||
        entry.manufacturer.toLowerCase().includes(search.toLowerCase()) ||
        entry.color_name.toLowerCase().includes(search.toLowerCase()) ||
        (entry.material?.toLowerCase().includes(search.toLowerCase()) ?? false);
      const matchesManufacturer = filterManufacturer === '' || entry.manufacturer === filterManufacturer;
      return matchesSearch && matchesManufacturer;
    }),
  );
  const resetForm = () => {
    formManufacturer = '';
    formColorName = '';
    formHexColor = '#FFFFFF';
    formMaterial = '';
    formExtraColors = '';
    formEffectType = '';
  };
  const handleAdd = async () => {
    if (!formManufacturer.trim() || !formColorName.trim() || !formHexColor) {
      showToast(t('settings.colorCatalog.fieldsRequired'), 'error');
      return;
    }
    saving = true;
    try {
      const entry = await api.addColorEntry({
        manufacturer: formManufacturer.trim(),
        color_name: formColorName.trim(),
        hex_color: formHexColor,
        material: formMaterial.trim() || null,
        extra_colors: formExtraColors.trim() || null,
        effect_type: formEffectType.trim() || null,
      });
      catalog = [...catalog, entry].sort(
        (a, b) =>
          a.manufacturer.localeCompare(b.manufacturer) ||
          (a.material || '').localeCompare(b.material || '') ||
          a.color_name.localeCompare(b.color_name),
      );
      showAddForm = false;
      resetForm();
      showToast(t('settings.colorCatalog.colorAdded'), 'success');
    } catch {
      showToast(t('settings.colorCatalog.addFailed'), 'error');
    } finally {
      saving = false;
    }
  };
  const startEdit = (entry: ColorCatalogEntry) => {
    editingId = entry.id;
    formManufacturer = entry.manufacturer;
    formColorName = entry.color_name;
    formHexColor = entry.hex_color;
    formMaterial = entry.material || '';
    formExtraColors = entry.extra_colors || '';
    formEffectType = entry.effect_type || '';
  };
  const cancelEdit = () => {
    editingId = null;
    resetForm();
  };
  const handleUpdate = async (id: number) => {
    if (!formManufacturer.trim() || !formColorName.trim() || !formHexColor) {
      showToast(t('settings.colorCatalog.fieldsRequired'), 'error');
      return;
    }
    saving = true;
    try {
      const updated = await api.updateColorEntry(id, {
        manufacturer: formManufacturer.trim(),
        color_name: formColorName.trim(),
        hex_color: formHexColor,
        material: formMaterial.trim() || null,
        extra_colors: formExtraColors.trim() || null,
        effect_type: formEffectType.trim() || null,
      });
      catalog = catalog
        .map((e) => (e.id === id ? updated : e))
        .sort(
          (a, b) =>
            a.manufacturer.localeCompare(b.manufacturer) ||
            (a.material || '').localeCompare(b.material || '') ||
            a.color_name.localeCompare(b.color_name),
        );
      editingId = null;
      resetForm();
      showToast(t('settings.colorCatalog.colorUpdated'), 'success');
    } catch {
      showToast(t('settings.colorCatalog.updateFailed'), 'error');
    } finally {
      saving = false;
    }
  };
  const handleDelete = async () => {
    if (!deleteEntry) return;
    const deletedId = deleteEntry.id;
    try {
      await api.deleteColorEntry(deleteEntry.id);
      catalog = catalog.filter((e) => e.id !== deletedId);
      showToast(t('settings.colorCatalog.colorDeleted'), 'success');
    } catch {
      showToast(t('settings.colorCatalog.deleteFailed'), 'error');
    } finally {
      deleteEntry = null;
    }
  };
  const handleReset = async () => {
    showResetConfirm = false;
    loading = true;
    try {
      await api.resetColorCatalog();
      await loadCatalog();
      showToast(t('settings.colorCatalog.resetSuccess'), 'success');
    } catch {
      showToast(t('settings.colorCatalog.resetFailed'), 'error');
      loading = false;
    }
  };
  const handleSync = async () => {
    syncing = true;
    syncProgress = null;
    try {
      const headers: Record<string, string> = {};
      const token = getAuthToken();
      if (token) {
        headers['Authorization'] = `Bearer ${token}`;
      }
      const response = await fetch('/api/v1/inventory/colors/sync', { method: 'POST', headers });
      if (!response.ok) throw new Error('Failed to start sync');

      const reader = response.body?.getReader();
      if (!reader) throw new Error('No response body');

      const decoder = new TextDecoder();
      let buffer = '';

      while (true) {
        const { done, value } = await reader.read();
        if (done) break;

        buffer += decoder.decode(value, { stream: true });
        const lines = buffer.split('\n');
        buffer = lines.pop() || '';

        for (const line of lines) {
          if (line.startsWith('data: ')) {
            try {
              const data = JSON.parse(line.slice(6));
              if (data.type === 'progress') {
                syncProgress = { fetched: data.total_fetched, total: data.total_available };
              } else if (data.type === 'complete') {
                if (data.added === 0) {
                  showToast(
                    t('settings.colorCatalog.syncUpToDate', { count: data.total_fetched }),
                    'success',
                  );
                } else {
                  showToast(
                    t('settings.colorCatalog.syncComplete', { added: data.added, skipped: data.skipped }),
                    'success',
                  );
                }
              } else if (data.type === 'error') {
                showToast(`${t('settings.colorCatalog.syncError')}: ${data.error}`, 'error');
              }
            } catch {
              // Ignore parse errors
            }
          }
        }
      }
      await loadCatalog();
    } catch {
      showToast(t('settings.colorCatalog.syncFailed'), 'error');
    } finally {
      syncing = false;
      syncProgress = null;
    }
  };
  const toggleSelect = (id: number) => {
    const next = new Set(selectedIds);
    if (next.has(id)) next.delete(id);
    else next.add(id);
    selectedIds = next;
  };
  const toggleSelectAll = () => {
    if (selectedIds.size === filteredCatalog.length) {
      selectedIds = new Set();
    } else {
      selectedIds = new Set(filteredCatalog.map((e) => e.id));
    }
  };
  const handleBulkDelete = async () => {
    showBulkDeleteConfirm = false;
    if (selectedIds.size === 0) return;
    try {
      const result = await api.bulkDeleteColorEntries([...selectedIds]);
      catalog = catalog.filter((e) => !selectedIds.has(e.id));
      selectedIds = new Set();
      showToast(t('settings.colorCatalog.bulkDeleted', { count: result.deleted }), 'success');
    } catch {
      showToast(t('settings.colorCatalog.bulkDeleteFailed'), 'error');
    }
  };
  const handleExport = () => {
    const exportData = catalog.map(
      ({ manufacturer, color_name, hex_color, material, extra_colors, effect_type }) => ({
        manufacturer,
        color_name,
        hex_color,
        material,
        extra_colors,
        effect_type,
      }),
    );
    const blob = new Blob([JSON.stringify(exportData, null, 2)], { type: 'application/json' });
    const url = URL.createObjectURL(blob);
    const a = document.createElement('a');
    a.href = url;
    a.download = 'color-catalog.json';
    document.body.appendChild(a);
    a.click();
    document.body.removeChild(a);
    URL.revokeObjectURL(url);
    showToast(t('settings.colorCatalog.exported', { count: catalog.length }), 'success');
  };
  const handleImport = async (e: Event & { currentTarget: HTMLInputElement }) => {
    const file = e.currentTarget.files?.[0];
    if (!file) return;
    try {
      const text = await file.text();
      const data = JSON.parse(text) as Array<{
        manufacturer: string;
        color_name: string;
        hex_color: string;
        material?: string | null;
        extra_colors?: string | null;
        effect_type?: string | null;
      }>;
      if (!Array.isArray(data)) throw new Error('Invalid format');

      let added = 0;
      let skipped = 0;
      for (const item of data) {
        if (!item.manufacturer || !item.color_name || !item.hex_color) {
          skipped++;
          continue;
        }
        const exists = catalog.some(
          (c) =>
            c.manufacturer.toLowerCase() === item.manufacturer.toLowerCase() &&
            c.color_name.toLowerCase() === item.color_name.toLowerCase() &&
            (c.material || '').toLowerCase() === (item.material || '').toLowerCase(),
        );
        if (exists) {
          skipped++;
          continue;
        }
        try {
          const entry = await api.addColorEntry({
            manufacturer: item.manufacturer,
            color_name: item.color_name,
            hex_color: item.hex_color,
            material: item.material || null,
            extra_colors: item.extra_colors || null,
            effect_type: item.effect_type || null,
          });
          catalog = [...catalog, entry].sort(
            (a, b) =>
              a.manufacturer.localeCompare(b.manufacturer) ||
              (a.material || '').localeCompare(b.material || '') ||
              a.color_name.localeCompare(b.color_name),
          );
          added++;
        } catch {
          skipped++;
        }
      }
      showToast(t('settings.colorCatalog.imported', { added, skipped }), 'success');
    } catch {
      showToast(t('settings.colorCatalog.importFailed'), 'error');
    }
    if (fileInputRef) fileInputRef.value = '';
  };
</script>

<Card id="card-color-catalog">
  <CardHeader>
    <div class="flex items-center gap-2 mb-3">
      <Palette class="w-5 h-5 text-bambu-gray" />
      <h2 class="text-lg font-semibold text-white">{t('settings.colorCatalog.title')}</h2>
      <span class="text-sm text-bambu-gray">({catalog.length})</span>
    </div>
    <div class="flex items-center gap-2 flex-wrap">
      <button
        onclick={handleExport}
        class="px-3 py-1.5 text-sm bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-bambu-gray hover:text-white transition-colors flex items-center gap-1.5"
      >
        <Download class="w-4 h-4" />
        <span class="hidden sm:inline">{t('common.export')}</span>
      </button>
      <button
        onclick={() => fileInputRef?.click()}
        class="px-3 py-1.5 text-sm bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-bambu-gray hover:text-white transition-colors flex items-center gap-1.5"
      >
        <Upload class="w-4 h-4" />
        <span class="hidden sm:inline">{t('common.import')}</span>
      </button>
      <input bind:this={fileInputRef} type="file" accept=".json" class="hidden" onchange={handleImport} />
      <button
        onclick={handleSync}
        disabled={syncing}
        class="px-3 py-1.5 text-sm bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-bambu-gray hover:text-white transition-colors flex items-center gap-1.5"
        title={t('settings.colorCatalog.syncTooltip')}
      >
        {#if syncing}<Loader2 class="w-4 h-4 animate-spin" />{:else}<Cloud class="w-4 h-4" />{/if}
        <span class="hidden sm:inline">
          {syncing
            ? syncProgress
              ? `${Math.min(syncProgress.fetched, syncProgress.total)} / ${syncProgress.total}`
              : t('settings.colorCatalog.starting')
            : t('settings.colorCatalog.sync')}
        </span>
      </button>
      <button
        onclick={() => (showResetConfirm = true)}
        class="px-3 py-1.5 text-sm bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-bambu-gray hover:text-white transition-colors flex items-center gap-1.5"
      >
        <RotateCcw class="w-4 h-4" />
        <span class="hidden sm:inline">{t('common.reset')}</span>
      </button>
      <button
        onclick={() => (showAddForm = true)}
        class="px-3 py-1.5 text-sm bg-bambu-green text-white rounded-lg hover:bg-bambu-green/80 transition-colors flex items-center gap-1.5"
      >
        <Plus class="w-4 h-4" />
        <span class="hidden sm:inline">{t('common.add')}</span>
      </button>
    </div>
    {#if selectedIds.size > 0}<div
        class="flex items-center gap-2 mt-2 px-3 py-2 bg-red-50 dark:bg-red-500/10 border border-red-300 dark:border-red-500/30 rounded-lg"
      >
        <span class="text-sm text-red-700 dark:text-red-400">
          {t('settings.colorCatalog.selectedCount', { count: selectedIds.size })}
        </span>
        <button
          onclick={() => (showBulkDeleteConfirm = true)}
          class="ml-auto px-3 py-1.5 text-sm bg-red-500 text-white rounded-lg hover:bg-red-600 transition-colors flex items-center gap-1.5"
        >
          <Trash2 class="w-4 h-4" />
          {t('settings.colorCatalog.deleteSelected')}
        </button>
        <button
          onclick={() => (selectedIds = new Set())}
          class="px-3 py-1.5 text-sm text-bambu-gray hover:text-white transition-colors"
        >
          {t('common.cancel')}
        </button>
      </div>{/if}
  </CardHeader>
  <CardContent className="space-y-4">
    <p class="text-sm text-bambu-gray">
      {t('settings.colorCatalog.description')}
    </p>

    <div class="flex gap-2 flex-wrap">
      <div class="relative flex-1 min-w-[200px]">
        <Search class="absolute left-3 top-1/2 -translate-y-1/2 w-4 h-4 text-bambu-gray" />
        <input
          type="text"
          class="w-full pl-10 pr-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white placeholder-bambu-gray focus:border-bambu-green focus:outline-none"
          placeholder={t('settings.colorCatalog.searchColors')}
          value={search}
          oninput={(e) => (search = e.currentTarget.value)}
        />
      </div>
      <select
        class="px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none"
        value={filterManufacturer}
        onchange={(e) => (filterManufacturer = e.currentTarget.value)}
      >
        <option value="">{t('settings.colorCatalog.allManufacturers')}</option>
        {#each manufacturers as m (m)}
          <option value={m}>{m}</option>
        {/each}
      </select>
    </div>

    {#if showAddForm}<div class="p-4 bg-bambu-dark rounded-lg border border-bambu-dark-tertiary">
        <h3 class="text-sm font-medium text-white mb-3">{t('settings.colorCatalog.addNewColor')}</h3>
        <div class="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-5 gap-2 items-end">
          <input
            type="text"
            class="px-3 py-2 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg text-white placeholder-bambu-gray focus:border-bambu-green focus:outline-none"
            placeholder={t('settings.colorCatalog.manufacturer')}
            value={formManufacturer}
            oninput={(e) => (formManufacturer = e.currentTarget.value)}
          />
          <input
            type="text"
            class="px-3 py-2 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg text-white placeholder-bambu-gray focus:border-bambu-green focus:outline-none"
            placeholder={t('settings.colorCatalog.colorName')}
            value={formColorName}
            oninput={(e) => (formColorName = e.currentTarget.value)}
          />
          <div class="flex items-center gap-2">
            <input
              type="color"
              class="w-20 h-10 rounded cursor-pointer border border-bambu-dark-tertiary"
              value={formHexColor}
              oninput={(e) => (formHexColor = e.currentTarget.value)}
            />
            <input
              type="text"
              class="w-32 px-3 py-2 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg text-white placeholder-bambu-gray focus:border-bambu-green focus:outline-none"
              placeholder="#FFFFFF"
              value={formHexColor}
              oninput={(e) => (formHexColor = e.currentTarget.value)}
            />
          </div>
          <div class="flex items-center gap-1">
            <input
              type="text"
              class="flex-1 max-w-lg min-w-[200px] px-3 py-2 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg text-white placeholder-bambu-gray focus:border-bambu-green focus:outline-none"
              placeholder={t('settings.colorCatalog.materialOptional')}
              value={formMaterial}
              oninput={(e) => (formMaterial = e.currentTarget.value)}
            />
            <button
              onclick={handleAdd}
              disabled={saving}
              class="w-24 px-3 py-2 bg-bambu-green text-white rounded-lg hover:bg-bambu-green/80 flex items-center justify-center gap-3"
            >
              {#if saving}<Loader2 class="w-4 h-4 animate-spin" />{:else}<Check class="w-4 h-4" />{/if}
              {t('common.add')}
            </button>
            <button
              onclick={() => {
                showAddForm = false;
                resetForm();
              }}
              class="p-2 ml-2 rounded-lg text-bambu-gray hover:text-white hover:bg-bambu-dark-tertiary"
            >
              <X class="w-4 h-4" />
            </button>
          </div>
        </div>

        <div class="grid grid-cols-1 sm:grid-cols-2 gap-2 mt-2">
          <input
            type="text"
            class="px-3 py-2 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg text-white text-sm font-mono placeholder-bambu-gray focus:border-bambu-green focus:outline-none"
            placeholder={t('inventory.extraColorsPlaceholder')}
            value={formExtraColors}
            oninput={(e) => (formExtraColors = e.currentTarget.value)}
          />
          <select
            class="px-3 py-2 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg text-white text-sm focus:border-bambu-green focus:outline-none"
            value={formEffectType}
            onchange={(e) => (formEffectType = e.currentTarget.value)}
          >
            {#each FILAMENT_EFFECT_OPTIONS as opt (opt.value || 'none')}
              <option value={opt.value}>
                {t(opt.labelKey)}
              </option>
            {/each}
          </select>
        </div>
      </div>{/if}

    {#if search || filterManufacturer}<div class="text-xs text-bambu-gray">
        {t('settings.colorCatalog.showing', { filtered: filteredCatalog.length, total: catalog.length })}
      </div>{/if}

    {#if loading}<div class="flex items-center justify-center py-8 text-bambu-gray">
        <Loader2 class="w-5 h-5 animate-spin mr-2" />
        {t('common.loading')}
      </div>{:else}<div class="max-h-[600px] overflow-auto border border-bambu-dark-tertiary rounded-lg">
        <table class="w-full text-sm">
          <thead class="bg-bambu-dark sticky top-0">
            <tr>
              <th class="px-2 py-2 w-10">
                <input
                  type="checkbox"
                  checked={filteredCatalog.length > 0 && selectedIds.size === filteredCatalog.length}
                  onchange={toggleSelectAll}
                  class="w-4 h-4 accent-bambu-green cursor-pointer"
                />
              </th>
              <th class="px-3 py-2 text-left text-bambu-gray font-medium w-12"></th>
              <th class="px-3 py-2 text-left text-bambu-gray font-medium"
                >{t('settings.colorCatalog.manufacturer')}</th
              >
              <th class="px-3 py-2 text-left text-bambu-gray font-medium">{t('inventory.material')}</th>
              <th class="px-3 py-2 text-left text-bambu-gray font-medium"
                >{t('settings.colorCatalog.colorName')}</th
              >
              <th class="px-3 py-2 text-left text-bambu-gray font-medium w-24"
                >{t('settings.colorCatalog.hex')}</th
              >
              <th class="px-3 py-2 w-16"></th>
            </tr>
          </thead>
          <tbody>
            {#if filteredCatalog.length === 0}<tr>
                <td colspan={7} class="px-3 py-8 text-center text-bambu-gray">
                  {search || filterManufacturer
                    ? t('settings.colorCatalog.noMatch')
                    : t('settings.colorCatalog.empty')}
                </td>
              </tr>{:else}{#each filteredCatalog as entry (entry.id)}
                <tr
                  class={`border-t border-bambu-dark-tertiary hover:bg-bambu-dark ${selectedIds.has(entry.id) ? 'bg-bambu-dark' : ''}`}
                >
                  {#if editingId === entry.id}
                    <td class="px-2 py-2">
                      <input
                        type="checkbox"
                        checked={selectedIds.has(entry.id)}
                        onchange={() => toggleSelect(entry.id)}
                        class="w-4 h-4 accent-bambu-green cursor-pointer"
                      />
                    </td>
                    <td class="px-3 py-2">
                      <input
                        type="color"
                        class="w-8 h-8 rounded cursor-pointer border border-bambu-dark-tertiary"
                        value={formHexColor}
                        oninput={(e) => (formHexColor = e.currentTarget.value)}
                      />
                    </td>
                    <td class="px-3 py-2">
                      <input
                        type="text"
                        class="w-full px-2 py-1 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded text-white text-sm focus:border-bambu-green focus:outline-none"
                        value={formManufacturer}
                        oninput={(e) => (formManufacturer = e.currentTarget.value)}
                      />
                    </td>
                    <td class="px-3 py-2">
                      <input
                        type="text"
                        class="w-full px-2 py-1 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded text-white text-sm focus:border-bambu-green focus:outline-none"
                        value={formMaterial}
                        oninput={(e) => (formMaterial = e.currentTarget.value)}
                      />
                    </td>
                    <td class="px-3 py-2">
                      <input
                        type="text"
                        class="w-full px-2 py-1 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded text-white text-sm focus:border-bambu-green focus:outline-none"
                        value={formColorName}
                        oninput={(e) => (formColorName = e.currentTarget.value)}
                      />
                    </td>
                    <td class="px-3 py-2">
                      <input
                        type="text"
                        class="w-full px-2 py-1 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded text-white text-sm focus:border-bambu-green focus:outline-none"
                        value={formHexColor}
                        oninput={(e) => (formHexColor = e.currentTarget.value)}
                      />
                    </td>
                    <td class="px-3 py-2">
                      <div class="flex justify-end gap-1">
                        <button
                          onclick={() => handleUpdate(entry.id)}
                          disabled={saving}
                          class="p-1.5 rounded hover:bg-green-500/20 text-green-500"
                        >
                          {#if saving}<Loader2 class="w-4 h-4 animate-spin" />{:else}<Check
                              class="w-4 h-4"
                            />{/if}
                        </button>
                        <button
                          onclick={cancelEdit}
                          class="p-1.5 rounded hover:bg-bambu-dark-tertiary text-bambu-gray"
                        >
                          <X class="w-4 h-4" />
                        </button>
                      </div>
                    </td>
                  {:else}
                    <td class="px-2 py-2">
                      <input
                        type="checkbox"
                        checked={selectedIds.has(entry.id)}
                        onchange={() => toggleSelect(entry.id)}
                        class="w-4 h-4 accent-bambu-green cursor-pointer"
                      />
                    </td>
                    <td class="px-3 py-2">
                      <FilamentSwatch
                        rgba={entry.hex_color.replace(/^#/, '') + (entry.hex_color.length === 7 ? 'FF' : '')}
                        extraColors={entry.extra_colors}
                        effectType={entry.effect_type}
                        className="w-8 h-8"
                        shape="square"
                        title={entry.hex_color}
                        effectSize="table"
                      />
                    </td>
                    <td class="px-3 py-2 text-white">{entry.manufacturer}</td>
                    <td class="px-3 py-2 text-bambu-gray">{entry.material || '-'}</td>
                    <td class="px-3 py-2 text-white">{entry.color_name}</td>
                    <td class="px-3 py-2 font-mono text-xs text-bambu-gray">{entry.hex_color}</td>
                    <td class="px-3 py-2">
                      <div class="flex justify-end gap-1">
                        <button
                          onclick={() => startEdit(entry)}
                          class="p-1.5 rounded hover:bg-bambu-dark-tertiary text-bambu-gray hover:text-white"
                        >
                          <Pencil class="w-4 h-4" />
                        </button>
                        <button
                          onclick={() => (deleteEntry = entry)}
                          class="p-1.5 rounded bg-red-500/10 hover:bg-red-500/20 text-red-500"
                        >
                          <Trash2 class="w-4 h-4" />
                        </button>
                      </div>
                    </td>
                  {/if}
                </tr>
                {#if editingId === entry.id}<tr class="border-t border-bambu-dark-tertiary/50 bg-bambu-dark">
                    <td colspan={2}></td>
                    <td class="px-3 py-2" colspan={2}>
                      <input
                        type="text"
                        class="w-full px-2 py-1 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded text-white text-sm font-mono focus:border-bambu-green focus:outline-none"
                        placeholder={t('inventory.extraColorsPlaceholder')}
                        value={formExtraColors}
                        oninput={(e) => (formExtraColors = e.currentTarget.value)}
                      />
                    </td>
                    <td class="px-3 py-2" colspan={2}>
                      <select
                        class="w-full px-2 py-1 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded text-white text-sm focus:border-bambu-green focus:outline-none"
                        value={formEffectType}
                        onchange={(e) => (formEffectType = e.currentTarget.value)}
                      >
                        {#each FILAMENT_EFFECT_OPTIONS as opt (opt.value || 'none')}
                          <option value={opt.value}>
                            {t(opt.labelKey)}
                          </option>
                        {/each}
                      </select>
                    </td>
                    <td></td>
                  </tr>{/if}
              {/each}{/if}
          </tbody>
        </table>
      </div>{/if}
  </CardContent>

  {#if deleteEntry}<ConfirmModal
      title={t('settings.colorCatalog.deleteColor')}
      message={t('settings.colorCatalog.deleteConfirm', {
        name: `${deleteEntry.manufacturer} - ${deleteEntry.color_name}`,
      })}
      confirmText={t('common.delete')}
      variant="danger"
      onConfirm={handleDelete}
      onCancel={() => (deleteEntry = null)}
    />{/if}

  {#if showBulkDeleteConfirm}<ConfirmModal
      title={t('settings.colorCatalog.deleteSelected')}
      message={t('settings.colorCatalog.bulkDeleteConfirm', { count: selectedIds.size })}
      confirmText={t('common.delete')}
      variant="danger"
      onConfirm={handleBulkDelete}
      onCancel={() => (showBulkDeleteConfirm = false)}
    />{/if}

  {#if showResetConfirm}<ConfirmModal
      title={t('settings.colorCatalog.resetCatalog')}
      message={t('settings.colorCatalog.resetConfirm')}
      confirmText={t('common.reset')}
      variant="danger"
      onConfirm={handleReset}
      onCancel={() => (showResetConfirm = false)}
    />{/if}
</Card>
