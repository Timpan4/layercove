<script lang="ts">
  import {
    Trash2,
    Clock,
    Package,
    ExternalLink,
    MoreVertical,
    FolderKanban,
    ChevronRight,
    Edit3,
    ListTodo,
    AlertTriangle,
    CheckCircle2,
    Archive,
  } from '@lucide/svelte';
  import { api } from '../../../api/client';
  import { t } from '../../i18n';
  import { auth, hasPermission } from '../../auth.svelte';
  import { currentMediaToken } from '../fleet/live.svelte';
  import ProjectCoverThumbnail from './ProjectCoverThumbnail.svelte';
  import type { ProjectListItem } from '../../../api/client';

  let {
    project,
    onEdit,
    onDelete,
  }: {
    project: ProjectListItem;
    onEdit: () => void;
    onDelete: () => void;
  } = $props();

  const isCompleted = $derived(project.status === 'completed');
  const isArchived = $derived(project.status === 'archived');
  let showActions = $state(false);

  const getStatusConfig = () => {
    if (isCompleted) return { icon: CheckCircle2, color: 'text-bambu-green', bg: 'bg-bambu-green/10' };
    if (isArchived) return { icon: Archive, color: 'text-bambu-gray', bg: 'bg-bambu-gray/10' };
    if (project.queue_count > 0)
      return { icon: Clock, color: 'text-blue-600 dark:text-blue-400', bg: 'bg-blue-50 dark:bg-blue-400/10' };
    return { icon: FolderKanban, color: 'text-bambu-gray', bg: 'bg-bambu-gray/10' };
  };
  const statusConfig = $derived(getStatusConfig());
  const hasTargets = $derived(Boolean(project.target_count || project.target_parts_count));
  const hasSummary = $derived(
    hasTargets ||
      project.archive_count > 0 ||
      project.completed_count > 0 ||
      project.failed_count > 0 ||
      project.queue_count > 0,
  );
  const isTargetMet = $derived(
    hasTargets &&
      (!project.target_parts_count || project.completed_count >= project.target_parts_count) &&
      (!project.target_count || project.archive_count >= project.target_count),
  );
  const partsSummary = $derived(
    project.target_parts_count
      ? $t('projects.partsOfTarget', { done: project.completed_count, target: project.target_parts_count })
      : $t('projects.partsCount', { count: project.completed_count }),
  );
  const platesSummary = $derived(
    project.target_count
      ? $t('projects.platesOfTarget', { done: project.archive_count, target: project.target_count })
      : $t('projects.platesCount', { count: project.archive_count }),
  );
</script>

<div
  class="group relative bg-gradient-to-br from-bambu-card to-bambu-dark-secondary rounded-xl border border-bambu-dark-tertiary hover:border-bambu-green/50 hover:shadow-lg hover:shadow-bambu-green/5 transition-all duration-300 cursor-pointer overflow-hidden"
>
  <!-- Color accent bar with glow -->
  <div
    class="absolute top-0 left-0 w-1.5 h-full"
    style:background-color={project.color || '#6b7280'}
    style:box-shadow={`0 0 12px ${project.color || '#6b7280'}40`}
  ></div>
  <div class="p-5 pl-6">
    <!-- Header -->
    <div class="flex items-start justify-between mb-4">
      <div class="flex items-center gap-3 min-w-0 flex-1">
        {#if project.cover_image_filename}
          <ProjectCoverThumbnail projectId={project.id} altText={$t('projects.coverImageAlt')} />
        {:else}
          <div class={`p-2 rounded-lg ${statusConfig.bg} flex-shrink-0`}>
            <statusConfig.icon class={`w-5 h-5 ${statusConfig.color}`} />
          </div>
        {/if}
        <div class="min-w-0 flex-1">
          <div class="flex items-center gap-2 flex-wrap">
            <h3 class="font-semibold text-white truncate">
              <a href={`/projects/${project.id}`} class="after:absolute after:inset-0">{project.name}</a>
            </h3>
            {#if project.url}
              <a
                href={project.url}
                target="_blank"
                rel="noopener noreferrer"
                title={project.url}
                aria-label={$t('projects.openExternalUrl')}
                class="relative inline-flex items-center justify-center w-6 h-6 rounded bg-bambu-dark border border-bambu-dark-tertiary text-bambu-green hover:bg-bambu-green/10 hover:border-bambu-green transition-colors flex-shrink-0"
              >
                <ExternalLink class="w-3.5 h-3.5" />
              </a>
            {/if}
            {#if isCompleted}
              <span
                class="text-xs bg-bambu-green/20 text-bambu-green px-2 py-0.5 rounded-full whitespace-nowrap"
              >
                {$t('projects.done')}
              </span>
            {/if}
            {#if isArchived}
              <span
                class="text-xs bg-bambu-gray/20 text-bambu-gray px-2 py-0.5 rounded-full whitespace-nowrap"
              >
                {$t('projects.statusArchived')}
              </span>
            {/if}
          </div>
          {#if project.description}
            <p class="text-sm text-bambu-gray/70 mt-1 line-clamp-1">{project.description}</p>
          {/if}
          <!-- Filament materials/colors -->
          {#if project.archives && project.archives.length > 0}
            {@const allMaterials = project.archives
              .map((a) => a.filament_type)
              .flatMap((m) => (m || '').split(',').map((s) => s.trim()))
              .filter(Boolean)}
            {@const materials = [...new Set(allMaterials)]}
            {@const allColors = project.archives
              .map((a) => a.filament_color)
              .flatMap((c) => (c || '').split(',').map((s) => s.trim()))
              .filter((c) => c.startsWith('#') || /^[0-9A-Fa-f]{6}$/.test(c))}
            {@const colors = [...new Set(allColors)]}
            {#if !(materials.length === 0 && colors.length === 0)}
              <div class="flex items-center gap-2 mt-1.5">
                <!-- Material types as text badges -->
                {#each materials.slice(0, 3) as mat (mat)}
                  <span class="text-[10px] px-1.5 py-0.5 bg-bambu-dark text-bambu-gray rounded">{mat}</span>
                {/each}
                <!-- Colors as swatches -->
                {#if colors.length > 0}
                  <div class="flex items-center gap-0.5">
                    {#each colors.slice(0, 5) as col (col)}
                      <div
                        class="w-3 h-3 rounded-full border border-black/20"
                        style:background-color={col.startsWith('#') ? col : `#${col}`}
                        title={col}
                      ></div>
                    {/each}
                    {#if colors.length > 5}
                      <span class="text-[10px] text-bambu-gray ml-0.5">+{colors.length - 5}</span>
                    {/if}
                  </div>
                {/if}
              </div>
            {/if}
          {/if}
        </div>
      </div>
      <!-- Actions menu -->
      <div class="relative">
        <button
          class="p-1.5 rounded-lg hover:bg-bambu-dark text-bambu-gray hover:text-white transition-colors md:opacity-0 group-hover:opacity-100 focus-visible:opacity-100"
          aria-label={`${$t('common.actions')} ${project.name}`}
          onclick={() => (showActions = !showActions)}
        >
          <MoreVertical class="w-4 h-4" />
        </button>
        {#if showActions}
          <button
            type="button"
            aria-label={$t('common.close')}
            class="fixed inset-0 z-10"
            onclick={() => (showActions = false)}
          ></button>
          <div
            class="absolute right-0 top-8 z-20 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg shadow-xl py-1 min-w-[120px]"
          >
            <button
              class={`w-full px-3 py-2 text-left text-sm flex items-center gap-2 ${
                hasPermission('projects:update')
                  ? 'text-white hover:bg-bambu-dark'
                  : 'text-bambu-gray cursor-not-allowed'
              }`}
              onclick={() => {
                if (hasPermission('projects:update')) {
                  onEdit();
                  showActions = false;
                }
              }}
              disabled={!hasPermission('projects:update')}
              title={!hasPermission('projects:update') ? $t('projects.noEditPermission') : undefined}
            >
              <Edit3 class="w-4 h-4" />
              {$t('common.edit')}
            </button>
            <button
              class={`w-full px-3 py-2 text-left text-sm flex items-center gap-2 ${
                hasPermission('projects:delete')
                  ? 'text-red-600 dark:text-red-400 hover:bg-bambu-dark'
                  : 'text-bambu-gray cursor-not-allowed'
              }`}
              onclick={() => {
                if (hasPermission('projects:delete')) {
                  onDelete();
                  showActions = false;
                }
              }}
              disabled={!hasPermission('projects:delete')}
              title={!hasPermission('projects:delete') ? $t('projects.noDeletePermission') : undefined}
            >
              <Trash2 class="w-4 h-4" />
              {$t('common.delete')}
            </button>
          </div>
        {/if}
      </div>
    </div>
    <!-- Archive thumbnails - compact 4-column grid -->
    {#if project.archives && project.archives.length > 0}
      <div class="mb-4">
        <div class="grid grid-cols-4 gap-1.5">
          {#each project.archives.slice(0, 4) as archive (archive.id)}
            <div
              class="relative aspect-square rounded-lg bg-bambu-dark overflow-hidden border border-bambu-dark-tertiary"
              title={archive.print_name || 'Unknown'}
            >
              {#if archive.thumbnail_path}
                <img
                  src={auth.authEnabled && !currentMediaToken()
                    ? undefined
                    : api.getArchiveThumbnail(archive.id)}
                  alt={archive.print_name || ''}
                  class="w-full h-full object-cover"
                />
              {:else}
                <div class="w-full h-full flex items-center justify-center text-bambu-gray/50">
                  <Package class="w-6 h-6" />
                </div>
              {/if}
              {#if archive.status === 'failed'}
                <div class="absolute inset-0 bg-red-500/40 flex items-center justify-center">
                  <AlertTriangle class="w-4 h-4 text-white" />
                </div>
              {/if}
            </div>
          {/each}
        </div>
        {#if project.archive_count > 4}
          <p class="text-xs text-bambu-gray mt-1.5 text-center">
            {$t('common.more', { count: project.archive_count - 4 })}
          </p>
        {/if}
      </div>
    {/if}
    <div class="flex items-center justify-between gap-3 pt-3 border-t border-bambu-dark-tertiary">
      <div class="flex flex-wrap items-center gap-x-4 gap-y-1 text-xs">
        {#if hasSummary}
          <span class={isTargetMet ? 'text-bambu-green font-medium' : 'text-bambu-gray'}>
            {partsSummary} · {platesSummary}
          </span>
          {#if project.failed_count > 0}
            <span class="flex items-center gap-1.5 text-red-600 dark:text-red-400">
              <AlertTriangle class="w-3.5 h-3.5" />
              {project.failed_count}
              {$t('projects.failed')}
            </span>
          {/if}
          {#if project.queue_count > 0}
            <span class="flex items-center gap-1.5 text-yellow-600 dark:text-yellow-400">
              <ListTodo class="w-3.5 h-3.5" />
              {project.queue_count}
              {$t('projects.inQueue')}
            </span>
          {/if}
        {:else}
          <span class="italic text-bambu-gray/60">{$t('projects.noPrintsYet')}</span>
        {/if}
      </div>
      <ChevronRight
        class="w-4 h-4 text-bambu-gray/50 group-hover:text-bambu-gray transition-colors flex-shrink-0"
      />
    </div>
  </div>
</div>
