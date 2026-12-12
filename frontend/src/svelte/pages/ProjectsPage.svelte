<script lang="ts">
  import { Download, Clock, Upload, FolderKanban, Plus, CheckCircle2, Archive } from '@lucide/svelte';
  import { api } from '../../api/client';
  import { t } from '../i18n';
  import { hasPermission } from '../auth.svelte';
  import { showToast } from '../toast.svelte';
  import { queryClient, createQuery, createMutation } from './fleet/queries.svelte';
  import Button from '../Button.svelte';
  import ConfirmModal from './archives/ConfirmModal.svelte';
  import ProjectCard from './archives/ProjectCard.svelte';
  import ProjectModal from './archives/ProjectModal.svelte';
  import type { ProjectListItem, ProjectCreate, ProjectUpdate } from '../../api/client';
  import { getCurrencySymbol } from '../../utils/currency';

  let showModal = $state(false);
  let editingProject = $state<ProjectListItem | undefined>();
  let statusFilter = $state<string>('active');
  let deleteConfirm = $state<number | null>(null);

  const settingsQuery = createQuery(() => ({
    queryKey: ['settings'],
    queryFn: api.getSettings,
  }));
  const settings = $derived(settingsQuery.data);
  const currencySymbol = $derived(getCurrencySymbol(settings?.currency || 'USD'));

  const projectsQuery = createQuery(() => ({
    queryKey: ['projects', statusFilter === 'all' ? undefined : statusFilter],
    queryFn: () => api.getProjects(statusFilter === 'all' ? undefined : statusFilter),
  }));
  const projects = $derived(projectsQuery.data);
  const isLoading = $derived(projectsQuery.current.isLoading);

  const createProject = createMutation({
    mutationFn: (data: ProjectCreate) => api.createProject(data),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['projects'] });
      showModal = false;
      showToast($t('projects.toast.created'), 'success');
    },
    onError: (error: Error) => {
      showToast(error.message, 'error');
    },
  });

  const updateMutation = createMutation({
    mutationFn: ({ id, data }: { id: number; data: ProjectUpdate }) => api.updateProject(id, data),
    onSuccess: (_, { id }) => {
      void queryClient.invalidateQueries({ queryKey: ['project', id] });
      void queryClient.invalidateQueries({ queryKey: ['projects'] });
      showModal = false;
      editingProject = undefined;
      showToast($t('projects.toast.updated'), 'success');
    },
    onError: (error: Error) => {
      showToast(error.message, 'error');
    },
  });

  const deleteMutation = createMutation({
    mutationFn: (id: number) => api.deleteProject(id),
    onSuccess: () => {
      deleteConfirm = null;
      showToast($t('projects.toast.deleted'), 'success');
      void queryClient.invalidateQueries({ queryKey: ['projects'] });
    },
    onError: (error: Error) => {
      deleteConfirm = null;
      showToast(error.message, 'error');
    },
  });
  let fileInputRef = $state<HTMLInputElement>();

  const handleExportAll = async () => {
    try {
      // Export all projects as JSON (metadata only, no files)
      const allProjects = await api.getProjects();
      const exports = [];
      for (const project of allProjects) exports.push(await api.exportProjectJson(project.id));
      const blob = new Blob([JSON.stringify(exports, null, 2)], { type: 'application/json' });
      const url = URL.createObjectURL(blob);
      const a = document.createElement('a');
      a.href = url;
      a.download = `bambuddy_projects_${new Date().toISOString().split('T')[0]}.json`;
      a.click();
      URL.revokeObjectURL(url);
      showToast($t('projects.toast.exported'), 'success');
    } catch (error) {
      showToast(error instanceof Error ? error.message : $t('common.error'), 'error');
    }
  };

  const handleImportClick = () => {
    fileInputRef?.click();
  };

  async function handleFileChange(event: Event & { currentTarget: HTMLInputElement }) {
    const input = event.currentTarget;
    const file = input.files?.[0];
    if (!file || !hasPermission('projects:create')) return;
    let imported = 0;
    try {
      if (file.name.toLowerCase().endsWith('.zip')) {
        await api.importProjectFile(file);
        imported++;
      } else {
        const data: unknown = JSON.parse(await file.text());
        const entries: unknown[] = Array.isArray(data) ? data : [data];
        if (!entries.length) throw new Error($t('projects.toast.importFailed'));
        for (const project of entries) {
          if (
            !project ||
            typeof project !== 'object' ||
            !('name' in project) ||
            typeof project.name !== 'string'
          ) {
            throw new Error($t('projects.toast.importFailed'));
          }
          await api.importProject({ ...project, name: project.name });
          imported++;
        }
      }
      showToast(
        imported > 1
          ? $t('projects.toast.multipleImported', { count: imported })
          : $t('projects.toast.imported'),
        'success',
      );
    } catch (error) {
      showToast(
        `${$t('projects.toast.importFailed')}: ${error instanceof Error ? error.message : String(error)}`,
        'error',
      );
    } finally {
      if (imported) void queryClient.invalidateQueries({ queryKey: ['projects'] });
      input.value = '';
    }
  }

  const handleSave = (data: ProjectCreate & ProjectUpdate) => {
    if (editingProject) {
      updateMutation.mutate({ id: editingProject.id, data });
    } else {
      createProject.mutate(data);
    }
  };

  const handleEdit = (project: ProjectListItem) => {
    editingProject = project;
    showModal = true;
  };

  const handleDeleteClick = (id: number) => {
    deleteConfirm = id;
  };

  const handleDeleteConfirm = () => {
    if (deleteConfirm !== null) {
      deleteMutation.mutate(deleteConfirm);
    }
  };
  const projectCounts = $derived.by(() => {
    const counts = new Map<string, number>();
    for (const project of projects ?? []) counts.set(project.status, (counts.get(project.status) ?? 0) + 1);
    counts.set('all', projects?.length ?? 0);
    return counts;
  });
</script>

<div class="p-4 md:p-8 space-y-8">
  <!-- Hidden file input for import -->
  <input
    bind:this={fileInputRef}
    type="file"
    accept=".json,.zip"
    onchange={handleFileChange}
    class="hidden"
  />
  <!-- Header -->
  <div class="flex flex-col sm:flex-row sm:items-center justify-between gap-4">
    <div>
      <h1 class="text-2xl font-bold text-white flex items-center gap-3">
        <FolderKanban class="w-7 h-7 text-bambu-green" />
        {$t('projects.title')}
      </h1>
      <p class="text-bambu-gray mt-1">{$t('projects.subtitle')}</p>
    </div>
    <div class="flex gap-2 flex-wrap">
      <Button
        variant="secondary"
        onclick={handleImportClick}
        disabled={!hasPermission('projects:create')}
        title={!hasPermission('projects:create')
          ? $t('projects.noImportPermission')
          : $t('projects.importProject')}
      >
        <Upload class="w-4 h-4 mr-2" />
        {$t('projects.import')}
      </Button>
      <Button
        variant="secondary"
        onclick={handleExportAll}
        disabled={!hasPermission('projects:read')}
        title={!hasPermission('projects:read') ? $t('projects.noExportPermission') : $t('projects.exportAll')}
      >
        <Download class="w-4 h-4 mr-2" />
        {$t('projects.export')}
      </Button>
      <Button
        onclick={() => (showModal = true)}
        class="sm:w-auto w-full"
        disabled={!hasPermission('projects:create')}
        title={!hasPermission('projects:create') ? $t('projects.noCreatePermission') : undefined}
      >
        <Plus class="w-4 h-4 mr-2" />
        {$t('projects.newProject')}
      </Button>
    </div>
  </div>
  <!-- Filter tabs -->
  <div class="flex gap-1 p-1 bg-bambu-dark rounded-xl w-fit max-w-full overflow-x-auto">
    {#each [{ key: 'active', label: $t('projects.statusActive'), icon: Clock }, { key: 'completed', label: $t('projects.statusCompleted'), icon: CheckCircle2 }, { key: 'archived', label: $t('projects.statusArchived'), icon: Archive }, { key: 'all', label: $t('common.all'), icon: FolderKanban }] as { key, label, icon: Icon } (key)}
      <button
        onclick={() => (statusFilter = key)}
        class={`flex items-center gap-2 px-4 py-2 text-sm rounded-lg transition-all ${
          statusFilter === key ? 'bg-bambu-card text-white shadow-sm' : 'text-bambu-gray hover:text-white'
        }`}
      >
        <Icon class="w-4 h-4" />
        <span>{label}</span>
        {#if (projectCounts.get(key) ?? 0) > 0}
          <span
            class={`text-xs px-1.5 py-0.5 rounded-full ${
              statusFilter === key ? 'bg-bambu-green/20 text-bambu-green' : 'bg-bambu-dark-tertiary'
            }`}
          >
            {projectCounts.get(key) ?? 0}
          </span>
        {/if}
      </button>
    {/each}
  </div>
  <!-- Content -->
  {#if projectsQuery.current.isError}
    <p role="alert">{projectsQuery.current.error.message}</p>
    <Button onclick={() => projectsQuery.current.refetch()}>{$t('common.retry')}</Button>
  {:else if isLoading}
    <span role="status" class="sr-only">{$t('projects.loading')}</span>
    <div aria-busy="true" class="grid grid-cols-1 md:grid-cols-2 xl:grid-cols-3 gap-8">
      {#each [0, 1, 2] as _index}
        <div
          class="rounded-xl border border-bambu-dark-tertiary bg-bambu-card p-5 pl-6 animate-pulse motion-reduce:animate-none"
          aria-hidden="true"
        >
          <div class="flex items-center gap-3 mb-4">
            <div class="w-9 h-9 rounded-lg bg-bambu-dark flex-shrink-0"></div>
            <div class="flex-1 space-y-2">
              <div class="h-4 w-1/2 rounded bg-bambu-dark"></div>
              <div class="h-3 w-3/4 rounded bg-bambu-dark"></div>
            </div>
          </div>
          <div class="pt-3 border-t border-bambu-dark-tertiary">
            <div class="h-3 w-2/5 rounded bg-bambu-dark"></div>
          </div>
        </div>
      {/each}
    </div>
  {:else}
    {#if projects?.length === 0}
      <div class="flex flex-col items-center justify-center py-20 px-4">
        <div class="p-4 bg-bambu-dark rounded-2xl mb-4">
          <FolderKanban class="w-12 h-12 text-bambu-gray/50" />
        </div>
        <h3 class="text-lg font-medium text-white mb-2">
          {statusFilter === 'all'
            ? $t('projects.noProjects')
            : $t('projects.noProjectsFiltered', { status: statusFilter })}
        </h3>
        <p class="text-bambu-gray text-center max-w-md mb-6">
          {statusFilter === 'all'
            ? $t('projects.createFirst')
            : $t('projects.noProjectsFilteredHelp', { status: statusFilter })}
        </p>
        {#if statusFilter === 'all'}
          <Button
            onclick={() => (showModal = true)}
            disabled={!hasPermission('projects:create')}
            title={!hasPermission('projects:create') ? $t('projects.noCreatePermission') : undefined}
          >
            <Plus class="w-4 h-4 mr-2" />
            {$t('projects.createFirstButton')}
          </Button>
        {/if}
      </div>
    {:else}
      <div class="grid grid-cols-1 md:grid-cols-2 xl:grid-cols-3 gap-8">
        {#each projects as project (project.id)}
          <ProjectCard
            {project}
            onEdit={() => handleEdit(project)}
            onDelete={() => handleDeleteClick(project.id)}
          />
        {/each}
      </div>
    {/if}
  {/if}
  <!-- Delete Confirmation Modal -->
  {#if deleteConfirm !== null}
    <ConfirmModal
      title={$t('projects.deleteProject')}
      message={$t('projects.deleteConfirm')}
      confirmText={$t('projects.deleteProject')}
      variant="danger"
      onConfirm={handleDeleteConfirm}
      onCancel={() => (deleteConfirm = null)}
    />
  {/if}
  <!-- Modal -->
  {#if showModal}
    <ProjectModal
      project={editingProject}
      onClose={() => {
        showModal = false;
        editingProject = undefined;
      }}
      onSave={handleSave}
      isLoading={createProject.isPending || updateMutation.isPending}
      {currencySymbol}
    />
  {/if}
</div>
