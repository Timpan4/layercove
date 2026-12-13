<script lang="ts">
  import { Trash2, Upload, Loader2, Archive } from '@lucide/svelte';
  import { api } from '../../../api/client';
  import { showToast } from '../../toast.svelte';
  import { queryClient, createQuery, createMutation } from '../fleet/queries.svelte';
  import Button from '../../Button.svelte';
  import ConfirmModal from './ConfirmModal.svelte';
  import PendingUploadItem from './PendingUploadItem.svelte';
  import { SvelteSet } from 'svelte/reactivity';
  import { pendingUploadsApi } from '../../../api/client';

  let showArchiveAllConfirm = $state(false);
  let showDiscardAllConfirm = $state(false);
  const archivingIds = new SvelteSet<number>();
  const discardingIds = new SvelteSet<number>();

  const uploadsQuery = createQuery(() => ({
    queryKey: ['pending-uploads'],
    queryFn: pendingUploadsApi.list,
    refetchInterval: 10000, // Refresh every 10 seconds
  }));
  const uploads = $derived(uploadsQuery.data);
  const uploadsLoading = $derived(uploadsQuery.current.isLoading);

  const projectsQuery = createQuery(() => ({
    queryKey: ['projects'],
    queryFn: () => api.getProjects(),
    select: (rows) => [...rows].sort((a, b) => a.name.localeCompare(b.name)),
  }));
  const projects = $derived(projectsQuery.data);

  const archiveMutation = createMutation({
    mutationFn: ({
      id,
      data,
    }: {
      id: number;
      data?: { tags?: string; notes?: string; project_id?: number };
    }) => pendingUploadsApi.archive(id, data),
    onMutate: ({ id }) => {
      archivingIds.add(id);
    },
    onSettled: (_, __, { id }) => {
      archivingIds.delete(id);
    },
    onSuccess: (data) => {
      queryClient.invalidateQueries({ queryKey: ['pending-uploads'] });
      queryClient.invalidateQueries({ queryKey: ['archives'] });
      showToast(`Archived: ${data.print_name}`);
    },
    onError: (error: Error) => {
      showToast(error.message || 'Failed to archive', 'error');
    },
  });

  const discardMutation = createMutation({
    mutationFn: (id: number) => pendingUploadsApi.discard(id),
    onMutate: (id) => {
      discardingIds.add(id);
    },
    onSettled: (_, __, id) => {
      discardingIds.delete(id);
    },
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['pending-uploads'] });
      showToast('Upload discarded');
    },
    onError: (error: Error) => {
      showToast(error.message || 'Failed to discard', 'error');
    },
  });

  const archiveAllMutation = createMutation({
    mutationFn: pendingUploadsApi.archiveAll,
    onSuccess: (data) => {
      queryClient.invalidateQueries({ queryKey: ['pending-uploads'] });
      queryClient.invalidateQueries({ queryKey: ['archives'] });
      showToast(`Archived ${data.archived} files${data.failed > 0 ? `, ${data.failed} failed` : ''}`);
    },
    onError: (error: Error) => {
      showToast(error.message || 'Failed to archive all', 'error');
    },
  });

  const discardAllMutation = createMutation({
    mutationFn: pendingUploadsApi.discardAll,
    onSuccess: (data) => {
      queryClient.invalidateQueries({ queryKey: ['pending-uploads'] });
      showToast(`Discarded ${data.discarded} files`);
    },
    onError: (error: Error) => {
      showToast(error.message || 'Failed to discard all', 'error');
    },
  });
</script>

{#if uploadsLoading}
  <div class="bg-bambu-dark-secondary rounded-xl border border-bambu-dark-tertiary card-shadow">
    <div class="p-6 py-8 flex justify-center"><Loader2 class="w-6 h-6 animate-spin text-bambu-green" /></div>
  </div>
{:else if uploads?.length}
  <div class="mb-6">
    <div
      class="bg-bambu-dark-secondary rounded-xl border border-bambu-dark-tertiary card-shadow border-l-4 border-l-yellow-500"
    >
      <div class="px-6 py-4 border-b border-bambu-dark-tertiary">
        <div class="flex items-center justify-between flex-wrap gap-2">
          <div class="flex items-center gap-2">
            <Upload class="w-5 h-5 text-yellow-500" />
            <h2 class="text-lg font-semibold text-white">Pending Uploads ({uploads.length})</h2>
          </div>
          <div class="flex items-center gap-2">
            <Button
              variant="primary"
              size="sm"
              onclick={() => (showArchiveAllConfirm = true)}
              disabled={archiveAllMutation.isPending}
            >
              {#if archiveAllMutation.isPending}
                <Loader2 class="w-4 h-4 animate-spin" />
              {:else}
                <Archive class="w-4 h-4" />
                Archive All
              {/if}
            </Button>
            <Button
              variant="secondary"
              size="sm"
              onclick={() => (showDiscardAllConfirm = true)}
              disabled={discardAllMutation.isPending}
            >
              {#if discardAllMutation.isPending}
                <Loader2 class="w-4 h-4 animate-spin" />
              {:else}
                <Trash2 class="w-4 h-4" />
                Discard All
              {/if}
            </Button>
          </div>
        </div>
      </div>
      <div class="p-6">
        <p class="text-sm text-bambu-gray mb-4">
          These files were uploaded via the virtual printer. Review and archive them to add to your
          collection.
        </p>
        <div class="space-y-3">
          {#each uploads as upload (upload.id)}
            <PendingUploadItem
              {upload}
              projects={projects || []}
              onArchive={(id, data) => archiveMutation.mutate({ id, data })}
              onDiscard={(id) => discardMutation.mutate(id)}
              isArchiving={archivingIds.has(upload.id)}
              isDiscarding={discardingIds.has(upload.id)}
            />
          {/each}
        </div>
      </div>
    </div>
    <!-- Archive All Confirmation -->
    {#if showArchiveAllConfirm}
      <ConfirmModal
        title="Archive All Uploads"
        message={`Are you sure you want to archive all ${uploads.length} pending uploads?`}
        confirmText="Archive All"
        onConfirm={() => {
          archiveAllMutation.mutate();
          showArchiveAllConfirm = false;
        }}
        onCancel={() => (showArchiveAllConfirm = false)}
      />
    {/if}
    <!-- Discard All Confirmation -->
    {#if showDiscardAllConfirm}
      <ConfirmModal
        title="Discard All Uploads"
        message={`Are you sure you want to discard all ${uploads.length} pending uploads? This cannot be undone.`}
        confirmText="Discard All"
        variant="danger"
        onConfirm={() => {
          discardAllMutation.mutate();
          showDiscardAllConfirm = false;
        }}
        onCancel={() => (showDiscardAllConfirm = false)}
      />
    {/if}
  </div>
{/if}
