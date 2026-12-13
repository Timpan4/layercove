<script lang="ts">
  import { Trash2, X, Tag, Camera, Loader2, FolderKanban, Save, Plus, Hash } from '@lucide/svelte';
  import { api } from '../../../api/client';
  import { t } from '../../i18n';
  import { auth } from '../../auth.svelte';
  import { showToast } from '../../toast.svelte';
  import { queryClient, createQuery, createMutation } from '../fleet/queries.svelte';
  import { currentMediaToken } from '../fleet/live.svelte';
  import Button from '../../Button.svelte';
  import Dialog from './Dialog.svelte';
  import PrintLogTable from './PrintLogTable.svelte';
  import { onDestroy, untrack } from 'svelte';
  import { Link } from '@lucide/svelte';
  import type { Archive } from '../../../api/client';
  import { FAILURE_REASON_KEYS } from './archive';
  // Keys for archive statuses - translated at render time
  const ARCHIVE_STATUS_KEYS = ['completed', 'failed', 'aborted', 'printing'] as const;

  interface EditArchiveModalProps {
    archive: Archive;
    onClose: () => void;
    existingTags?: string[];
  }
  let { archive, onClose, existingTags = [] }: EditArchiveModalProps = $props();

  const initial = untrack(() => archive);
  let printName = $state(initial.print_name || '');
  let printerId = $state<number | null>(initial.printer_id);
  let projectId = $state<number | null>(initial.project_id ?? null);
  let notes = $state(initial.notes || '');
  let tags = $state(initial.tags || '');
  let failureReason = $state(
    (() => {
      const raw = initial.failure_reason || '';
      if (!raw) return '';
      if ((FAILURE_REASON_KEYS as readonly string[]).includes(raw)) return raw;
      const match = FAILURE_REASON_KEYS.find((k) => $t(`editArchive.failureReasons.${k}`) === raw);
      return match || '';
    })(),
  );
  let status = $state(initial.status);
  let quantity = $state(initial.quantity ?? 1);
  let photos = $state<string[]>(initial.photos || []);
  let externalUrl = $state(initial.external_url || '');
  let uploadingPhoto = $state(false);
  let showTagSuggestions = $state(false);
  let tagInputRef = $state<HTMLInputElement>();
  let photoInputRef = $state<HTMLInputElement>();
  let blurTimeoutRef: number | null = null;
  onDestroy(() => {
    if (blurTimeoutRef !== null) clearTimeout(blurTimeoutRef);
  });

  const printersQuery = createQuery(() => ({
    queryKey: ['printers'],
    queryFn: api.getPrinters,
  }));
  const printers = $derived(printersQuery.data);

  const projectsQuery = createQuery(() => ({
    queryKey: ['projects'],
    queryFn: () => api.getProjects(),
    select: (rows) => [...rows].sort((a, b) => a.name.localeCompare(b.name)),
  }));
  const projects = $derived(projectsQuery.data);

  const tagsDataQuery = createQuery(() => ({
    queryKey: ['tags'],
    queryFn: api.getTags,
    enabled: existingTags.length === 0,
  }));
  const tagsData = $derived(tagsDataQuery.data);
  const allTags = $derived(existingTags.length > 0 ? existingTags : tagsData?.map((t) => t.name) || []);
  const currentTags = $derived(
    tags
      .split(',')
      .map((t) => t.trim())
      .filter(Boolean),
  );
  const currentInput = $derived(
    tags.includes(',')
      ? tags
          .substring(tags.lastIndexOf(',') + 1)
          .trim()
          .toLowerCase()
      : tags.trim().toLowerCase(),
  );
  const tagSuggestions = $derived(
    allTags.filter(
      (t) => !currentTags.includes(t) && (currentInput === '' || t.toLowerCase().includes(currentInput)),
    ),
  );

  const addTag = (tag: string) => {
    // If there's partial input being typed, replace it with the selected tag
    // Otherwise, just append the tag
    let baseTags: string[];
    if (currentInput && !allTags.includes(currentInput)) {
      // User is typing a partial tag - replace it with the selected one
      baseTags = tags.includes(',')
        ? tags
            .substring(0, tags.lastIndexOf(','))
            .split(',')
            .map((t) => t.trim())
            .filter(Boolean)
        : [];
    } else {
      // No partial input or input is already a complete tag - append
      baseTags = currentTags;
    }

    if (!baseTags.includes(tag)) {
      const newTags = [...baseTags, tag].join(', ');
      tags = newTags;
    }
    // Clear any pending blur timeout to prevent hiding suggestions
    if (blurTimeoutRef !== null) {
      clearTimeout(blurTimeoutRef);
    }
    tagInputRef?.focus();
  };

  const removeTag = (tagToRemove: string) => {
    const newTags = currentTags.filter((t) => t !== tagToRemove).join(', ');
    tags = newTags;
  };

  const updateMutation = createMutation({
    mutationFn: (data: Parameters<typeof api.updateArchive>[1]) => api.updateArchive(archive.id, data),
    onError: (error) => showToast(error.message, 'error'),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['archives'] });
      void queryClient.invalidateQueries({ queryKey: ['projects'] });
      void queryClient.invalidateQueries({ queryKey: ['project'] });
      void queryClient.invalidateQueries({ queryKey: ['project-archives'] });
      void queryClient.invalidateQueries({ queryKey: ['tags'] });
      onClose();
    },
  });

  const handlePhotoUpload = async (e: Event & { currentTarget: HTMLInputElement }) => {
    const file = e.currentTarget.files?.[0];
    if (!file) return;

    uploadingPhoto = true;
    try {
      const result = await api.uploadArchivePhoto(archive.id, file);
      photos = result.photos;
      queryClient.invalidateQueries({ queryKey: ['archives'] });
    } catch (error) {
      showToast(error instanceof Error ? error.message : $t('common.error'), 'error');
    } finally {
      uploadingPhoto = false;
      if (photoInputRef) {
        photoInputRef.value = '';
      }
    }
  };

  const handlePhotoDelete = async (filename: string) => {
    try {
      const result = await api.deleteArchivePhoto(archive.id, filename);
      photos = result.photos || [];
      queryClient.invalidateQueries({ queryKey: ['archives'] });
    } catch (error) {
      showToast(error instanceof Error ? error.message : $t('common.error'), 'error');
    }
  };

  const handleSubmit = (e: SubmitEvent) => {
    e.preventDefault();
    // Build update data
    const updateData: Parameters<typeof api.updateArchive>[1] = {
      print_name: printName || undefined,
      printer_id: printerId,
      project_id: projectId,
      notes,
      tags,
      quantity: quantity,
      external_url: externalUrl || null,
    };

    // Only include status if changed
    if (status !== archive.status) {
      updateData.status = status;
    }

    // Handle failure_reason based on status
    if (status === 'failed' || status === 'aborted') {
      updateData.failure_reason = failureReason || undefined;
    } else if (archive.status === 'failed' || archive.status === 'aborted') {
      // Clear failure_reason when changing from failed/aborted to another status
      updateData.failure_reason = null;
    }

    updateMutation.mutate(updateData);
  };
</script>

<Dialog label={$t('editArchive.title')} {onClose}>
  <div
    class="bg-bambu-dark-secondary rounded-xl border border-bambu-dark-tertiary w-full max-w-md max-h-[90vh] flex flex-col"
  >
    <!-- Header -->
    <div class="flex items-center justify-between px-6 py-4 border-b border-bambu-dark-tertiary">
      <h2 class="text-lg font-semibold text-white">{$t('editArchive.title')}</h2>
      <button
        aria-label={$t('common.close')}
        onclick={onClose}
        class="text-bambu-gray hover:text-white transition-colors"
      >
        <X class="w-5 h-5" />
      </button>
    </div>
    <!-- Form -->
    <form onsubmit={handleSubmit} class="p-6 space-y-4 overflow-y-auto flex-1">
      <div>
        <h3 class="block text-sm text-bambu-gray mb-1">{$t('archives.runLog.title')}</h3>
        <PrintLogTable archiveId={archive.id} />
      </div>
      <!-- Print Name -->
      <div>
        <label for="archive-name" class="block text-sm text-bambu-gray mb-1">{$t('editArchive.name')}</label>
        <input
          id="archive-name"
          type="text"
          value={printName}
          oninput={(e) => (printName = e.currentTarget.value)}
          class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none"
          placeholder={$t('editArchive.namePlaceholder')}
        />
      </div>
      <!-- Printer -->
      <div>
        <label for="archive-printer" class="block text-sm text-bambu-gray mb-1">
          {$t('editArchive.printer')}
        </label>
        <select
          id="archive-printer"
          value={printerId ?? ''}
          onchange={(e) => (printerId = e.currentTarget.value ? Number(e.currentTarget.value) : null)}
          class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none"
        >
          <option value="">{$t('editArchive.noPrinter')}</option>
          {#each printers as p (p.id)}
            <option value={p.id}>{p.name}</option>
          {/each}
        </select>
      </div>
      <!-- Project -->
      <div>
        <label for="archive-project" class="block text-sm text-bambu-gray mb-1">
          <FolderKanban class="w-4 h-4 inline mr-1" />
          {$t('editArchive.project')}
        </label>
        <select
          id="archive-project"
          value={projectId ?? ''}
          onchange={(e) => (projectId = e.currentTarget.value ? Number(e.currentTarget.value) : null)}
          class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none"
        >
          <option value="">{$t('editArchive.noProject')}</option>
          {#each projects as p (p.id)}
            <option value={p.id}>{p.name}</option>
          {/each}
        </select>
      </div>
      <!-- Quantity - number of items printed -->
      <div>
        <label for="archive-itemsPrinted" class="block text-sm text-bambu-gray mb-1">
          <Hash class="w-4 h-4 inline mr-1" />
          {$t('editArchive.itemsPrinted')}
        </label>
        <input
          id="archive-itemsPrinted"
          type="number"
          min={1}
          value={quantity}
          oninput={(e) => (quantity = Math.max(1, parseInt(e.currentTarget.value) || 1))}
          class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none"
          placeholder="1"
        />
        <p class="text-xs text-bambu-gray mt-1">{$t('editArchive.itemsPrintedHelp')}</p>
      </div>
      <!-- Notes -->
      <div>
        <label for="archive-notes" class="block text-sm text-bambu-gray mb-1">
          {$t('editArchive.notes')}
        </label>
        <textarea
          id="archive-notes"
          value={notes}
          oninput={(e) => (notes = e.currentTarget.value)}
          rows={3}
          class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none resize-none"
          placeholder={$t('editArchive.notesPlaceholder')}></textarea>
      </div>
      <!-- External Link -->
      <div>
        <label for="archive-externalLink" class="block text-sm text-bambu-gray mb-1">
          <Link class="w-4 h-4 inline mr-1" />
          {$t('editArchive.externalLink')}
        </label>
        <input
          id="archive-externalLink"
          type="url"
          value={externalUrl}
          oninput={(e) => (externalUrl = e.currentTarget.value)}
          class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none"
          placeholder="https://printables.com/model/..."
        />
        <p class="text-xs text-bambu-gray mt-1">{$t('editArchive.externalLinkHelp')}</p>
      </div>
      <!-- Tags -->
      <div>
        <label for="archive-tags" class="block text-sm text-bambu-gray mb-1">{$t('editArchive.tags')}</label>
        <!-- Current tags as chips -->
        {#if currentTags.length > 0}
          <div class="flex flex-wrap gap-1.5 mb-2">
            {#each currentTags as tag}
              <span
                class="inline-flex items-center gap-1 px-2 py-0.5 bg-bambu-dark-tertiary rounded text-sm text-white"
              >
                <Tag class="w-3 h-3" />
                {tag}
                <button
                  type="button"
                  onclick={() => removeTag(tag)}
                  class="ml-0.5 text-bambu-gray hover:text-white"
                >
                  <X class="w-3 h-3" />
                </button>
              </span>
            {/each}
          </div>
        {/if}
        <!-- Tag input with suggestions -->
        <div class="relative">
          <input
            id="archive-tags"
            bind:this={tagInputRef}
            type="text"
            value={tags}
            oninput={(e) => (tags = e.currentTarget.value)}
            onfocus={() => {
              if (blurTimeoutRef !== null) {
                clearTimeout(blurTimeoutRef);
              }
              showTagSuggestions = true;
            }}
            onblur={() => {
              blurTimeoutRef = window.setTimeout(() => (showTagSuggestions = false), 200);
            }}
            class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none"
            placeholder={currentTags.length > 0
              ? $t('editArchive.addMoreTags')
              : $t('editArchive.tagsPlaceholder')}
          />
          <!-- Suggestions dropdown -->
          {#if showTagSuggestions && tagSuggestions.length > 0}
            <div
              class="absolute top-full left-0 right-0 mt-1 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg shadow-lg z-10 max-h-40 overflow-y-auto"
            >
              <div class="p-2 text-xs text-bambu-gray border-b border-bambu-dark-tertiary">
                {currentInput
                  ? $t('editArchive.matchingTags', { query: currentInput })
                  : $t('editArchive.existingTags')}
                {$t('editArchive.clickToAdd')}
              </div>
              <div class="p-2 flex flex-wrap gap-1.5">
                {#each tagSuggestions as tag (tag)}
                  <button
                    type="button"
                    onclick={() => addTag(tag)}
                    class="px-2 py-0.5 bg-bambu-dark-tertiary hover:bg-bambu-green/20 rounded text-sm text-bambu-gray hover:text-white transition-colors"
                  >
                    {tag}
                  </button>
                {/each}
              </div>
            </div>
          {/if}
        </div>
      </div>
      <!-- Status -->
      <div>
        <label for="archive-status" class="block text-sm text-bambu-gray mb-1">
          {$t('editArchive.status')}
        </label>
        <select
          id="archive-status"
          value={status}
          onchange={(e) => {
            status = e.currentTarget.value;
            // Clear failure reason when changing to completed
            if (e.currentTarget.value === 'completed') {
              failureReason = '';
            }
          }}
          class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none"
        >
          {#each ARCHIVE_STATUS_KEYS as statusKey (statusKey)}
            <option value={statusKey}>{$t(`editArchive.statuses.${statusKey}`)}</option>
          {/each}
        </select>
      </div>
      <!-- Failure Reason - only show for failed/aborted prints -->
      {#if status === 'failed' || status === 'aborted'}
        <div>
          <label for="failure-reason-select" class="block text-sm text-bambu-gray mb-1">
            {$t('editArchive.failureReason')}
          </label>
          <select
            id="failure-reason-select"
            value={failureReason}
            onchange={(e) => (failureReason = e.currentTarget.value)}
            class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none"
          >
            <option value="">{$t('editArchive.selectReason')}</option>
            {#each FAILURE_REASON_KEYS as reasonKey (reasonKey)}
              <option value={reasonKey}>{$t(`editArchive.failureReasons.${reasonKey}`)}</option>
            {/each}
          </select>
        </div>
      {/if}
      <!-- Photos -->
      <div>
        <label for="archive-photos" class="block text-sm text-bambu-gray mb-1">
          <Camera class="w-4 h-4 inline mr-1" />
          {$t('editArchive.photos')}
        </label>
        <!-- Photo grid -->
        <div class="flex flex-wrap gap-2 mb-2">
          {#each photos as filename (filename)}
            <div class="relative group">
              <img
                src={auth.authEnabled && !currentMediaToken()
                  ? undefined
                  : api.getArchivePhotoUrl(archive.id, filename)}
                alt={$t('editArchive.printResult')}
                class="w-20 h-20 object-cover rounded-lg border border-bambu-dark-tertiary"
              />
              <button
                type="button"
                aria-label={$t('common.delete') + ' ' + filename}
                onclick={() => handlePhotoDelete(filename)}
                class="absolute -top-1 -right-1 p-1 bg-red-500 rounded-full md:opacity-0 focus:opacity-100 group-hover:opacity-100 transition-opacity"
              >
                <Trash2 class="w-3 h-3 text-white" />
              </button>
            </div>
          {/each}
          <!-- Upload button -->
          <label
            class="w-20 h-20 flex items-center justify-center border-2 border-dashed border-bambu-dark-tertiary rounded-lg cursor-pointer hover:border-bambu-green transition-colors"
          >
            <input
              id="archive-photos"
              bind:this={photoInputRef}
              type="file"
              accept="image/jpeg,image/png,image/webp"
              onchange={handlePhotoUpload}
              class="hidden"
              disabled={uploadingPhoto}
            />
            {#if uploadingPhoto}
              <Loader2 class="w-6 h-6 text-bambu-gray animate-spin" />
            {:else}
              <Plus class="w-6 h-6 text-bambu-gray" />
            {/if}
          </label>
        </div>
        <p class="text-xs text-bambu-gray">{$t('editArchive.photosHelp')}</p>
      </div>
      <!-- Actions -->
      <div class="flex gap-3 pt-2">
        <Button type="button" variant="secondary" onclick={onClose} class="flex-1">
          {$t('common.cancel')}
        </Button>
        <Button type="submit" disabled={updateMutation.isPending} class="flex-1">
          <Save class="w-4 h-4" />
          {updateMutation.isPending ? $t('common.saving') : $t('common.save')}
        </Button>
      </div>
    </form>
  </div>
</Dialog>
