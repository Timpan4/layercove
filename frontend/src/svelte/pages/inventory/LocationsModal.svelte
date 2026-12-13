<script lang="ts">
  import { dismissOutside } from './dialog';
  import { MapPin, Plus, Loader2, Pencil, Trash2, X } from '@lucide/svelte';
  import { api, type StorageLocation } from '../../../api/client';
  import Button from '../../Button.svelte';
  import ConfirmModal from './ConfirmModal.svelte';
  import { inventoryLocationsQueryKey, invalidateInventoryLocations } from './inventoryData';
  import { createQuery, createMutation, queryClient } from './query.svelte';
  import { showToast } from '../../toast.svelte';
  import { t as translations } from '../../i18n';

  interface LocationsModalProps {
    open: boolean;
    onClose: () => void;
    onPickLocation?: (locationId: number) => void;
  }
  let { open, onClose, onPickLocation }: LocationsModalProps = $props();
  const t = $derived($translations);
  let editorOpen = $state.raw(false);
  let editing = $state.raw<StorageLocation | null>(null);
  let name = $state.raw('');
  let deleteTarget = $state.raw<StorageLocation | null>(null);
  const locationsQuery = createQuery(() => ({
    queryKey: inventoryLocationsQueryKey,
    queryFn: api.getLocations,
    enabled: open,
  }));
  const { data: locations = [], isLoading } = $derived(locationsQuery.current);
  const invalidate = () => {
    invalidateInventoryLocations(queryClient);
    queryClient.invalidateQueries({ queryKey: ['inventory-spools'] });
    queryClient.invalidateQueries({ queryKey: ['spoolman-inventory-spools'] });
  };
  const saveMutation = createMutation({
    mutationFn: async () => {
      const trimmed = name.trim();
      if (!trimmed) throw new Error(t('locations.nameRequired'));
      if (editing) {
        return api.updateLocation(editing.id, { name: trimmed });
      }
      return api.createLocation({ name: trimmed });
    },
    onSuccess: () => {
      showToast(t(editing ? 'locations.updated' : 'locations.created'), 'success');
      editorOpen = false;
      editing = null;
      name = '';
      invalidate();
    },
    onError: (err: Error) => {
      showToast(err.message || t('locations.saveFailed'), 'error');
    },
  });
  const deleteMutation = createMutation({
    mutationFn: (id: number) => api.deleteLocation(id),
    onSuccess: () => {
      showToast(t('locations.deleted'), 'success');
      deleteTarget = null;
      invalidate();
    },
    onError: (err: Error) => {
      showToast(err.message || t('locations.deleteFailed'), 'error');
    },
  });
  const openCreate = () => {
    editing = null;
    name = '';
    editorOpen = true;
  };
  const openEdit = (location: StorageLocation) => {
    editing = location;
    name = location.name;
    editorOpen = true;
  };
  const closeEditor = () => {
    if (saveMutation.isPending) return;
    editorOpen = false;
    editing = null;
    name = '';
  };
  // Esc closes the inner editor first; if it's closed, Esc closes the outer
  // modal — but only when neither save nor delete is mid-flight, so a stray
  // keypress during a network round-trip doesn't drop the user back into the
  // inventory page with an orphaned spinner.
  $effect(() => {
    if (!open) return;
    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.key !== 'Escape') return;
      if (saveMutation.isPending || deleteMutation.isPending) return;
      if (editorOpen) {
        closeEditor();
      } else if (!deleteTarget) {
        onClose();
      }
    };
    document.addEventListener('keydown', handleKeyDown);
    return () => document.removeEventListener('keydown', handleKeyDown);
  });
  const handleSave = (e: SubmitEvent) => {
    e.preventDefault();
    saveMutation.mutate();
  };
  const modalTitleId = 'locations-modal-title';
  const editorTitleId = 'location-editor-title';
</script>

{#if open}<div class="fixed inset-0 z-50 flex items-center justify-center">
    <div
      class="absolute inset-0 bg-black/60"
      use:dismissOutside={() => {
        if (saveMutation.isPending || deleteMutation.isPending) return;
        onClose();
      }}
    ></div>
    <div
      class="relative w-full max-w-2xl mx-4 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-xl shadow-2xl max-h-[90vh] flex flex-col"
      role="dialog"
      aria-modal="true"
      aria-labelledby={modalTitleId}
    >
      <div class="flex items-center justify-between gap-4 px-6 py-4 border-b border-bambu-dark-tertiary">
        <div>
          <h2 id={modalTitleId} class="text-lg font-semibold text-white flex items-center gap-2">
            <MapPin class="w-5 h-5 text-bambu-green" />
            {t('locations.title')}
          </h2>
          <p class="text-bambu-gray text-sm mt-0.5">{t('locations.subtitle')}</p>
        </div>
        <div class="flex items-center gap-2">
          <Button onclick={openCreate}>
            <Plus class="w-4 h-4" />
            {t('locations.add')}
          </Button>
          <button
            type="button"
            class="p-1.5 text-bambu-gray hover:text-white rounded"
            onclick={onClose}
            aria-label={t('common.close')}
          >
            <X class="w-5 h-5" />
          </button>
        </div>
      </div>
      <div class="overflow-y-auto">
        {#if isLoading}<div class="flex items-center justify-center py-16 text-bambu-gray">
            <Loader2 class="w-6 h-6 animate-spin mr-2" />
            {t('common.loading')}
          </div>{:else if locations.length === 0}<div class="py-16 text-center text-bambu-gray">
            {t('locations.empty')}
          </div>{:else}<table class="w-full text-sm">
            <thead>
              <tr class="border-b border-bambu-dark-tertiary text-left text-bambu-gray">
                <th class="px-4 py-3 font-medium">{t('locations.name')}</th>
                <th class="px-4 py-3 font-medium text-right">{t('locations.spools')}</th>
                <th class="px-4 py-3 font-medium text-right w-32">{t('common.actions')}</th>
              </tr>
            </thead>
            <tbody>
              {#each locations as loc (loc.id)}
                <tr
                  class="border-b border-bambu-dark-tertiary/60 hover:bg-bambu-dark-tertiary/30 cursor-pointer"
                  onclick={() => {
                    if (onPickLocation) {
                      onPickLocation(loc.id);
                      onClose();
                    }
                  }}
                >
                  <td class="px-4 py-3 text-white font-medium">{loc.name}</td>
                  <td class="px-4 py-3 text-right text-bambu-gray">{loc.spool_count}</td>
                  <td class="px-4 py-3 text-right" onclick={(e) => e.stopPropagation()}>
                    <div class="flex items-center justify-end gap-1">
                      <button
                        type="button"
                        class="p-1.5 text-bambu-gray hover:text-bambu-green rounded"
                        onclick={() => openEdit(loc)}
                        title={t('common.edit')}
                        aria-label={t('locations.editAria', {
                          name: loc.name,
                          defaultValue: `Edit ${loc.name}`,
                        })}
                      >
                        <Pencil class="w-4 h-4" />
                      </button>
                      <button
                        type="button"
                        class="p-1.5 text-bambu-gray hover:text-red-600 dark:hover:text-red-400 rounded disabled:opacity-40"
                        disabled={loc.spool_count > 0}
                        onclick={() => (deleteTarget = loc)}
                        title={loc.spool_count > 0 ? t('locations.deleteBlocked') : t('common.delete')}
                        aria-label={t('locations.deleteAria', {
                          name: loc.name,
                          defaultValue: `Delete ${loc.name}`,
                        })}
                      >
                        <Trash2 class="w-4 h-4" />
                      </button>
                    </div>
                  </td>
                </tr>
              {/each}
            </tbody>
          </table>{/if}
      </div>
    </div>
    {#if editorOpen}<div class="fixed inset-0 z-[60] flex items-center justify-center">
        <div class="absolute inset-0 bg-black/60" use:dismissOutside={closeEditor}></div>
        <div
          class="relative w-full max-w-md mx-4 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-xl p-6 shadow-2xl"
          role="dialog"
          aria-modal="true"
          aria-labelledby={editorTitleId}
        >
          <h3 id={editorTitleId} class="text-lg font-semibold text-white mb-4">
            {editing ? t('locations.edit') : t('locations.add')}
          </h3>
          <form onsubmit={handleSave}>
            <label class="block text-sm font-medium text-bambu-gray mb-1" for="location-name">
              {t('locations.name')}
            </label>
            <input
              id="location-name"
              type="text"
              maxlength={255}
              class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white text-sm focus:outline-none focus:border-bambu-green mb-4"
              placeholder={t('locations.createPlaceholder')}
              value={name}
              oninput={(e) => (name = e.currentTarget.value)}
              {@attach (node) => node.focus()}
            />
            <div class="flex justify-end gap-2">
              <Button type="button" variant="secondary" onclick={closeEditor}>
                {t('common.cancel')}
              </Button>
              <Button type="submit" disabled={saveMutation.isPending || !name.trim()}>
                {#if saveMutation.isPending}<Loader2 class="w-4 h-4 animate-spin" />{/if}
                {t('common.save')}
              </Button>
            </div>
          </form>
        </div>
      </div>{/if}
    {#if deleteTarget}<ConfirmModal
        title={t('locations.confirmDelete', { name: deleteTarget.name })}
        message={t('locations.confirmDeleteMessage')}
        confirmText={t('common.delete')}
        variant="danger"
        isLoading={deleteMutation.isPending}
        onConfirm={() => {
          if (deleteTarget) deleteMutation.mutate(deleteTarget.id);
        }}
        onCancel={() => (deleteTarget = null)}
      />{/if}
  </div>{/if}
