<script lang="ts">
  import { Search, X, Loader2, FolderKanban, XCircle } from '@lucide/svelte';
  import { api } from '../../../api/client';
  import { t } from '../../i18n';
  import { showToast } from '../../toast.svelte';
  import { queryClient, createQuery, createMutation } from '../fleet/queries.svelte';
  import Button from '../../Button.svelte';
  import Dialog from './Dialog.svelte';
  let { selectedIds, onClose }: { selectedIds: number[]; onClose: () => void } = $props();
  let query = $state('');

  const projectsQuery = createQuery(() => ({
    queryKey: ['projects'],
    queryFn: () => api.getProjects(),
  }));
  const projects = $derived(projectsQuery.data);
  const isLoading = $derived(projectsQuery.current.isLoading);
  const sortedProjects = $derived(
    projects ? [...projects].sort((a, b) => a.name.localeCompare(b.name)) : undefined,
  );
  const trimmed = $derived(query.trim().toLowerCase());
  const visibleProjects = $derived(
    trimmed ? sortedProjects?.filter((p) => p.name.toLowerCase().includes(trimmed)) : sortedProjects,
  );
  const showSearch = $derived((sortedProjects?.length ?? 0) > 5);

  const invalidateProjectQueries = () => {
    queryClient.invalidateQueries({ queryKey: ['archives'] });
    queryClient.invalidateQueries({ queryKey: ['projects'] });
    // Invalidate project detail pages (partial match catches all project IDs)
    queryClient.invalidateQueries({ queryKey: ['project'] });
    queryClient.invalidateQueries({ queryKey: ['project-archives'] });
  };

  const assignMutation = createMutation({
    mutationFn: async (projectId: number) => {
      await api.addArchivesToProject(projectId, selectedIds);
      return projectId;
    },
    onSuccess: (projectId) => {
      const project = projects?.find((p) => p.id === projectId);
      invalidateProjectQueries();
      showToast(
        `Added ${selectedIds.length} archive${selectedIds.length !== 1 ? 's' : ''} to "${project?.name}"`,
      );
      onClose();
    },
    onError: () => {
      showToast('Failed to assign project', 'error');
    },
  });

  const removeMutation = createMutation({
    mutationFn: async () => {
      for (const id of selectedIds) {
        await api.updateArchive(id, { project_id: null });
      }
      return selectedIds.length;
    },
    onSuccess: (count) => {
      invalidateProjectQueries();
      showToast(`Removed ${count} archive${count !== 1 ? 's' : ''} from project`);
      onClose();
    },
    onError: () => {
      showToast('Failed to remove from project', 'error');
    },
  });
  const isPending = $derived(assignMutation.isPending || removeMutation.isPending);
</script>

<Dialog label={'Assign to Project'} {onClose}>
  <div
    class="bg-bambu-dark-secondary rounded-xl border border-bambu-dark-tertiary card-shadow w-full max-w-md max-h-[80vh] flex flex-col"
  >
    <div class="p-0 flex flex-col min-h-0">
      <!-- Header -->
      <div class="flex items-center justify-between p-4 border-b border-bambu-dark-tertiary shrink-0">
        <div class="flex items-center gap-2">
          <FolderKanban class="w-5 h-5 text-bambu-green" />
          <h2 class="text-xl font-semibold text-white">Assign to Project</h2>
        </div>
        <button
          aria-label={$t('common.close')}
          onclick={onClose}
          class="text-bambu-gray hover:text-white transition-colors"
          disabled={isPending}
        >
          <X class="w-5 h-5" />
        </button>
      </div>
      <!-- Content -->
      <div class="p-4 space-y-3 overflow-y-auto min-h-0">
        <p class="text-sm text-bambu-gray">
          Assign {selectedIds.length} selected archive{selectedIds.length !== 1 ? 's' : ''} to a project
        </p>
        {#if isLoading}
          <div class="flex items-center justify-center py-8">
            <Loader2 class="w-6 h-6 animate-spin text-bambu-gray" />
          </div>
        {:else}
          <div class="space-y-2">
            <!-- Remove from project option -->
            <button
              onclick={() => removeMutation.mutate()}
              disabled={isPending}
              class="w-full flex items-center gap-3 p-3 rounded-lg bg-bambu-dark hover:bg-bambu-dark-tertiary border border-bambu-dark-tertiary transition-colors text-left disabled:opacity-50"
            >
              <div class="w-8 h-8 rounded-full bg-red-500/20 flex items-center justify-center shrink-0">
                <XCircle class="w-4 h-4 text-red-600 dark:text-red-400" />
              </div>
              <div class="min-w-0 flex-1">
                <p class="text-white font-medium">Remove from project</p>
                <p class="text-sm text-bambu-gray truncate">Clear project assignment</p>
              </div>
              {#if removeMutation.isPending}
                <Loader2 class="w-4 h-4 animate-spin text-bambu-gray shrink-0" />
              {/if}
            </button>
            <!-- Divider -->
            {#if sortedProjects && sortedProjects.length > 0}
              <div class="flex items-center gap-2 py-2">
                <div class="flex-1 h-px bg-bambu-dark-tertiary"></div>
                <span class="text-xs text-bambu-gray">or assign to</span>
                <div class="flex-1 h-px bg-bambu-dark-tertiary"></div>
              </div>
            {/if}
            <!-- Search input -->
            {#if showSearch}
              <div class="relative">
                <Search
                  class="absolute left-3 top-1/2 -translate-y-1/2 w-4 h-4 text-bambu-gray pointer-events-none"
                />
                <input
                  type="text"
                  value={query}
                  oninput={(e) => (query = e.currentTarget.value)}
                  placeholder={$t('archives.menu.searchProjects')}
                  class="w-full pl-9 pr-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white placeholder-bambu-gray text-sm focus:border-bambu-green focus:outline-none"
                />
              </div>
            {/if}
            <!-- Project list -->
            {#each visibleProjects as project (project.id)}
              <button
                onclick={() => assignMutation.mutate(project.id)}
                disabled={isPending}
                class="w-full flex items-center gap-3 p-3 rounded-lg bg-bambu-dark hover:bg-bambu-dark-tertiary border border-bambu-dark-tertiary transition-colors text-left disabled:opacity-50"
              >
                <div
                  class="w-8 h-8 rounded-full flex items-center justify-center shrink-0"
                  style:background-color={project.color
                    ? `${project.color}20`
                    : 'rgb(var(--bambu-green) / 0.2)'}
                >
                  <FolderKanban
                    class="w-4 h-4"
                    style={'color: ' + (project.color || 'rgb(var(--bambu-green))')}
                  />
                </div>
                <div class="min-w-0 flex-1">
                  <p class="text-white font-medium truncate">{project.name}</p>
                  <p class="text-sm text-bambu-gray truncate">
                    {project.archive_count} archive{project.archive_count !== 1 ? 's' : ''}
                    {project.status && ` • ${project.status}`}
                  </p>
                </div>
                {#if assignMutation.isPending && assignMutation.variables === project.id}
                  <Loader2 class="w-4 h-4 animate-spin text-bambu-gray shrink-0" />
                {/if}
              </button>
            {/each}
            {#if !sortedProjects || sortedProjects.length === 0}
              <p class="text-center text-bambu-gray py-4">
                No projects yet. Create one from the Projects page.
              </p>
            {/if}
            {#if sortedProjects && sortedProjects.length > 0 && visibleProjects?.length === 0}
              <p class="text-center text-bambu-gray text-sm py-4">—</p>
            {/if}
          </div>
        {/if}
      </div>
      <!-- Footer -->
      <div class="flex gap-3 p-4 border-t border-bambu-dark-tertiary shrink-0">
        <Button variant="secondary" onclick={onClose} class="flex-1" disabled={isPending}>Cancel</Button>
      </div>
    </div>
  </div>
</Dialog>
