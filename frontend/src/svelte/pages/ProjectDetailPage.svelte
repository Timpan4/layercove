<script lang="ts">
  import {
    Clock,
    Download,
    Trash2,
    Package,
    Layers,
    Printer,
    ExternalLink,
    X,
    Pencil,
    Tag,
    FolderOpen,
    Calendar,
    Copy,
    FileText,
    Loader2,
    ChevronRight,
    History,
    ArrowLeft,
    Edit3,
    CheckCircle,
    XCircle,
    ListTodo,
    AlertTriangle,
    Save,
    Plus,
    FolderTree,
    ShoppingCart,
    FileBox,
  } from '@lucide/svelte';
  import { api } from '../../api/client';
  import { t } from '../i18n';
  import { auth, hasPermission } from '../auth.svelte';
  import { navigate } from '../router';
  import { showToast } from '../toast.svelte';
  import { queryClient, createQuery, createMutation } from './fleet/queries.svelte';
  import { currentMediaToken } from './fleet/live.svelte';
  import Button from '../Button.svelte';
  import ConfirmModal from './archives/ConfirmModal.svelte';
  import ProjectModal from './archives/ProjectModal.svelte';
  import RichTextEditor from './archives/RichTextEditor.svelte';
  import PrintModal from './dispatch/PrintModal.svelte';
  import DOMPurify from 'dompurify';
  import { url } from '../router';
  import {
    parseUTCDate,
    formatDateOnly,
    formatDateTime,
    formatDurationFromHours,
    type TimeFormat,
  } from '../../utils/date';
  import type {
    ProjectUpdate,
    BOMItem,
    BOMItemCreate,
    BOMItemUpdate,
    LibraryFileListItem,
  } from '../../api/client';
  import { getCurrencySymbol } from '../../utils/currency';

  function isSlicedFilename(filename: string): boolean {
    const lower = filename.toLowerCase();
    return lower.endsWith('.gcode') || lower.endsWith('.gcode.3mf');
  }

  function formatFilament(grams: number): string {
    if (grams >= 1000) {
      return `${(grams / 1000).toFixed(2)}kg`;
    }
    return `${Math.round(grams)}g`;
  }
  function getDueDateStatus(dateString: string | null): { color: string; label: string } | null {
    if (!dateString) return null;
    const dueDate = parseUTCDate(dateString);
    if (!dueDate) return null;
    const now = new Date();
    const diffDays = Math.ceil((dueDate.getTime() - now.getTime()) / (1000 * 60 * 60 * 24));

    if (diffDays < 0)
      return { color: 'text-red-700 dark:text-red-400', label: $t('projectDetail.dueDate.overdue') };
    if (diffDays === 0)
      return { color: 'text-orange-700 dark:text-orange-400', label: $t('projectDetail.dueDate.today') };
    if (diffDays <= 3)
      return {
        color: 'text-yellow-700 dark:text-yellow-400',
        label: $t('projectDetail.dueDate.daysLeft', { count: diffDays }),
      };
    return { color: 'text-bambu-gray', label: $t('projectDetail.dueDate.daysLeft', { count: diffDays }) };
  }

  const projectId = $derived(Number($url.pathname.split('/')[2]));
  let showEditModal = $state(false);
  let editingNotes = $state(false);
  let notesContent = $state('');
  let printFile = $state<LibraryFileListItem | null>(null);

  const projectQuery = createQuery(() => ({
    queryKey: ['project', projectId],
    queryFn: () => api.getProject(projectId),
    enabled: projectId > 0,
  }));
  const project = $derived(projectQuery.data);
  const projectLoading = $derived(projectQuery.current.isLoading);
  const projectError = $derived(projectQuery.current.error);

  const archivesQuery = createQuery(() => ({
    queryKey: ['project-archives', projectId],
    queryFn: () => api.getProjectArchives(projectId),
    enabled: projectId > 0,
  }));
  const archives = $derived(archivesQuery.data);
  const archivesLoading = $derived(archivesQuery.current.isLoading);

  const bomItemsQuery = createQuery(() => ({
    queryKey: ['project-bom', projectId],
    queryFn: () => api.getProjectBOM(projectId),
    enabled: projectId > 0,
  }));
  const bomItems = $derived(bomItemsQuery.data);
  const bomLoading = $derived(bomItemsQuery.current.isLoading);

  const timelineQuery = createQuery(() => ({
    queryKey: ['project-timeline', projectId],
    queryFn: () => api.getProjectTimeline(projectId, 20),
    enabled: projectId > 0,
  }));
  const timeline = $derived(timelineQuery.data);
  const timelineLoading = $derived(timelineQuery.current.isLoading);

  const settingsQuery = createQuery(() => ({
    queryKey: ['settings'],
    queryFn: api.getSettings,
  }));
  const settings = $derived(settingsQuery.data);

  const linkedFoldersQuery = createQuery(() => ({
    queryKey: ['project-folders', projectId],
    queryFn: () => api.getLibraryFoldersByProject(projectId),
    enabled: projectId > 0,
  }));
  const linkedFolders = $derived(linkedFoldersQuery.data);

  const allProjectFilesQuery = createQuery(() => ({
    queryKey: ['project-files', projectId],
    queryFn: () => api.getLibraryFiles(null, false, projectId),
    enabled: projectId > 0,
  }));
  const allProjectFiles = $derived(allProjectFilesQuery.data);
  const projectFilesLoading = $derived(allProjectFilesQuery.current.isLoading);
  const filesByFolder = $derived.by(() => {
    const map = new Map<number, LibraryFileListItem[]>();
    for (const file of allProjectFiles ?? []) {
      if (file.folder_id != null) {
        const arr = map.get(file.folder_id) ?? [];
        arr.push(file);
        map.set(file.folder_id, arr);
      }
    }
    return map;
  });
  const currency = $derived(getCurrencySymbol(settings?.currency || 'USD'));
  const timeFormat: TimeFormat = $derived(settings?.time_format || 'system');

  const updateMutation = createMutation({
    mutationFn: (data: ProjectUpdate) => api.updateProject(projectId, data),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['project', projectId] });
      queryClient.invalidateQueries({ queryKey: ['projects'] });
      showEditModal = false;
      editingNotes = false;
      showToast($t('projectDetail.toast.projectUpdated'), 'success');
    },
    onError: (error: Error) => {
      showToast(error.message, 'error');
    },
  });

  const handleStartEditNotes = () => {
    notesContent = project?.notes || '';
    editingNotes = true;
  };

  const handleSaveNotes = () => {
    updateMutation.mutate({ notes: notesContent });
  };

  const handleCancelNotes = () => {
    editingNotes = false;
    notesContent = '';
  };
  let newBomName = $state('');
  let newBomQty = $state(1);
  let newBomPrice = $state('');
  let newBomUrl = $state('');
  let newBomRemarks = $state('');
  let showBomForm = $state(false);
  let hideBomCompleted = $state(false);
  let editingBomItem = $state<BOMItem | null>(null);
  let editBomName = $state('');
  let editBomQty = $state(1);
  let editBomPrice = $state('');
  let editBomUrl = $state('');
  let editBomRemarks = $state('');
  let confirmModal = $state<{
    isOpen: boolean;
    title: string;
    message: string;
    onConfirm: () => void;
  }>({ isOpen: false, title: '', message: '', onConfirm: () => {} });

  const createBomMutation = createMutation({
    mutationFn: (data: BOMItemCreate) => api.createBOMItem(projectId, data),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: ['project-bom', projectId] });
      void queryClient.invalidateQueries({ queryKey: ['project-timeline', projectId] });
      queryClient.invalidateQueries({ queryKey: ['project', projectId] });
      newBomName = '';
      newBomQty = 1;
      newBomPrice = '';
      newBomUrl = '';
      newBomRemarks = '';
      showBomForm = false;
      showToast($t('projectDetail.toast.partAdded'), 'success');
    },
    onError: (error: Error) => showToast(error.message, 'error'),
  });

  const updateBomMutation = createMutation({
    mutationFn: ({ itemId, data }: { itemId: number; data: BOMItemUpdate }) =>
      api.updateBOMItem(projectId, itemId, data),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: ['project-bom', projectId] });
      void queryClient.invalidateQueries({ queryKey: ['project-timeline', projectId] });
      queryClient.invalidateQueries({ queryKey: ['project', projectId] });
      editingBomItem = null;
    },
    onError: (error: Error) => showToast(error.message, 'error'),
  });

  const deleteBomMutation = createMutation({
    mutationFn: (itemId: number) => api.deleteBOMItem(projectId, itemId),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: ['project-bom', projectId] });
      void queryClient.invalidateQueries({ queryKey: ['project-timeline', projectId] });
      queryClient.invalidateQueries({ queryKey: ['project', projectId] });
      showToast($t('projectDetail.toast.partRemoved'), 'success');
    },
    onError: (error: Error) => showToast(error.message, 'error'),
  });

  const handleAddBomItem = (e: SubmitEvent) => {
    e.preventDefault();
    if (!newBomName.trim()) return;
    createBomMutation.mutate({
      name: newBomName.trim(),
      quantity_needed: newBomQty,
      unit_price: newBomPrice ? parseFloat(newBomPrice) : undefined,
      sourcing_url: newBomUrl.trim() || undefined,
      remarks: newBomRemarks.trim() || undefined,
    });
  };

  const handleToggleAcquired = (item: BOMItem) => {
    const newQty = item.is_complete ? 0 : item.quantity_needed;
    updateBomMutation.mutate({
      itemId: item.id,
      data: { quantity_acquired: newQty },
    });
  };

  const handleDeleteBomItem = (itemId: number, itemName: string) => {
    confirmModal = {
      isOpen: true,
      title: $t('projectDetail.bom.deletePart'),
      message: $t('projectDetail.bom.deleteConfirm', { name: itemName }),
      onConfirm: () => {
        confirmModal.isOpen = false;
        deleteBomMutation.mutate(itemId);
      },
    };
  };

  const handleEditBomItem = (item: BOMItem) => {
    editingBomItem = item;
    editBomName = item.name;
    editBomQty = item.quantity_needed;
    editBomPrice = item.unit_price?.toString() || '';
    editBomUrl = item.sourcing_url || '';
    editBomRemarks = item.remarks || '';
  };

  const handleSaveBomEdit = (e: SubmitEvent) => {
    e.preventDefault();
    if (!editingBomItem || !editBomName.trim()) return;
    updateBomMutation.mutate({
      itemId: editingBomItem.id,
      data: {
        name: editBomName.trim(),
        quantity_needed: editBomQty,
        unit_price: editBomPrice ? parseFloat(editBomPrice) : undefined,
        sourcing_url: editBomUrl.trim() || undefined,
        remarks: editBomRemarks.trim() || undefined,
      },
    });
  };

  const handleCancelBomEdit = () => {
    editingBomItem = null;
  };

  const handleExportProject = async () => {
    try {
      const { blob, filename } = await api.exportProjectZip(Number(projectId));
      const url = URL.createObjectURL(blob);
      const a = document.createElement('a');
      a.href = url;
      a.download = filename || `${project?.name || 'project'}_${new Date().toISOString().split('T')[0]}.zip`;
      a.click();
      URL.revokeObjectURL(url);
      showToast($t('projectDetail.toast.projectExported'), 'success');
    } catch (error) {
      showToast(error instanceof Error ? error.message : $t('common.error'), 'error');
    }
  };

  const createTemplateMutation = createMutation({
    mutationFn: () => api.createTemplateFromProject(projectId),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['projects'] });
      showToast($t('projectDetail.toast.templateCreated'), 'success');
    },
    onError: (error: Error) => showToast(error.message, 'error'),
  });

  const formatTimelineDate = (timestamp: string) => {
    return formatDateTime(timestamp, timeFormat, {
      month: 'short',
      day: 'numeric',
      hour: '2-digit',
      minute: '2-digit',
    });
  };
  const stats = $derived(project?.stats);
  const platesProgressPercent = $derived(stats?.progress_percent ?? 0);
  const partsProgressPercent = $derived(stats?.parts_progress_percent ?? 0);
  const dueDateStatus = $derived(getDueDateStatus(project?.due_date ?? null));
  const totalCost = $derived(stats ? stats.estimated_cost + stats.total_energy_cost + stats.bom_cost : 0);
  const colors = {
    active: 'bg-bambu-green/20 text-bambu-green',
    completed: 'bg-blue-100 dark:bg-blue-500/20 text-blue-700 dark:text-blue-400',
    archived: 'bg-bambu-gray/20 text-bambu-gray',
  };
  const labels: Record<string, string> = {
    active: $t('projectDetail.status.active'),
    completed: $t('projectDetail.status.completed'),
    archived: $t('projectDetail.status.archived'),
  };
  const config = $derived({
    low: { color: 'bg-gray-500/20 text-gray-400', label: $t('projectDetail.priority.low') },
    normal: {
      color: 'bg-blue-100 dark:bg-blue-500/20 text-blue-700 dark:text-blue-400',
      label: $t('projectDetail.priority.normal'),
    },
    high: {
      color: 'bg-orange-100 dark:bg-orange-500/20 text-orange-700 dark:text-orange-400',
      label: $t('projectDetail.priority.high'),
    },
    urgent: {
      color: 'bg-red-100 dark:bg-red-500/20 text-red-700 dark:text-red-400',
      label: $t('projectDetail.priority.urgent'),
    },
  });
</script>

{#snippet statusBadge(status: string)}
  {@const color = colors[status as keyof typeof colors] || colors.active}
  <span class={`px-2 py-1 rounded text-sm font-medium ${color}`}>
    {labels[status] || status.charAt(0).toUpperCase() + status.slice(1)}
  </span>
{/snippet}

{#snippet priorityBadge(priority: string)}
  {@const { color, label } = config[priority as keyof typeof config] || config.normal}
  <span class={`px-2 py-1 rounded text-xs font-medium flex items-center gap-1 ${color}`}>
    {#if priority === 'urgent'}
      <AlertTriangle class="w-3 h-3" />
    {/if}
    {label}
  </span>
{/snippet}

{#snippet statCard(Icon: typeof Clock, label: string, value: string, color: string)}
  <div class="bg-bambu-dark-secondary rounded-xl border border-bambu-dark-tertiary card-shadow">
    <div class="p-4">
      <div class="flex items-center gap-3">
        <div class={`p-2 rounded-lg bg-bambu-dark ${color}`}><Icon class="w-5 h-5" /></div>
        <div>
          <p class="text-sm text-bambu-gray">{label}</p>
          <p class="text-xl font-semibold text-white">{value}</p>
        </div>
      </div>
    </div>
  </div>
{/snippet}

{#if projectLoading}
  <div class="flex items-center justify-center py-24">
    <Loader2 class="w-8 h-8 animate-spin text-bambu-green" />
  </div>
{:else if projectError || !project}
  <div class="text-center py-24">
    <p class="text-bambu-gray">
      {projectError
        ? `${$t('common.error')}: ${(projectError as Error).message}`
        : $t('projectDetail.notFound')}
    </p>
    <Button variant="secondary" class="mt-4" onclick={() => navigate('/projects')}>
      {$t('projectDetail.backToProjects')}
    </Button>
  </div>
{:else}
  <div class="p-4 md:p-8 space-y-8">
    <!-- Breadcrumb -->
    <div class="flex items-center gap-2 text-sm text-bambu-gray">
      <a href={'/projects'} class="hover:text-white transition-colors">{$t('nav.projects')}</a>
      <ChevronRight class="w-4 h-4" />
      <span class="text-white">{project.name}</span>
    </div>
    <!-- Header -->
    <div class="flex flex-wrap items-start justify-between gap-3">
      <div class="flex items-center gap-4">
        <button
          aria-label={$t('projectDetail.backToProjects')}
          onclick={() => navigate('/projects')}
          class="p-2 rounded-lg bg-bambu-card hover:bg-bambu-dark-tertiary transition-colors"
        >
          <ArrowLeft class="w-5 h-5 text-bambu-gray" />
        </button>
        <div class="flex items-center gap-3">
          <div
            class="w-4 h-4 rounded-full shrink-0"
            style:background-color={project.color || '#6b7280'}
          ></div>
          <div>
            <h1 class="text-2xl font-bold text-white">{project.name}</h1>
            {#if project.description}
              <p class="text-bambu-gray mt-1">{project.description}</p>
            {/if}
          </div>
        </div>
        {@render statusBadge(project.status)}
      </div>
      <div class="flex gap-2">
        <Button
          variant="secondary"
          onclick={handleExportProject}
          disabled={!hasPermission('projects:read')}
          title={!hasPermission('projects:read')
            ? $t('projectDetail.noExportPermission')
            : $t('projectDetail.exportProject')}
        >
          <Download class="w-4 h-4 mr-2" />
          {$t('projectDetail.export')}
        </Button>
        <Button
          onclick={() => (showEditModal = true)}
          disabled={!hasPermission('projects:update')}
          title={!hasPermission('projects:update') ? $t('projectDetail.noEditPermission') : undefined}
        >
          <Edit3 class="w-4 h-4 mr-2" />
          {$t('common.edit')}
        </Button>
      </div>
    </div>
    <!-- Progress bars (if targets set) -->
    {#if project.target_count || project.target_parts_count}
      <div class="bg-bambu-dark-secondary rounded-xl border border-bambu-dark-tertiary card-shadow">
        <div class="p-4 space-y-4">
          <!-- Plates progress -->
          {#if project.target_count}
            <div>
              <div class="flex items-center justify-between mb-2">
                <span class="text-sm text-bambu-gray">{$t('projectDetail.progress.platesProgress')}</span>
                <span class="text-sm font-medium text-white">
                  {stats?.total_archives || 0} / {project.target_count}
                  {$t('projectDetail.progress.printJobs')}
                </span>
              </div>
              <div class="h-3 bg-bambu-dark rounded-full overflow-hidden">
                <div
                  class="h-full transition-all duration-500"
                  style:width={`${Math.min(platesProgressPercent, 100)}%`}
                  style:background-color={platesProgressPercent >= 100
                    ? '#22c55e'
                    : project.color || '#6b7280'}
                ></div>
              </div>
              <div class="flex justify-between mt-1">
                <span class="text-xs text-bambu-gray/70">
                  {$t('projectDetail.progress.percentComplete', {
                    percent: platesProgressPercent.toFixed(0),
                  })}
                </span>
                {#if stats?.remaining_prints != null && stats.remaining_prints > 0}
                  <span class="text-xs text-bambu-gray/70">
                    {$t('projectDetail.progress.remaining', { count: stats.remaining_prints })}
                  </span>
                {/if}
              </div>
            </div>
          {/if}
          <!-- Parts progress -->
          {#if project.target_parts_count}
            <div>
              <div class="flex items-center justify-between mb-2">
                <span class="text-sm text-bambu-gray">{$t('projectDetail.progress.partsProgress')}</span>
                <span class="text-sm font-medium text-white">
                  {stats?.completed_prints || 0} / {project.target_parts_count}
                  {$t('projectDetail.progress.parts')}
                </span>
              </div>
              <div class="h-3 bg-bambu-dark rounded-full overflow-hidden">
                <div
                  class="h-full transition-all duration-500"
                  style:width={`${Math.min(partsProgressPercent, 100)}%`}
                  style:background-color={partsProgressPercent >= 100
                    ? '#22c55e'
                    : project.color || '#6b7280'}
                ></div>
              </div>
              <div class="flex justify-between mt-1">
                <span class="text-xs text-bambu-gray/70">
                  {$t('projectDetail.progress.percentComplete', { percent: partsProgressPercent.toFixed(0) })}
                </span>
                {#if stats?.remaining_parts != null && stats.remaining_parts > 0}
                  <span class="text-xs text-bambu-gray/70">
                    {$t('projectDetail.progress.remaining', { count: stats.remaining_parts })}
                  </span>
                {/if}
              </div>
            </div>
          {/if}
        </div>
      </div>
    {/if}
    <!-- Stats grid -->
    {#if stats}
      <div class="grid grid-cols-2 md:grid-cols-4 gap-4">
        <div class="bg-bambu-dark-secondary rounded-xl border border-bambu-dark-tertiary card-shadow">
          <div class="p-4">
            <div class="flex items-center gap-3">
              <div class="p-2 rounded-lg bg-bambu-dark text-bambu-green"><Package class="w-5 h-5" /></div>
              <div>
                <p class="text-sm text-bambu-gray">{$t('projectDetail.stats.printJobs')}</p>
                <p class="text-xl font-semibold text-white">
                  {stats.total_archives}
                  <span class="text-sm font-normal text-bambu-gray">{$t('projectDetail.stats.total')}</span>
                </p>
                {#if stats.failed_prints > 0}
                  <p class="text-sm text-status-error">
                    {$t('projectDetail.stats.failed', { count: stats.failed_prints })}
                  </p>
                {/if}
                <p class="text-sm text-bambu-gray">
                  {$t('projectDetail.stats.partsPrinted', { count: stats.completed_prints })}
                </p>
              </div>
            </div>
          </div>
        </div>
        {@render statCard(
          Clock,
          $t('projectDetail.stats.printTime'),
          formatDurationFromHours(stats.total_print_time_hours),
          'text-yellow-600 dark:text-yellow-400',
        )}
        {@render statCard(
          Printer,
          $t('projectDetail.stats.filamentUsed'),
          formatFilament(stats.total_filament_grams),
          'text-purple-600 dark:text-purple-400',
        )}
      </div>
    {/if}
    <!-- Cost tracking -->
    {#if stats && (stats.estimated_cost > 0 || totalCost > 0 || project.budget !== null)}
      <div class="bg-bambu-dark-secondary rounded-xl border border-bambu-dark-tertiary card-shadow">
        <div class="p-4">
          <h2 class="text-lg font-semibold text-white mb-3">{$t('projectDetail.cost.title')}</h2>
          <div class="grid grid-cols-2 md:grid-cols-4 gap-4">
            <div>
              <p class="text-xs text-bambu-gray uppercase">{$t('projectDetail.cost.filamentCost')}</p>
              <p class="text-lg font-semibold text-white">{currency}{stats.estimated_cost.toFixed(2)}</p>
            </div>
            {#if stats.total_energy_kwh > 0}
              <div>
                <p class="text-xs text-bambu-gray uppercase">{$t('projectDetail.cost.energy')}</p>
                <p class="text-lg font-semibold text-white">
                  {stats.total_energy_kwh.toFixed(3)} kWh
                  {#if stats.total_energy_cost > 0}
                    <span class="text-sm text-bambu-gray ml-1">
                      ({currency}{stats.total_energy_cost.toFixed(2)})
                    </span>
                  {/if}
                </p>
              </div>
            {/if}
            {#if totalCost > 0}
              <div>
                <p class="text-xs text-bambu-gray uppercase">{$t('projectDetail.cost.totalCost')}</p>
                <p class="text-lg font-semibold text-bambu-green">{currency}{totalCost.toFixed(2)}</p>
                {#if stats.bom_cost > 0}
                  <p class="text-xs text-bambu-gray/70">{$t('projectDetail.cost.includesBom')}</p>
                {/if}
              </div>
            {/if}
            {#if project.budget !== null}
              {@const remaining = project.budget - totalCost}
              <div>
                <p class="text-xs text-bambu-gray uppercase">{$t('projectDetail.cost.budget')}</p>
                <p class="text-sm text-bambu-gray">
                  {$t('projectDetail.cost.total')}:
                  <span class="text-white font-semibold">{currency}{project.budget.toFixed(2)}</span>
                </p>
                <p
                  class={`text-sm ${remaining >= 0 ? 'text-bambu-green' : 'text-red-700 dark:text-red-400'}`}
                >
                  {$t('projectDetail.cost.remaining')}:
                  <span class="font-semibold">{currency}{remaining.toFixed(2)}</span>
                </p>
              </div>
            {/if}
          </div>
        </div>
      </div>
    {/if}
    <!-- Sub-projects -->
    {#if project.children && project.children.length > 0}
      <div class="bg-bambu-dark-secondary rounded-xl border border-bambu-dark-tertiary card-shadow">
        <div class="p-4">
          <h2 class="text-lg font-semibold text-white flex items-center gap-2 mb-3">
            <FolderTree class="w-5 h-5" />
            {$t('projectDetail.subProjects.title', { count: project.children.length })}
          </h2>
          <div class="space-y-2">
            {#each project.children as child (child.id)}
              <a
                href={`/projects/${child.id}`}
                class="flex items-center justify-between p-3 bg-bambu-dark rounded-lg hover:bg-bambu-dark-tertiary transition-colors"
              >
                <div class="flex items-center gap-3">
                  <div class="w-3 h-3 rounded-full" style:background-color={child.color || '#6b7280'}></div>
                  <span class="text-white">{child.name}</span>
                  <span
                    class={`text-xs px-2 py-0.5 rounded ${
                      child.status === 'completed'
                        ? 'bg-status-ok/20 text-status-ok'
                        : child.status === 'archived'
                          ? 'bg-bambu-gray/20 text-bambu-gray'
                          : 'bg-blue-100 dark:bg-blue-500/20 text-blue-700 dark:text-blue-400'
                    }`}
                  >
                    {child.status}
                  </span>
                </div>
                {#if child.progress_percent !== null}
                  <span class="text-sm text-bambu-gray">{child.progress_percent.toFixed(0)}%</span>
                {/if}
              </a>
            {/each}
          </div>
        </div>
      </div>
    {/if}
    <!-- Parent project link -->
    {#if project.parent_id && project.parent_name}
      <div class="flex items-center gap-2 text-sm">
        <Layers class="w-4 h-4 text-bambu-gray" />
        <span class="text-bambu-gray">{$t('projectDetail.partOf')}</span>
        <a href={`/projects/${project.parent_id}`} class="text-bambu-green hover:underline">
          {project.parent_name}
        </a>
      </div>
    {/if}
    <!-- Meta info row - Tags, Due Date, Priority -->
    {#if project.tags || project.due_date || project.priority !== 'normal'}
      <div class="flex flex-wrap items-center gap-4">
        <!-- Priority -->
        {#if project.priority && project.priority !== 'normal'}
          <div class="flex items-center gap-2">
            <span class="text-xs text-bambu-gray uppercase">{$t('projectDetail.priorityLabel')}</span>
            {@render priorityBadge(project.priority)}
          </div>
        {/if}
        <!-- Due Date -->
        {#if project.due_date}
          <div class="flex items-center gap-2">
            <Calendar class="w-4 h-4 text-bambu-gray" />
            <span class="text-sm text-white">
              {formatDateOnly(project.due_date, { year: 'numeric', month: 'short', day: 'numeric' })}
            </span>
            {#if dueDateStatus}
              <span class={`text-xs ${dueDateStatus.color}`}>({dueDateStatus.label})</span>
            {/if}
          </div>
        {/if}
        <!-- Tags -->
        {#if project.tags}
          <div class="flex items-center gap-2">
            <Tag class="w-4 h-4 text-bambu-gray" />
            <div class="flex flex-wrap gap-1">
              {#each project.tags.split(',') as tag}
                <span class="px-2 py-0.5 bg-bambu-dark-tertiary text-bambu-gray text-xs rounded">
                  {tag.trim()}
                </span>
              {/each}
            </div>
          </div>
        {/if}
      </div>
    {/if}
    <!-- Notes section -->
    <div class="bg-bambu-dark-secondary rounded-xl border border-bambu-dark-tertiary card-shadow">
      <div class="p-4">
        <div class="flex items-center justify-between mb-3">
          <h2 class="text-lg font-semibold text-white flex items-center gap-2">
            <FileText class="w-5 h-5" />
            {$t('projectDetail.notes.title')}
          </h2>
          {#if !editingNotes}
            <Button
              variant="secondary"
              size="sm"
              onclick={handleStartEditNotes}
              disabled={!hasPermission('projects:update')}
              title={!hasPermission('projects:update')
                ? $t('projectDetail.notes.noEditPermission')
                : undefined}
            >
              <Edit3 class="w-4 h-4 mr-1" />
              {$t('common.edit')}
            </Button>
          {:else}
            <div class="flex gap-2">
              <Button
                variant="secondary"
                size="sm"
                onclick={handleCancelNotes}
                disabled={updateMutation.isPending}
              >
                <X class="w-4 h-4 mr-1" />
                {$t('common.cancel')}
              </Button>
              <Button size="sm" onclick={handleSaveNotes} disabled={updateMutation.isPending}>
                {#if updateMutation.isPending}
                  <Loader2 class="w-4 h-4 animate-spin mr-1" />
                {:else}
                  <Save class="w-4 h-4 mr-1" />
                {/if}
                {$t('common.save')}
              </Button>
            </div>
          {/if}
        </div>
        {#if editingNotes}
          <RichTextEditor
            content={notesContent}
            onChange={(value) => (notesContent = value)}
            placeholder={$t('projectDetail.notes.placeholder')}
          />
        {:else}
          {#if project.notes}
            <div class="prose prose-invert prose-sm max-w-none">
              {@html DOMPurify.sanitize(project.notes)}
            </div>
          {:else}
            <p class="text-bambu-gray/70 text-sm italic">{$t('projectDetail.notes.empty')}</p>
          {/if}
        {/if}
      </div>
    </div>
    <!-- Files section - linked folders from File Manager with printable files -->
    <div class="bg-bambu-dark-secondary rounded-xl border border-bambu-dark-tertiary card-shadow">
      <div class="p-4">
        <div class="flex items-center justify-between mb-3">
          <h2 class="text-lg font-semibold text-white flex items-center gap-2">
            <FolderOpen class="w-5 h-5" />
            {$t('projectDetail.files.title')}
          </h2>
        </div>
        <p class="text-xs text-bambu-gray mb-3">
          <a href={'/files'} class="text-bambu-green hover:underline">
            {$t('projectDetail.files.linkFolders')}
          </a>
          {' '}{$t('projectDetail.files.forQuickAccess')}
        </p>
        {#if linkedFolders && linkedFolders.length > 0}
          <div class="space-y-4">
            {#each linkedFolders as folder}
              {@const files = filesByFolder.get(folder.id) ?? []}
              {@const isLoading = projectFilesLoading}
              <div>
                <!-- Folder header — links to File Manager -->
                <a
                  href={`/files?folder=${folder.id}`}
                  class="flex items-center justify-between p-3 bg-bambu-dark rounded-lg hover:bg-bambu-dark-tertiary transition-colors mb-2"
                >
                  <div class="flex items-center gap-3 min-w-0">
                    <FolderOpen class="w-5 h-5 text-bambu-green shrink-0" />
                    <div class="min-w-0">
                      <p class="text-sm text-white truncate">{folder.name}</p>
                      <p class="text-xs text-bambu-gray">
                        {$t('projectDetail.files.fileCount', { count: folder.file_count })}
                      </p>
                    </div>
                  </div>
                  <ChevronRight class="w-4 h-4 text-bambu-gray shrink-0" />
                </a>
                <!-- File list within the folder -->
                {#if isLoading}
                  <div class="flex items-center gap-2 px-3 py-2 text-bambu-gray text-sm">
                    <Loader2 class="w-4 h-4 animate-spin" />
                  </div>
                {:else}
                  {#if files.length === 0}
                    <p class="text-bambu-gray/60 text-xs italic px-3">{$t('projectDetail.files.noFiles')}</p>
                  {:else}
                    <div class="space-y-1 pl-3">
                      {#each files as file}
                        {@const printable = isSlicedFilename(file.filename)}
                        <div
                          class="flex items-center gap-3 p-2 rounded-lg hover:bg-bambu-dark-tertiary transition-colors"
                        >
                          <!-- Thumbnail -->
                          <div
                            class="w-10 h-10 shrink-0 rounded bg-bambu-dark overflow-hidden flex items-center justify-center"
                          >
                            {#if file.thumbnail_path}
                              <img
                                src={auth.authEnabled && !currentMediaToken()
                                  ? undefined
                                  : api.getLibraryFileThumbnailUrl(file.id)}
                                alt={file.print_name || file.filename}
                                class="w-full h-full object-cover"
                              />
                            {:else}
                              <FileBox class="w-5 h-5 text-bambu-gray/40" />
                            {/if}
                          </div>
                          <!-- Name + type badge -->
                          <div class="flex-1 min-w-0">
                            <p class="text-sm text-white truncate" title={file.print_name || file.filename}>
                              {file.print_name || file.filename}
                            </p>
                            <span
                              class={`text-xs px-1.5 py-0.5 rounded font-medium ${
                                file.file_type === '3mf'
                                  ? 'bg-bambu-green/20 text-bambu-green'
                                  : file.file_type === 'gcode' || file.file_type === 'gcode.3mf'
                                    ? 'bg-blue-100 dark:bg-blue-500/20 text-blue-700 dark:text-blue-400'
                                    : 'bg-bambu-gray/20 text-bambu-gray'
                              }`}
                            >
                              {file.file_type.toUpperCase()}
                            </span>
                          </div>
                          <!-- Print actions for sliced files -->
                          {#if printable}
                            <div class="flex items-center gap-1 shrink-0">
                              <button
                                onclick={() => (printFile = file)}
                                title={$t('common.print')}
                                class="p-1.5 rounded hover:bg-bambu-green/20 text-bambu-green transition-colors"
                              >
                                <Printer class="w-4 h-4" />
                              </button>
                            </div>
                          {/if}
                        </div>
                      {/each}
                    </div>
                  {/if}
                {/if}
              </div>
            {/each}
          </div>
        {:else}
          <p class="text-bambu-gray/70 text-sm italic">{$t('projectDetail.files.empty')}</p>
        {/if}
      </div>
    </div>
    <!-- BOM Section - Parts to source/purchase -->
    <div class="bg-bambu-dark-secondary rounded-xl border border-bambu-dark-tertiary card-shadow">
      <div class="p-4">
        <div class="flex items-center justify-between mb-4">
          <h2 class="text-lg font-semibold text-white flex items-center gap-2">
            <ShoppingCart class="w-5 h-5" />
            {$t('projectDetail.bom.title')}
            {#if stats && stats.bom_total_items > 0}
              <span class="text-sm font-normal text-bambu-gray">
                ({$t('projectDetail.bom.acquired', {
                  completed: stats.bom_completed_items,
                  total: stats.bom_total_items,
                })})
              </span>
            {/if}
          </h2>
          <div class="flex items-center gap-2">
            {#if bomItems && bomItems.some((item) => item.is_complete)}
              <button
                onclick={() => (hideBomCompleted = !hideBomCompleted)}
                class={`text-xs px-2 py-1 rounded transition-colors ${
                  hideBomCompleted
                    ? 'bg-bambu-green/20 text-bambu-green'
                    : 'bg-bambu-dark text-bambu-gray hover:text-white'
                }`}
              >
                {hideBomCompleted ? $t('projectDetail.bom.showAll') : $t('projectDetail.bom.hideDone')}
              </button>
            {/if}
            {#if !showBomForm}
              <Button
                variant="secondary"
                size="sm"
                onclick={() => (showBomForm = true)}
                disabled={!hasPermission('projects:update')}
                title={!hasPermission('projects:update')
                  ? $t('projectDetail.bom.noAddPermission')
                  : undefined}
              >
                <Plus class="w-4 h-4 mr-1" />
                {$t('projectDetail.bom.addPart')}
              </Button>
            {/if}
          </div>
        </div>
        <!-- Add BOM item form -->
        {#if showBomForm}
          <form onsubmit={handleAddBomItem} class="bg-bambu-dark rounded-lg p-4 mb-4 space-y-3">
            <div class="grid grid-cols-1 md:grid-cols-2 gap-3">
              <input
                type="text"
                {@attach (node) => node.focus()}
                value={newBomName}
                oninput={(e) => (newBomName = e.currentTarget.value)}
                class="bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded px-3 py-2 text-sm text-white placeholder-bambu-gray focus:outline-none focus:border-bambu-green"
                placeholder={$t('projectDetail.bom.partNamePlaceholder')}
              />
              <div class="flex gap-2">
                <label for="project-bom-quantity" class="flex flex-col gap-1 text-xs text-bambu-gray">
                  <span>{$t('projectDetail.bom.qty')}</span>
                  <input
                    id="project-bom-quantity"
                    type="number"
                    value={newBomQty}
                    oninput={(e) => (newBomQty = parseInt(e.currentTarget.value) || 1)}
                    class="w-20 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded px-3 py-2 text-sm text-white focus:outline-none focus:border-bambu-green"
                    min="1"
                    placeholder={$t('projectDetail.bom.qty')}
                  />
                </label>
                <label
                  for="project-bom-price"
                  class="flex flex-1 min-w-0 flex-col gap-1 text-xs text-bambu-gray"
                >
                  <span>{$t('projectDetail.bom.price', { currency })}</span>
                  <input
                    id="project-bom-price"
                    type="number"
                    step="0.01"
                    value={newBomPrice}
                    oninput={(e) => (newBomPrice = e.currentTarget.value)}
                    class="flex-1 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded px-3 py-2 text-sm text-white placeholder-bambu-gray focus:outline-none focus:border-bambu-green"
                    placeholder={$t('projectDetail.bom.price', { currency })}
                  />
                </label>
              </div>
            </div>
            <input
              type="url"
              value={newBomUrl}
              oninput={(e) => (newBomUrl = e.currentTarget.value)}
              class="w-full bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded px-3 py-2 text-sm text-white placeholder-bambu-gray focus:outline-none focus:border-bambu-green"
              placeholder={$t('projectDetail.bom.sourcingUrlPlaceholder')}
            />
            <input
              type="text"
              value={newBomRemarks}
              oninput={(e) => (newBomRemarks = e.currentTarget.value)}
              class="w-full bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded px-3 py-2 text-sm text-white placeholder-bambu-gray focus:outline-none focus:border-bambu-green"
              placeholder={$t('projectDetail.bom.remarksPlaceholder')}
            />
            <div class="flex justify-end gap-2">
              <Button type="button" variant="secondary" size="sm" onclick={() => (showBomForm = false)}>
                {$t('common.cancel')}
              </Button>
              <Button type="submit" size="sm" disabled={!newBomName.trim() || createBomMutation.isPending}>
                {#if createBomMutation.isPending}
                  <Loader2 class="w-4 h-4 animate-spin" />
                {:else}
                  {$t('projectDetail.bom.addPart')}
                {/if}
              </Button>
            </div>
          </form>
        {/if}
        {#if bomLoading}
          <div class="flex items-center justify-center py-4">
            <Loader2 class="w-6 h-6 animate-spin text-bambu-green" />
          </div>
        {:else}
          {#if bomItems && bomItems.length > 0}
            <div class="space-y-2">
              {#each bomItems.filter((item) => !hideBomCompleted || !item.is_complete) as item (item.id)}
                <div
                  class={`p-3 rounded-lg transition-colors ${
                    item.is_complete ? 'bg-status-ok/10' : 'bg-bambu-dark'
                  }`}
                >
                  {#if editingBomItem?.id === item.id}
                    <form onsubmit={handleSaveBomEdit} class="space-y-3">
                      <div class="grid grid-cols-1 md:grid-cols-2 gap-3">
                        <input
                          type="text"
                          {@attach (node) => node.focus()}
                          value={editBomName}
                          oninput={(e) => (editBomName = e.currentTarget.value)}
                          class="bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded px-3 py-2 text-sm text-white placeholder-bambu-gray focus:outline-none focus:border-bambu-green"
                          placeholder={$t('projectDetail.bom.partName')}
                        />
                        <div class="flex gap-2">
                          <input
                            type="number"
                            value={editBomQty}
                            oninput={(e) => (editBomQty = parseInt(e.currentTarget.value) || 1)}
                            class="w-20 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded px-3 py-2 text-sm text-white focus:outline-none focus:border-bambu-green"
                            min="1"
                            placeholder={$t('projectDetail.bom.qty')}
                          />
                          <input
                            type="number"
                            step="0.01"
                            value={editBomPrice}
                            oninput={(e) => (editBomPrice = e.currentTarget.value)}
                            class="flex-1 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded px-3 py-2 text-sm text-white placeholder-bambu-gray focus:outline-none focus:border-bambu-green"
                            placeholder={$t('projectDetail.bom.price', { currency })}
                          />
                        </div>
                      </div>
                      <input
                        type="url"
                        value={editBomUrl}
                        oninput={(e) => (editBomUrl = e.currentTarget.value)}
                        class="w-full bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded px-3 py-2 text-sm text-white placeholder-bambu-gray focus:outline-none focus:border-bambu-green"
                        placeholder={$t('projectDetail.bom.sourcingUrlPlaceholder')}
                      />
                      <input
                        type="text"
                        value={editBomRemarks}
                        oninput={(e) => (editBomRemarks = e.currentTarget.value)}
                        class="w-full bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded px-3 py-2 text-sm text-white placeholder-bambu-gray focus:outline-none focus:border-bambu-green"
                        placeholder={$t('projectDetail.bom.remarksPlaceholder')}
                      />
                      <div class="flex justify-end gap-2">
                        <Button type="button" variant="secondary" size="sm" onclick={handleCancelBomEdit}>
                          {$t('common.cancel')}
                        </Button>
                        <Button
                          type="submit"
                          size="sm"
                          disabled={!editBomName.trim() || updateBomMutation.isPending}
                        >
                          {#if updateBomMutation.isPending}
                            <Loader2 class="w-4 h-4 animate-spin" />
                          {:else}
                            {$t('common.save')}
                          {/if}
                        </Button>
                      </div>
                    </form>
                  {:else}
                    <div class="flex items-start gap-3">
                      <button
                        aria-label={item.name}
                        aria-pressed={item.is_complete}
                        onclick={() => hasPermission('projects:update') && handleToggleAcquired(item)}
                        disabled={updateBomMutation.isPending || !hasPermission('projects:update')}
                        title={!hasPermission('projects:update')
                          ? $t('projectDetail.bom.noUpdatePermission')
                          : undefined}
                        class={`w-5 h-5 mt-0.5 rounded border-2 flex items-center justify-center transition-colors shrink-0 ${
                          item.is_complete
                            ? 'bg-status-ok border-status-ok text-white'
                            : hasPermission('projects:update')
                              ? 'border-bambu-gray hover:border-bambu-green'
                              : 'border-bambu-gray/50 cursor-not-allowed'
                        }`}
                      >
                        {#if item.is_complete}
                          <CheckCircle class="w-3 h-3" />
                        {/if}
                      </button>
                      <div class="flex-1 min-w-0">
                        <div class="flex items-center justify-between gap-2">
                          <div class="flex items-center gap-2 min-w-0">
                            <p
                              class={`text-sm font-medium ${item.is_complete ? 'text-bambu-gray line-through' : 'text-white'}`}
                            >
                              {item.name}
                              <span class="text-bambu-gray font-normal ml-2">x{item.quantity_needed}</span>
                            </p>
                            {#if item.unit_price !== null}
                              <span class="text-xs text-bambu-green whitespace-nowrap">
                                {currency}{(item.unit_price * item.quantity_needed).toFixed(2)}
                              </span>
                            {/if}
                          </div>
                          <div class="flex items-center gap-1">
                            <button
                              onclick={() => hasPermission('projects:update') && handleEditBomItem(item)}
                              disabled={!hasPermission('projects:update')}
                              class={`p-1 rounded transition-colors shrink-0 ${
                                hasPermission('projects:update')
                                  ? 'hover:bg-bambu-dark-tertiary text-bambu-gray hover:text-white'
                                  : 'text-bambu-gray/50 cursor-not-allowed'
                              }`}
                              title={!hasPermission('projects:update')
                                ? $t('projectDetail.bom.noEditPermission')
                                : $t('common.edit')}
                            >
                              <Pencil class="w-4 h-4" />
                            </button>
                            <button
                              onclick={() =>
                                hasPermission('projects:update') && handleDeleteBomItem(item.id, item.name)}
                              disabled={!hasPermission('projects:update')}
                              class={`p-1 rounded transition-colors shrink-0 ${
                                hasPermission('projects:update')
                                  ? 'hover:bg-bambu-dark-tertiary text-bambu-gray hover:text-red-400'
                                  : 'text-bambu-gray/50 cursor-not-allowed'
                              }`}
                              title={!hasPermission('projects:update')
                                ? $t('projectDetail.bom.noDeletePermission')
                                : $t('common.delete')}
                            >
                              <Trash2 class="w-4 h-4" />
                            </button>
                          </div>
                        </div>
                        <!-- Sourcing URL -->
                        {#if item.sourcing_url}
                          <a
                            href={/^https?:\/\//i.test(item.sourcing_url) ? item.sourcing_url : undefined}
                            target="_blank"
                            rel="noopener noreferrer"
                            class="flex items-center gap-1 mt-1 text-xs text-blue-700 dark:text-blue-400 hover:text-blue-900 dark:hover:text-blue-300 transition-colors"
                            onclick={(e) => e.stopPropagation()}
                          >
                            <ExternalLink class="w-3 h-3 shrink-0" />
                            <span class="truncate">
                              {(() => {
                                try {
                                  return new URL(item.sourcing_url).hostname.replace('www.', '');
                                } catch {
                                  return item.sourcing_url;
                                }
                              })()}
                            </span>
                          </a>
                        {/if}
                        <!-- Remarks -->
                        {#if item.remarks}
                          <p class="mt-1 text-xs text-bambu-gray/80 italic">{item.remarks}</p>
                        {/if}
                      </div>
                    </div>
                  {/if}
                </div>
              {/each}
              <!-- BOM Total -->
              {#if stats && stats.bom_cost > 0}
                <div class="pt-2 mt-2 border-t border-bambu-dark-tertiary flex justify-between text-sm">
                  <span class="text-bambu-gray">{$t('projectDetail.bom.totalCost')}</span>
                  <span class="text-white font-medium">{currency}{stats.bom_cost.toFixed(2)}</span>
                </div>
              {/if}
            </div>
          {:else}
            <p class="text-bambu-gray/70 text-sm italic">{$t('projectDetail.bom.empty')}</p>
          {/if}
        {/if}
      </div>
    </div>
    <!-- Timeline Section -->
    <div class="bg-bambu-dark-secondary rounded-xl border border-bambu-dark-tertiary card-shadow">
      <div class="p-4">
        <div class="flex items-center justify-between mb-3">
          <h2 class="text-lg font-semibold text-white flex items-center gap-2">
            <History class="w-5 h-5" />
            {$t('projectDetail.timeline.title')}
          </h2>
        </div>
        {#if timelineLoading}
          <div class="flex items-center justify-center py-4">
            <Loader2 class="w-6 h-6 animate-spin text-bambu-green" />
          </div>
        {:else}
          {#if timeline && timeline.length > 0}
            <div class="space-y-3">
              {#each timeline.slice(0, 10) as event}
                <div class="flex gap-3">
                  <div
                    class={`w-8 h-8 rounded-full flex items-center justify-center shrink-0 ${
                      event.event_type === 'print_completed'
                        ? 'bg-status-ok/20 text-status-ok'
                        : event.event_type === 'print_failed'
                          ? 'bg-status-error/20 text-status-error'
                          : event.event_type === 'print_started'
                            ? 'bg-yellow-100 dark:bg-yellow-500/20 text-yellow-700 dark:text-yellow-400'
                            : 'bg-bambu-dark-tertiary text-bambu-gray'
                    }`}
                  >
                    {#if event.event_type === 'print_completed'}
                      <CheckCircle class="w-4 h-4" />
                    {/if}
                    {#if event.event_type === 'print_failed'}
                      <XCircle class="w-4 h-4" />
                    {/if}
                    {#if event.event_type === 'print_started'}
                      <Printer class="w-4 h-4" />
                    {/if}
                    {#if event.event_type === 'queued'}
                      <ListTodo class="w-4 h-4" />
                    {/if}
                    {#if event.event_type === 'project_created'}
                      <Plus class="w-4 h-4" />
                    {/if}
                  </div>
                  <div class="flex-1 min-w-0">
                    <p class="text-sm text-white">{event.title}</p>
                    {#if event.description}
                      <p class="text-xs text-bambu-gray truncate">{event.description}</p>
                    {/if}
                    <p class="text-xs text-bambu-gray/70">{formatTimelineDate(event.timestamp)}</p>
                  </div>
                </div>
              {/each}
            </div>
          {:else}
            <p class="text-bambu-gray/70 text-sm italic">{$t('projectDetail.timeline.empty')}</p>
          {/if}
        {/if}
      </div>
    </div>
    <!-- Template action -->
    {#if !project.is_template}
      <div class="flex justify-end">
        <Button
          variant="secondary"
          size="sm"
          onclick={() => createTemplateMutation.mutate()}
          disabled={createTemplateMutation.isPending || !hasPermission('projects:create')}
          title={!hasPermission('projects:create')
            ? $t('projectDetail.template.noCreatePermission')
            : undefined}
        >
          {#if createTemplateMutation.isPending}
            <Loader2 class="w-4 h-4 animate-spin mr-2" />
          {:else}
            <Copy class="w-4 h-4 mr-2" />
          {/if}
          {$t('projectDetail.template.saveAsTemplate')}
        </Button>
      </div>
    {/if}
    <!-- Queue section -->
    {#if stats && (stats.queued_prints > 0 || stats.in_progress_prints > 0)}
      <div class="bg-bambu-dark-secondary rounded-xl border border-bambu-dark-tertiary card-shadow">
        <div class="p-4">
          <div class="flex items-center justify-between mb-3">
            <h2 class="text-lg font-semibold text-white flex items-center gap-2">
              <ListTodo class="w-5 h-5" />
              {$t('projectDetail.queue.title')}
            </h2>
            <a href={`/queue?project=${projectId}`} class="text-sm text-bambu-green hover:underline">
              {$t('projectDetail.queue.viewAll')}
            </a>
          </div>
          <div class="flex items-center gap-4 text-sm">
            {#if stats.in_progress_prints > 0}
              <span class="text-yellow-700 dark:text-yellow-400">
                {$t('projectDetail.queue.printing', { count: stats.in_progress_prints })}
              </span>
            {/if}
            {#if stats.queued_prints > 0}
              <span class="text-bambu-gray">
                {$t('projectDetail.queue.queued', { count: stats.queued_prints })}
              </span>
            {/if}
          </div>
        </div>
      </div>
    {/if}
    <!-- Archives section -->
    <div>
      <div class="flex items-center justify-between mb-4">
        <h2 class="text-lg font-semibold text-white flex items-center gap-2">
          <Package class="w-5 h-5" />
          {$t('projectDetail.prints.title', { count: archives?.length || 0 })}
        </h2>
      </div>
      {#if archivesLoading}
        <div class="flex items-center justify-center py-8">
          <Loader2 class="w-6 h-6 animate-spin text-bambu-green" />
        </div>
      {:else}
        {#if archives?.length}
          <div class="grid grid-cols-2 sm:grid-cols-3 md:grid-cols-4 lg:grid-cols-5 xl:grid-cols-6 gap-3">
            {#each archives as archive (archive.id)}
              <a
                href={`/archives?search=${encodeURIComponent(archive.print_name || '')}`}
                class="group relative aspect-square rounded-lg bg-bambu-dark border border-bambu-dark-tertiary overflow-hidden hover:border-bambu-green transition-colors"
              >
                {#if archive.thumbnail_path}
                  <img
                    src={auth.authEnabled && !currentMediaToken()
                      ? undefined
                      : api.getArchiveThumbnail(archive.id)}
                    alt={archive.print_name || 'Print'}
                    class="w-full h-full object-cover"
                  />
                {:else}
                  <div class="w-full h-full flex items-center justify-center text-bambu-gray">
                    <Package class="w-8 h-8" />
                  </div>
                {/if}
                <!-- Status overlay -->
                {#if archive.status === 'failed'}
                  <div class="absolute inset-0 bg-red-500/30 flex items-center justify-center">
                    <XCircle class="w-8 h-8 text-white" />
                  </div>
                {/if}
                {#if archive.status === 'completed'}
                  <div class="absolute top-1 right-1"><CheckCircle class="w-4 h-4 text-bambu-green" /></div>
                {/if}
                <!-- Name overlay on hover -->
                <div
                  class="absolute inset-x-0 bottom-0 bg-gradient-to-t from-black/80 to-transparent p-2 opacity-0 group-hover:opacity-100 transition-opacity"
                >
                  <p class="text-xs text-white truncate">{archive.print_name || 'Unknown'}</p>
                </div>
              </a>
            {/each}
          </div>
        {:else}
          <div class="text-center py-8 text-bambu-gray">
            <Package class="w-12 h-12 mx-auto mb-2 opacity-50" />
            <p>{$t('projectDetail.noPrints')}</p>
          </div>
        {/if}
      {/if}
    </div>
    <!-- Edit Modal -->
    {#if showEditModal}
      <ProjectModal
        currencySymbol={currency}
        project={{
          ...project,
          archive_count: stats?.total_archives || 0,
          total_items: stats?.total_items || 0,
          completed_count: stats?.completed_prints || 0,
          failed_count: stats?.failed_prints || 0,
          queue_count: stats?.queued_prints || 0,
          progress_percent: stats?.progress_percent || null,
          archives: [],
        }}
        onClose={() => (showEditModal = false)}
        onSave={(data) => updateMutation.mutate(data)}
        isLoading={updateMutation.isPending}
      />
    {/if}
    <!-- Confirm Modal -->
    {#if confirmModal.isOpen}
      <ConfirmModal
        title={confirmModal.title}
        message={confirmModal.message}
        confirmText={$t('common.delete')}
        variant="danger"
        onConfirm={confirmModal.onConfirm}
        onCancel={() => (confirmModal.isOpen = false)}
      />
    {/if}
    <!-- Print from project -->
    {#if printFile}
      <PrintModal
        mode="create"
        libraryFileId={printFile.id}
        archiveName={printFile.print_name || printFile.filename}
        {projectId}
        onClose={() => (printFile = null)}
        onSuccess={() => {
          printFile = null;
          queryClient.invalidateQueries({ queryKey: ['archives'] });
          queryClient.invalidateQueries({ queryKey: ['queue'] });
        }}
      />
    {/if}
  </div>
{/if}
