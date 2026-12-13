<script lang="ts">
  import {
    Database,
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
  } from '@lucide/svelte';
  import { api, type SpoolCatalogEntry } from '../../../api/client';
  import Card from './Card.svelte';
  import CardHeader from './CardHeader.svelte';
  import CardContent from './CardContent.svelte';
  import ConfirmModal from './ConfirmModal.svelte';
  import { showToast } from '../../toast.svelte';

  import { t as translations } from '../../i18n';

  const t = $derived($translations);
  let catalog = $state.raw<SpoolCatalogEntry[]>([]);
  let loading = $state.raw(true);
  let search = $state.raw('');
  let fileInputRef = $state.raw<HTMLInputElement | null>(null);
  // Add/Edit form state
  let showAddForm = $state.raw(false);
  let editingId = $state.raw<number | null>(null);
  let formName = $state.raw('');
  let formWeight = $state.raw('');
  let saving = $state.raw(false);
  // Selection state
  let selectedIds = $state.raw<Set<number>>(new Set());
  let showBulkDeleteConfirm = $state.raw(false);
  // Confirmation modals
  let deleteEntry = $state.raw<SpoolCatalogEntry | null>(null);
  let showResetConfirm = $state.raw(false);
  const loadCatalog = async () => {
    try {
      const entries = await api.getSpoolCatalog();
      catalog = entries;
    } catch (err) {
      console.error('SpoolCatalogSettings.loadCatalog failed:', err);
      showToast(t('settings.catalog.loadFailed'), 'error');
    } finally {
      loading = false;
    }
  };
  $effect(() => {
    loadCatalog();
  });
  const filteredCatalog = $derived(
    catalog.filter((entry) => entry.name.toLowerCase().includes(search.toLowerCase())),
  );
  const handleAdd = async () => {
    if (!formName.trim() || !formWeight) {
      showToast(t('settings.catalog.nameWeightRequired'), 'error');
      return;
    }
    saving = true;
    try {
      const entry = await api.addCatalogEntry({ name: formName.trim(), weight: parseInt(formWeight) });
      catalog = [...catalog, entry].sort((a, b) => a.name.localeCompare(b.name));
      showAddForm = false;
      formName = '';
      formWeight = '';
      showToast(t('settings.catalog.entryAdded'), 'success');
    } catch (err) {
      console.error('SpoolCatalogSettings.handleAdd failed:', err);
      showToast(t('settings.catalog.addFailed'), 'error');
    } finally {
      saving = false;
    }
  };
  const startEdit = (entry: SpoolCatalogEntry) => {
    editingId = entry.id;
    formName = entry.name;
    formWeight = entry.weight.toString();
  };
  const cancelEdit = () => {
    editingId = null;
    formName = '';
    formWeight = '';
  };
  const handleUpdate = async (id: number) => {
    if (!formName.trim() || !formWeight) {
      showToast(t('settings.catalog.nameWeightRequired'), 'error');
      return;
    }
    saving = true;
    try {
      const updated = await api.updateCatalogEntry(id, {
        name: formName.trim(),
        weight: parseInt(formWeight),
      });
      catalog = catalog.map((e) => (e.id === id ? updated : e)).sort((a, b) => a.name.localeCompare(b.name));
      editingId = null;
      formName = '';
      formWeight = '';
      showToast(t('settings.catalog.entryUpdated'), 'success');
    } catch (err) {
      console.error('SpoolCatalogSettings.handleUpdate failed:', err);
      showToast(t('settings.catalog.updateFailed'), 'error');
    } finally {
      saving = false;
    }
  };
  const handleDelete = async () => {
    if (!deleteEntry) return;
    const deletedId = deleteEntry.id;
    try {
      await api.deleteCatalogEntry(deleteEntry.id);
      catalog = catalog.filter((e) => e.id !== deletedId);
      showToast(t('settings.catalog.entryDeleted'), 'success');
    } catch (err) {
      console.error('SpoolCatalogSettings.handleDelete failed:', err);
      showToast(t('settings.catalog.deleteFailed'), 'error');
    } finally {
      deleteEntry = null;
    }
  };
  const handleReset = async () => {
    showResetConfirm = false;
    loading = true;
    try {
      await api.resetSpoolCatalog();
      await loadCatalog();
      showToast(t('settings.catalog.resetSuccess'), 'success');
    } catch (err) {
      console.error('SpoolCatalogSettings.handleReset failed:', err);
      showToast(t('settings.catalog.resetFailed'), 'error');
      loading = false;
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
      const result = await api.bulkDeleteCatalogEntries([...selectedIds]);
      catalog = catalog.filter((e) => !selectedIds.has(e.id));
      selectedIds = new Set();
      showToast(t('settings.catalog.bulkDeleted', { count: result.deleted }), 'success');
    } catch (err) {
      console.error('SpoolCatalogSettings.handleBulkDelete failed:', err);
      showToast(t('settings.catalog.bulkDeleteFailed'), 'error');
    }
  };
  const handleExport = () => {
    const exportData = catalog.map(({ name, weight }) => ({ name, weight }));
    const blob = new Blob([JSON.stringify(exportData, null, 2)], { type: 'application/json' });
    const url = URL.createObjectURL(blob);
    const a = document.createElement('a');
    a.href = url;
    a.download = 'spool-catalog.json';
    document.body.appendChild(a);
    a.click();
    document.body.removeChild(a);
    URL.revokeObjectURL(url);
    showToast(t('settings.catalog.exported', { count: catalog.length }), 'success');
  };
  const handleImport = async (e: Event & { currentTarget: HTMLInputElement }) => {
    const file = e.currentTarget.files?.[0];
    if (!file) return;
    try {
      const text = await file.text();
      const data = JSON.parse(text) as Array<{ name: string; weight: number }>;
      if (!Array.isArray(data)) throw new Error('Invalid format');

      let added = 0;
      let skipped = 0;
      for (const item of data) {
        if (!item.name || typeof item.weight !== 'number') {
          skipped++;
          continue;
        }
        const exists = catalog.some((c) => c.name.toLowerCase() === item.name.toLowerCase());
        if (exists) {
          skipped++;
          continue;
        }
        try {
          const entry = await api.addCatalogEntry({ name: item.name, weight: item.weight });
          catalog = [...catalog, entry].sort((a, b) => a.name.localeCompare(b.name));
          added++;
        } catch (err) {
          console.error('SpoolCatalogSettings import item failed:', err);
          skipped++;
        }
      }
      showToast(t('settings.catalog.imported', { added, skipped }), 'success');
    } catch (err) {
      console.error('SpoolCatalogSettings.handleImport failed:', err);
      showToast(t('settings.catalog.importFailed'), 'error');
    }
    if (fileInputRef) fileInputRef.value = '';
  };
</script>

<Card id="card-spool-catalog">
  <CardHeader>
    <div class="flex items-center gap-2 mb-3">
      <Database class="w-5 h-5 text-bambu-gray" />
      <h2 class="text-lg font-semibold text-white">
        {t('settings.catalog.spoolCatalog')}
      </h2>
      <span class="text-sm text-bambu-gray">({catalog.length})</span>
    </div>
    <div class="flex items-center gap-2 flex-wrap">
      <button
        onclick={handleExport}
        class="px-3 py-1.5 text-sm bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-bambu-gray hover:text-white transition-colors flex items-center gap-1.5"
        title={t('settings.catalog.exportTooltip')}
      >
        <Download class="w-4 h-4" />
        <span class="hidden sm:inline">{t('common.export')}</span>
      </button>
      <button
        onclick={() => fileInputRef?.click()}
        class="px-3 py-1.5 text-sm bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-bambu-gray hover:text-white transition-colors flex items-center gap-1.5"
        title={t('settings.catalog.importTooltip')}
      >
        <Upload class="w-4 h-4" />
        <span class="hidden sm:inline">{t('common.import')}</span>
      </button>
      <input bind:this={fileInputRef} type="file" accept=".json" class="hidden" onchange={handleImport} />
      <button
        onclick={() => (showResetConfirm = true)}
        class="px-3 py-1.5 text-sm bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-bambu-gray hover:text-white transition-colors flex items-center gap-1.5"
        title={t('settings.catalog.resetTooltip')}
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
          {t('settings.catalog.selectedCount', { count: selectedIds.size })}
        </span>
        <button
          onclick={() => (showBulkDeleteConfirm = true)}
          class="ml-auto px-3 py-1.5 text-sm bg-red-500 text-white rounded-lg hover:bg-red-600 transition-colors flex items-center gap-1.5"
        >
          <Trash2 class="w-4 h-4" />
          {t('settings.catalog.deleteSelected')}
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
      {t('settings.catalog.spoolCatalogDescription')}
    </p>
    <div class="relative">
      <Search class="absolute left-3 top-1/2 -translate-y-1/2 w-4 h-4 text-bambu-gray" />
      <input
        type="text"
        class="w-full pl-10 pr-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white placeholder-bambu-gray focus:border-bambu-green focus:outline-none"
        placeholder={t('settings.catalog.searchCatalog')}
        value={search}
        oninput={(e) => (search = e.currentTarget.value)}
      />
    </div>
    {#if showAddForm}<div class="p-4 bg-bambu-dark rounded-lg border border-bambu-dark-tertiary">
        <h3 class="text-sm font-medium text-white mb-3">{t('settings.catalog.addNewEntry')}</h3>
        <div class="flex gap-2 items-center">
          <div class="flex-1 min-w-0">
            <input
              type="text"
              class="w-full px-3 py-2 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg text-white placeholder-bambu-gray focus:border-bambu-green focus:outline-none"
              placeholder={t('settings.catalog.namePlaceholder')}
              value={formName}
              oninput={(e) => (formName = e.currentTarget.value)}
            />
          </div>
          <input
            type="number"
            class="w-20 px-3 py-2 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg text-white text-center focus:border-bambu-green focus:outline-none"
            placeholder="g"
            value={formWeight}
            oninput={(e) => (formWeight = e.currentTarget.value)}
          />
          <span class="text-bambu-gray shrink-0">g</span>
          <button
            onclick={handleAdd}
            disabled={saving}
            class="px-3 py-2 bg-bambu-green text-white rounded-lg hover:bg-bambu-green/80 flex items-center gap-1 shrink-0"
          >
            {#if saving}<Loader2 class="w-4 h-4 animate-spin" />{:else}<Check class="w-4 h-4" />{/if}
            {t('common.add')}
          </button>
          <button
            onclick={() => {
              showAddForm = false;
              formName = '';
              formWeight = '';
            }}
            class="p-2 rounded-lg text-bambu-gray hover:text-white hover:bg-bambu-dark-tertiary"
          >
            <X class="w-4 h-4" />
          </button>
        </div>
      </div>{/if}
    {#if loading}<div class="flex items-center justify-center py-8 text-bambu-gray">
        <Loader2 class="w-5 h-5 animate-spin mr-2" />
        {t('common.loading')}
      </div>{:else}<div class="max-h-[600px] overflow-y-auto border border-bambu-dark-tertiary rounded-lg">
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
              <th class="px-4 py-2 text-left text-bambu-gray font-medium">{t('common.name')}</th>
              <th class="px-4 py-2 text-right text-bambu-gray font-medium w-24"
                >{t('settings.catalog.weight')}</th
              >
              <th class="px-4 py-2 text-center text-bambu-gray font-medium w-20"
                >{t('settings.catalog.type')}</th
              >
              <th class="px-4 py-2 w-24"></th>
            </tr>
          </thead>
          <tbody>
            {#if filteredCatalog.length === 0}<tr>
                <td colspan={5} class="px-4 py-8 text-center text-bambu-gray">
                  {search ? t('settings.catalog.noMatch') : t('settings.catalog.empty')}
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
                    <td class="px-4 py-2">
                      <input
                        type="text"
                        class="w-full px-2 py-1 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded text-white focus:border-bambu-green focus:outline-none"
                        value={formName}
                        oninput={(e) => (formName = e.currentTarget.value)}
                      />
                    </td>
                    <td class="px-4 py-2">
                      <input
                        type="number"
                        class="w-full px-2 py-1 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded text-white text-right focus:border-bambu-green focus:outline-none"
                        value={formWeight}
                        oninput={(e) => (formWeight = e.currentTarget.value)}
                      />
                    </td>
                    <td class="px-4 py-2 text-center">
                      <span class="text-xs text-bambu-gray">-</span>
                    </td>
                    <td class="px-4 py-2">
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
                    <td class="px-4 py-2 text-white">{entry.name}</td>
                    <td class="px-4 py-2 text-right font-mono text-white">{entry.weight}g</td>
                    <td class="px-4 py-2 text-center">
                      {#if entry.is_default}<span
                          class="text-xs px-2 py-0.5 rounded bg-bambu-dark-tertiary text-bambu-gray"
                        >
                          {t('settings.catalog.default')}
                        </span>{:else}<span
                          class="text-xs px-2 py-0.5 rounded bg-bambu-green/20 text-bambu-green"
                        >
                          {t('settings.catalog.custom')}
                        </span>{/if}
                    </td>
                    <td class="px-4 py-2">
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
              {/each}{/if}
          </tbody>
        </table>
      </div>{/if}
  </CardContent>
  {#if deleteEntry}<ConfirmModal
      title={t('settings.catalog.deleteEntry')}
      message={t('settings.catalog.deleteConfirm', { name: deleteEntry.name })}
      confirmText={t('common.delete')}
      variant="danger"
      onConfirm={handleDelete}
      onCancel={() => (deleteEntry = null)}
    />{/if}
  {#if showBulkDeleteConfirm}<ConfirmModal
      title={t('settings.catalog.deleteSelected')}
      message={t('settings.catalog.bulkDeleteConfirm', { count: selectedIds.size })}
      confirmText={t('common.delete')}
      variant="danger"
      onConfirm={handleBulkDelete}
      onCancel={() => (showBulkDeleteConfirm = false)}
    />{/if}
  {#if showResetConfirm}<ConfirmModal
      title={t('settings.catalog.resetCatalog')}
      message={t('settings.catalog.resetConfirm')}
      confirmText={t('common.reset')}
      variant="danger"
      onConfirm={handleReset}
      onCancel={() => (showResetConfirm = false)}
    />{/if}
</Card>
