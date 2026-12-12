<script lang="ts">
  import { ArrowLeft, RotateCcw, Save, Trash2, Loader2 } from '@lucide/svelte';
  import { t } from '../i18n';
  import Button from '../Button.svelte';
  import { api } from '../../api/client';
  import { showToast } from '../toast.svelte';
  import { auth, hasPermission } from '../auth.svelte';
  import { resource } from './files/resource.svelte';
  import ConfirmModal from './files/ConfirmModal.svelte';
  import { formatFileSize } from '../../utils/file';
  import { parseUTCDate } from '../../utils/date';
  function formatRelativeDays(iso: string): string {
    const target = parseUTCDate(iso);
    if (!target) return '';
    const days = Math.ceil((target.getTime() - Date.now()) / (1000 * 60 * 60 * 24));
    return days <= 0 ? 'any moment' : days === 1 ? '1 day' : `${days} days`;
  }

  function formatDeletedAt(iso: string): string {
    const date = parseUTCDate(iso);
    return date ? date.toLocaleString() : iso;
  }

  type PendingAction =
    | { type: 'delete'; id: number; filename: string }
    | { type: 'empty' }
    | { type: 'bulkDelete'; count: number }
    | null;
  let busy = $state(false);
  let pending = $state<PendingAction>(null);
  let selected = $state.raw(new Set<number>());
  let retentionDraft = $state<number | null>(null);
  const isAdmin = $derived(!auth.authEnabled || hasPermission('library:purge'));
  const trashQuery = resource(() => api.listLibraryTrash(200, 0));
  const settingsQuery = resource(() => (isAdmin ? api.getLibraryTrashSettings() : undefined));
  const items = $derived(trashQuery.data?.items ?? []);
  const retentionDays = $derived(trashQuery.data?.retention_days ?? 30);
  const totalBytes = $derived(items.reduce((sum, item) => sum + item.file_size, 0));
  const allSelected = $derived(items.length > 0 && items.every((item) => selected.has(item.id)));
  const someSelected = $derived(selected.size > 0 && !allSelected);
  function toggleOne(id: number) {
    const next = new Set(selected);
    if (next.has(id)) next.delete(id);
    else next.add(id);
    selected = next;
  }
  function toggleAll() {
    selected = allSelected ? new Set() : new Set(items.map((item) => item.id));
  }
  async function updateRetention(days: number) {
    const current = settingsQuery.data;
    if (!current || busy || !isAdmin) return;
    busy = true;
    try {
      const result = await api.updateLibraryTrashSettings({
        retention_days: days,
        auto_purge_enabled: current.auto_purge_enabled,
        auto_purge_days: current.auto_purge_days,
        auto_purge_include_never_printed: current.auto_purge_include_never_printed,
      });
      showToast($t('libraryTrash.toast.retentionSaved', { days: result.retention_days }), 'success');
      settingsQuery.refresh();
      trashQuery.refresh();
    } catch (err) {
      showToast(err instanceof Error ? err.message : $t('libraryTrash.toast.retentionFailed'), 'error');
    } finally {
      busy = false;
    }
  }
  function restore(ids: number[]) {
    return changeItems('restore', ids);
  }
  function handleConfirm() {
    if (!pending) return;
    if (pending.type === 'empty') return changeItems('empty', []);
    return changeItems('delete', pending.type === 'delete' ? [pending.id] : Array.from(selected));
  }
  async function changeItems(action: 'restore' | 'delete' | 'empty', ids: number[]) {
    if (busy) return;
    busy = true;
    try {
      if (action === 'empty') {
        const result = await api.emptyLibraryTrash();
        selected = new Set();
        showToast($t('libraryTrash.toast.emptied', { count: result.deleted }), 'success');
      } else {
        // The API is per item. Keep failed items selected and refresh even on partial success.
        const errors: unknown[] = [];
        for (const id of ids) {
          try {
            if (action === 'restore') await api.restoreLibraryTrash(id);
            else await api.hardDeleteLibraryTrash(id);
            const next = new Set(selected);
            next.delete(id);
            selected = next;
          } catch (error) {
            errors.push(error);
          }
        }
        if (errors.length) throw errors[0];
        showToast(
          action === 'restore'
            ? ids.length === 1
              ? $t('libraryTrash.toast.restored')
              : $t('libraryTrash.toast.bulkRestored', { count: ids.length })
            : ids.length === 1
              ? $t('libraryTrash.toast.purged')
              : $t('libraryTrash.toast.bulkPurged', { count: ids.length }),
          'success',
        );
      }
    } catch (err) {
      showToast(
        err instanceof Error
          ? err.message
          : $t(
              action === 'restore'
                ? 'libraryTrash.toast.restoreFailed'
                : action === 'empty'
                  ? 'libraryTrash.toast.emptyFailed'
                  : 'libraryTrash.toast.purgeFailed',
            ),
        'error',
      );
    } finally {
      pending = null;
      busy = false;
      trashQuery.refresh();
    }
  }
</script>

<div class="p-6 max-w-screen-2xl mx-auto">
  <div class="flex items-center gap-3 mb-4">
    <a
      href={'/files'}
      class="inline-flex items-center gap-1 text-sm text-gray-600 dark:text-gray-400 hover:text-gray-900 dark:hover:text-gray-200"
    >
      <ArrowLeft class="w-4 h-4" />
      {$t('libraryTrash.backToFiles')}
    </a>
  </div>

  <div class="flex items-start justify-between mb-6 gap-4 flex-wrap">
    <div>
      <h1 class="text-2xl font-bold text-gray-900 dark:text-gray-100">
        {$t('libraryTrash.title')}
      </h1>
      <p class="text-sm text-gray-600 dark:text-gray-400 mt-1">
        {isAdmin
          ? $t('libraryTrash.subtitleAdmin', { days: retentionDays })
          : $t('libraryTrash.subtitleUser', { days: retentionDays })}
      </p>
    </div>
    {#if items.length > 0}<Button
        variant="secondary"
        disabled={busy}
        onclick={() => (pending = { type: 'empty' })}
        class="text-red-600 dark:text-red-400"
      >
        <Trash2 class="w-4 h-4 mr-1" />
        {$t('libraryTrash.emptyTrash')}
      </Button>{/if}
  </div>

  {#if isAdmin && settingsQuery.data}<div
      class="mb-4 border border-gray-200 dark:border-gray-700 rounded-lg p-3 flex items-center gap-3 bg-gray-50 dark:bg-gray-800/40"
    >
      <label for="retention-days" class="text-sm font-medium text-gray-700 dark:text-gray-300">
        {$t('libraryTrash.retentionLabel')}
      </label>
      <input
        id="retention-days"
        type="number"
        min={1}
        max={365}
        value={retentionDraft ?? settingsQuery.data.retention_days}
        oninput={(e) =>
          (retentionDraft = Math.max(1, Math.min(365, parseInt(e.currentTarget.value || '0', 10) || 0)))}
        class="w-20 rounded border border-gray-300 dark:border-gray-600 bg-white dark:bg-gray-800 text-sm px-2 py-1 text-gray-900 dark:text-gray-100"
      />
      <span class="text-sm text-gray-600 dark:text-gray-400">{$t('libraryTrash.days')}</span>
      <Button
        variant="secondary"
        onclick={() => retentionDraft != null && updateRetention(retentionDraft)}
        disabled={busy || retentionDraft == null || retentionDraft === settingsQuery.data.retention_days}
        class="ml-auto"
      >
        <Save class="w-4 h-4 mr-1" />
        {$t('common.save')}
      </Button>
    </div>{/if}

  {#if trashQuery.loading && !trashQuery.data}<div
      class="flex items-center gap-2 text-gray-500 dark:text-gray-400"
    >
      <Loader2 class="w-4 h-4 animate-spin" />
      {$t('libraryTrash.loading')}
    </div>{:else}{#if items.length === 0}<div
        class="border border-dashed border-gray-300 dark:border-gray-700 rounded-lg p-12 text-center"
      >
        <p class="text-gray-500 dark:text-gray-400">{$t('libraryTrash.empty')}</p>
      </div>{:else}
      <div class="flex flex-wrap gap-2 items-center justify-between mb-2">
        <div class="text-xs text-gray-500 dark:text-gray-400">
          {$t('libraryTrash.summary', { count: items.length, size: formatFileSize(totalBytes) })}
        </div>
        {#if selected.size > 0}<div class="flex flex-wrap items-center gap-2 text-sm">
            <span class="text-gray-600 dark:text-gray-400">
              {$t('libraryTrash.selectionCount', { count: selected.size })}
            </span>
            <Button variant="secondary" onclick={() => restore(Array.from(selected))} disabled={busy}>
              <RotateCcw class="w-4 h-4 mr-1" />
              {$t('libraryTrash.bulkRestore')}
            </Button>
            <Button
              variant="secondary"
              onclick={() => (pending = { type: 'bulkDelete', count: selected.size })}
              disabled={busy}
              class="text-red-600 dark:text-red-400"
            >
              <Trash2 class="w-4 h-4 mr-1" />
              {$t('libraryTrash.bulkPurge')}
            </Button>
          </div>{/if}
      </div>
      <div class="border border-gray-200 dark:border-gray-700 rounded-lg overflow-x-auto">
        <table class="w-full text-sm">
          <thead class="bg-gray-50 dark:bg-gray-800 text-left text-gray-600 dark:text-gray-300">
            <tr>
              <th class="px-3 py-2 w-10">
                <input
                  type="checkbox"
                  checked={allSelected}
                  indeterminate={someSelected}
                  onchange={toggleAll}
                  aria-label={$t('libraryTrash.selectAll')}
                  class="rounded border-gray-300 cursor-pointer"
                />
              </th>
              <th class="px-3 py-2 font-medium">{$t('libraryTrash.col.filename')}</th>
              <th class="px-3 py-2 font-medium">{$t('libraryTrash.col.folder')}</th>
              <th class="px-3 py-2 font-medium text-right">{$t('libraryTrash.col.size')}</th>
              <th class="px-3 py-2 font-medium whitespace-nowrap">{$t('libraryTrash.col.deleted')}</th>
              <th class="px-3 py-2 font-medium whitespace-nowrap">{$t('libraryTrash.col.autoPurge')}</th>
              {#if isAdmin}<th class="px-3 py-2 font-medium">{$t('libraryTrash.col.owner')}</th>{/if}
              <th class="px-3 py-2 font-medium text-right">{$t('libraryTrash.col.actions')}</th>
            </tr>
          </thead>
          <tbody class="divide-y divide-gray-100 dark:divide-gray-800">
            {#each items as item (item.id)}
              <tr class="hover:bg-gray-50 dark:hover:bg-gray-800/50">
                <td class="px-3 py-2">
                  <input
                    type="checkbox"
                    checked={selected.has(item.id)}
                    onchange={() => toggleOne(item.id)}
                    aria-label={$t('libraryTrash.selectOne', { filename: item.filename })}
                    class="rounded border-gray-300 cursor-pointer"
                  />
                </td>
                <td
                  class="px-3 py-2 text-gray-900 dark:text-gray-100 truncate max-w-md"
                  title={item.filename}
                >
                  {item.filename}
                </td>
                <td class="px-3 py-2 text-gray-600 dark:text-gray-400">{item.folder_name ?? '—'}</td>
                <td
                  class="px-3 py-2 text-right text-gray-600 dark:text-gray-400 tabular-nums whitespace-nowrap"
                >
                  {formatFileSize(item.file_size)}
                </td>
                <td class="px-3 py-2 text-gray-600 dark:text-gray-400 whitespace-nowrap">
                  {formatDeletedAt(item.deleted_at)}
                </td>
                <td class="px-3 py-2 text-gray-600 dark:text-gray-400 whitespace-nowrap">
                  <span title={formatDeletedAt(item.auto_purge_at)}>
                    {$t('libraryTrash.autoPurgeIn', { when: formatRelativeDays(item.auto_purge_at) })}
                  </span>
                </td>
                {#if isAdmin}<td class="px-3 py-2 text-gray-600 dark:text-gray-400">
                    {item.created_by_username ?? '—'}
                  </td>{/if}
                <td class="px-3 py-2 text-right whitespace-nowrap">
                  <button
                    onclick={() => restore([item.id])}
                    disabled={busy}
                    class="inline-flex items-center gap-1 px-2 py-1 text-xs text-blue-600 hover:text-blue-800 dark:text-blue-400 dark:hover:text-blue-300"
                  >
                    <RotateCcw class="w-3.5 h-3.5" />
                    {$t('libraryTrash.restore')}
                  </button>
                  <button
                    onclick={() => (pending = { type: 'delete', id: item.id, filename: item.filename })}
                    disabled={busy}
                    class="inline-flex items-center gap-1 px-2 py-1 text-xs text-red-600 hover:text-red-800 dark:text-red-400 dark:hover:text-red-300 ml-2"
                  >
                    <Trash2 class="w-3.5 h-3.5" />
                    {$t('libraryTrash.purgeNow')}
                  </button>
                </td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
    {/if}{/if}

  {#if pending}<ConfirmModal
      onCancel={() => (pending = null)}
      onConfirm={handleConfirm}
      isLoading={busy}
      title={pending.type === 'delete'
        ? $t('libraryTrash.confirm.purgeTitle')
        : pending.type === 'bulkDelete'
          ? $t('libraryTrash.confirm.bulkPurgeTitle')
          : $t('libraryTrash.confirm.emptyTitle')}
      message={pending.type === 'delete'
        ? $t('libraryTrash.confirm.purgeBody', { filename: pending.filename })
        : pending.type === 'bulkDelete'
          ? $t('libraryTrash.confirm.bulkPurgeBody', { count: pending.count })
          : $t('libraryTrash.confirm.emptyBody', { count: items.length })}
      confirmText={$t('libraryTrash.confirm.cta')}
      variant="danger"
    />{/if}

  {#if trashQuery.error}<div class="mt-4 text-sm text-red-600 dark:text-red-400">
      {(trashQuery.error as Error | null)?.message ?? $t('libraryTrash.loadError')}
      <Button variant="secondary" onclick={() => history.pushState(null, '', '/files')} class="ml-3">
        {$t('libraryTrash.backToFiles')}
      </Button>
    </div>{/if}
</div>
