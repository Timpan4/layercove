<script lang="ts">
  import {
    Upload,
    X,
    FileText,
    Loader2,
    CheckCircle,
    XCircle,
    MinusCircle,
    Wand2,
    AlertTriangle,
    Copy,
  } from '@lucide/svelte';
  import { api, type CsvImportPreview, type CsvImportRow } from '../../../api/client';
  import { getSwatchStyle } from '../../../utils/colors';
  import Button from '../../Button.svelte';
  import { styles } from './styles';
  import { onMount } from 'svelte';
  import { t as translations } from '../../i18n';

  interface SpoolCsvImportModalProps {
    onClose: () => void;
    /** Called after a successful import so the page can refetch the inventory. */
    onImported: (created: number) => void;
  }
  let { onClose, onImported }: SpoolCsvImportModalProps = $props();
  const t = $derived($translations);
  let file = $state.raw<File | null>(null);
  let isDragging = $state.raw(false);
  let preview = $state.raw<CsvImportPreview | null>(null);
  let loading = $state.raw(false);
  let importing = $state.raw(false);
  let error = $state.raw<string | null>(null);
  let fileInputRef = $state.raw<HTMLInputElement | null>(null);
  let dialogRef = $state.raw<HTMLDivElement | null>(null);
  let previousFocusRef = $state.raw<HTMLElement | null>(null);
  onMount(() => {
    previousFocusRef = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    const dialog = dialogRef;
    const getFocusable = () =>
      Array.from(
        dialog?.querySelectorAll<HTMLElement>(
          'button:not([disabled]), [href], input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])',
        ) ?? [],
      ).filter((element) => element.getClientRects().length > 0);
    (getFocusable()[0] ?? dialog)?.focus();

    const handleKeyDown = (event: KeyboardEvent) => {
      if (event.key === 'Escape') {
        event.preventDefault();
        onClose();
        return;
      }
      if (event.key !== 'Tab') return;
      const focusable = getFocusable();
      if (focusable.length === 0) {
        event.preventDefault();
        dialog?.focus();
        return;
      }
      const first = focusable[0];
      const last = focusable[focusable.length - 1];
      if (event.shiftKey && (document.activeElement === first || !dialog?.contains(document.activeElement))) {
        event.preventDefault();
        last.focus();
      } else if (
        !event.shiftKey &&
        (document.activeElement === last || !dialog?.contains(document.activeElement))
      ) {
        event.preventDefault();
        first.focus();
      }
    };
    dialog?.addEventListener('keydown', handleKeyDown);
    return () => {
      dialog?.removeEventListener('keydown', handleKeyDown);
      previousFocusRef?.focus();
    };
  });
  const loadPreview = async (selected: File) => {
    file = selected;
    preview = null;
    error = null;
    loading = true;
    try {
      const result = await api.importSpoolsCsvPreview(selected);
      preview = result;
    } catch (err) {
      error =
        err instanceof Error ? err.message : t('inventory.csv.previewError', 'Could not read the CSV file');
    } finally {
      loading = false;
    }
  };
  const handleFileSelect = (e: Event & { currentTarget: HTMLInputElement }) => {
    const selected = e.currentTarget.files?.[0];
    if (selected) loadPreview(selected);
  };
  const handleDrop = (e: DragEvent) => {
    e.preventDefault();
    isDragging = false;
    const dropped = e.dataTransfer!.files?.[0];
    if (dropped) loadPreview(dropped);
  };
  const handleImport = async () => {
    if (!file) return;
    importing = true;
    error = null;
    try {
      const result = await api.importSpoolsCsv(file);
      onImported(result.created);
    } catch (err) {
      error = err instanceof Error ? err.message : t('inventory.csv.importError', 'Import failed');
      importing = false;
    }
  };
  const validCount = $derived(preview?.valid_count ?? 0);
</script>

{#snippet statusIcon(status: CsvImportRow['status'])}{#if status === 'valid'}<CheckCircle
      class="w-4 h-4 text-green-500 flex-shrink-0"
    />{:else if status === 'error'}<XCircle class="w-4 h-4 text-red-500 flex-shrink-0" />{:else}<MinusCircle
      class="w-4 h-4 text-bambu-gray flex-shrink-0"
    />{/if}{/snippet}
<div class="fixed inset-0 bg-black/70 flex items-center justify-center z-50 p-4">
  <div
    bind:this={dialogRef}
    role="dialog"
    aria-modal="true"
    aria-labelledby="spool-csv-import-title"
    tabindex={-1}
    class="bg-bambu-dark-secondary rounded-lg w-full max-w-3xl border border-bambu-dark-tertiary flex flex-col max-h-[90vh]"
  >
    <div class="p-4 border-b border-bambu-dark-tertiary flex items-center justify-between">
      <h2 id="spool-csv-import-title" class="text-lg font-semibold text-white">
        {t('inventory.csv.modalTitle', 'Import spools from CSV')}
      </h2>
      <button
        onclick={onClose}
        aria-label={t('common.close', 'Close')}
        class="p-1 hover:bg-bambu-dark rounded"
      >
        <X class="w-5 h-5 text-bambu-gray" />
      </button>
    </div>
    <div class="p-4 space-y-4 overflow-y-auto flex-1">
      <div
        ondragover={(e) => {
          e.preventDefault();
          isDragging = true;
        }}
        ondragleave={(e) => {
          e.preventDefault();
          isDragging = false;
        }}
        ondrop={handleDrop}
        onclick={() => fileInputRef?.click()}
        onkeydown={(event) => {
          if (event.key === 'Enter' || event.key === ' ') {
            event.preventDefault();
            fileInputRef?.click();
          }
        }}
        role="button"
        tabindex={0}
        aria-label={t('inventory.csv.selectFile', 'Choose a CSV file or drag it here')}
        class={`border-2 border-dashed rounded-lg p-6 text-center cursor-pointer transition-colors ${
          isDragging
            ? 'border-bambu-green bg-bambu-green/10'
            : 'border-bambu-dark-tertiary hover:border-bambu-green/50'
        }`}
      >
        <Upload class={`w-9 h-9 mx-auto mb-2 ${isDragging ? 'text-bambu-green' : 'text-bambu-gray'}`} />
        {#if file}<p class="text-white font-medium flex items-center justify-center gap-2">
            <FileText class="w-4 h-4" />
            {file.name}
          </p>{:else}
          <p class="text-white font-medium">
            {t('inventory.csv.selectFile', 'Choose a CSV file or drag it here')}
          </p>
          <p class="text-xs text-bambu-gray/70 mt-1">
            {t('inventory.csv.dragHint', 'Header: material (required), brand, subtype, color_name, rgba, …')}
          </p>
        {/if}
      </div>
      <input
        bind:this={fileInputRef}
        type="file"
        accept=".csv,text/csv"
        class="hidden"
        onchange={handleFileSelect}
      />
      {#if loading}<div class="flex items-center justify-center gap-2 text-bambu-gray py-4">
          <Loader2 class="w-4 h-4 animate-spin" />
          {t('inventory.csv.parsing', 'Reading file…')}
        </div>{/if}
      {#if error}<div
          class="p-3 bg-red-50 dark:bg-red-500/10 border border-red-300 dark:border-red-500/30 rounded-lg flex items-start gap-3"
        >
          <XCircle class="w-5 h-5 text-red-600 dark:text-red-400 mt-0.5 flex-shrink-0" />
          <p class="text-sm text-red-700 dark:text-red-300 break-words">{error}</p>
        </div>{/if}
      {#if preview}
        <div class="flex flex-wrap gap-3 text-sm">
          <span class="px-2 py-1 rounded bg-green-50 dark:bg-green-500/10 text-green-700 dark:text-green-400">
            {t('inventory.csv.validCount', '{{count}} valid', { count: preview.valid_count })}
          </span>
          <span class="px-2 py-1 rounded bg-red-50 dark:bg-red-500/10 text-red-700 dark:text-red-400">
            {t('inventory.csv.errorCount', '{{count}} error', { count: preview.error_count })}
          </span>
          <span class="px-2 py-1 rounded bg-bambu-dark text-bambu-gray">
            {t('inventory.csv.skippedCount', '{{count}} skipped', { count: preview.skipped_count })}
          </span>
        </div>
        {#if preview.warnings.length > 0}<div
            class="p-3 bg-yellow-50 dark:bg-yellow-500/10 border border-yellow-300 dark:border-yellow-500/30 rounded-lg space-y-1"
          >
            {#each preview.warnings as w, i (i)}
              <p class="text-xs text-yellow-700 dark:text-yellow-300">{w}</p>
            {/each}
          </div>{/if}

        {#if preview.rows.length > 0}<div
            class="border border-bambu-dark-tertiary rounded-lg overflow-hidden"
          >
            <div class="max-h-72 overflow-y-auto">
              <table class="w-full text-sm">
                <thead class="bg-bambu-dark sticky top-0">
                  <tr class="text-left text-bambu-gray">
                    <th class="px-3 py-2 font-medium">{t('inventory.csv.colRow', 'Row')}</th>
                    <th class="px-3 py-2 font-medium">{t('inventory.csv.colStatus', 'Status')}</th>
                    <th class="px-3 py-2 font-medium">{t('inventory.material', 'Material')}</th>
                    <th class="px-3 py-2 font-medium">{t('inventory.brand', 'Brand')}</th>
                    <th class="px-3 py-2 font-medium">{t('inventory.csv.colColor', 'Color')}</th>
                  </tr>
                </thead>
                <tbody>
                  {#each preview.rows as row (row.row_number)}
                    <tr class="border-t border-bambu-dark-tertiary">
                      <td class="px-3 py-2 text-bambu-gray">{row.row_number}</td>
                      <td class="px-3 py-2">
                        <div class="flex items-center gap-1.5">
                          {@render statusIcon(row.status)}
                          {#if row.status === 'error' && row.reason}<span
                              class="text-xs text-red-700 dark:text-red-400 break-words">{row.reason}</span
                            >{/if}
                        </div>
                      </td>
                      <td class="px-3 py-2 text-white">{row.material || '—'}</td>
                      <td class="px-3 py-2 text-white">{row.brand || '—'}</td>
                      <td class="px-3 py-2">
                        <div class="flex items-center gap-2">
                          {#if row.rgba}<span
                              class="inline-block w-4 h-4 rounded-full border border-bambu-dark-tertiary flex-shrink-0"
                              use:styles={getSwatchStyle(row.rgba)}
                            ></span>{/if}
                          <span class="text-white">{row.color_name || '—'}</span>
                          {#if row.resolved_color && !row.cross_material_color}<span
                              title={t('inventory.csv.colorResolved', 'Color filled from catalog')}
                            >
                              <Wand2 class="w-3.5 h-3.5 text-bambu-green flex-shrink-0" />
                            </span>{/if}
                          {#if row.cross_material_color}<span
                              title={t(
                                'inventory.csv.colorCrossMaterial',
                                'Color taken from a different material — no exact match in catalog',
                              )}
                            >
                              <AlertTriangle class="w-3.5 h-3.5 text-yellow-500 flex-shrink-0" />
                            </span>{/if}
                          {#if row.duplicate_of_existing}<span
                              title={t(
                                'inventory.csv.duplicateExisting',
                                'A spool with this material, brand and color already exists — it will still be imported as a new spool',
                              )}
                            >
                              <Copy class="w-3.5 h-3.5 text-amber-600 dark:text-amber-400 flex-shrink-0" />
                            </span>{/if}
                        </div>
                      </td>
                    </tr>
                  {/each}
                </tbody>
              </table>
            </div>
          </div>{/if}
      {/if}
    </div>
    <div class="p-4 border-t border-bambu-dark-tertiary flex justify-end gap-2">
      <Button variant="secondary" onclick={onClose} disabled={importing}>
        {t('common.cancel')}
      </Button>
      <Button onclick={handleImport} disabled={!preview || validCount === 0 || importing}>
        {#if importing}
          <Loader2 class="w-4 h-4 mr-2 animate-spin" />
          {t('inventory.csv.importing', 'Importing…')}
        {:else}{validCount > 0
            ? t('inventory.csv.importValidRows', 'Import {{count}} valid rows', { count: validCount })
            : t('inventory.csv.noValidRows', 'No valid rows')}{/if}
      </Button>
    </div>
  </div>
</div>
