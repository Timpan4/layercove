<script lang="ts">
  import { Upload, X, Loader2, Image as ImageIcon } from '@lucide/svelte';
  import { api } from '../../../api/client';
  import { t } from '../../i18n';
  import { auth } from '../../auth.svelte';
  import { showToast } from '../../toast.svelte';
  import { queryClient } from '../fleet/queries.svelte';
  import { currentMediaToken } from '../fleet/live.svelte';
  import Button from '../../Button.svelte';
  import Dialog from './Dialog.svelte';
  import { untrack } from 'svelte';
  import type { ProjectCreate, ProjectUpdate, ProjectListItem, Project } from '../../../api/client';
  import { getColorName } from '../../../utils/colors';

  let {
    project,
    onSave,
    onClose,
    isLoading,
    currencySymbol,
  }: {
    project?: ProjectListItem & Partial<Pick<Project, 'tags' | 'due_date' | 'priority'>>;
    onSave: (data: ProjectCreate & ProjectUpdate) => void;
    onClose: () => void;
    isLoading: boolean;
    currencySymbol: string;
  } = $props();

  const PROJECT_COLORS = [
    '#ef4444', // red
    '#f97316', // orange
    '#eab308', // yellow
    '#22c55e', // green
    '#06b6d4', // cyan
    '#3b82f6', // blue
    '#8b5cf6', // violet
    '#ec4899', // pink
    '#6b7280', // gray
  ];

  // Preserve the draft during background refreshes, including a new cover upload.
  const initial = untrack(() => project);
  let name = $state(initial?.name || '');
  let description = $state(initial?.description || '');
  let color = $state(initial?.color || PROJECT_COLORS[0]);
  let targetCount = $state(initial?.target_count?.toString() || '');
  let targetPartsCount = $state(initial?.target_parts_count?.toString() || '');
  let status = $state(initial?.status || 'active');
  let tags = $state(initial?.tags || '');
  let dueDate = $state(initial?.due_date?.split('T')[0] || '');
  let priority = $state(initial?.priority || 'normal');
  let budget = $state(initial?.budget?.toString() || '');
  let url = $state(initial?.url || '');
  let urlError = $state<string | null>(null);
  let coverImageFilename = $state(initial?.cover_image_filename || null);
  let coverFileInputRef = $state<HTMLInputElement>();
  let coverUploading = $state(false);
  let coverCacheKey = $state(0);

  const handleCoverFileChange = async (e: Event & { currentTarget: HTMLInputElement }) => {
    const file = e.currentTarget.files?.[0];
    if (!file || !project) return;
    coverUploading = true;
    try {
      const result = await api.uploadProjectCoverImage(project.id, file);
      coverImageFilename = result.filename;
      coverCacheKey++;
      void queryClient.invalidateQueries({ queryKey: ['projects'] });
      void queryClient.invalidateQueries({ queryKey: ['project', project.id] });
    } catch (error) {
      showToast(error instanceof Error ? error.message : $t('common.error'), 'error');
    } finally {
      coverUploading = false;
      if (coverFileInputRef) coverFileInputRef.value = '';
    }
  };

  const handleRemoveCover = async () => {
    if (!project) return;
    coverUploading = true;
    try {
      await api.deleteProjectCoverImage(project.id);
      coverImageFilename = null;
      coverCacheKey++;
      void queryClient.invalidateQueries({ queryKey: ['projects'] });
      void queryClient.invalidateQueries({ queryKey: ['project', project.id] });
    } catch (error) {
      showToast(error instanceof Error ? error.message : $t('common.error'), 'error');
    } finally {
      coverUploading = false;
    }
  };

  const handleSubmit = (e: SubmitEvent) => {
    e.preventDefault();
    const trimmedUrl = url.trim();
    if (trimmedUrl && !/^https?:\/\//i.test(trimmedUrl)) {
      urlError = $t('projects.urlInvalid');
      return;
    }
    urlError = null;
    onSave({
      name: name.trim(),
      description: description.trim() || undefined,
      color,
      target_count: targetCount ? parseInt(targetCount, 10) : undefined,
      target_parts_count: targetPartsCount ? parseInt(targetPartsCount, 10) : undefined,
      tags: tags.trim() || undefined,
      due_date: dueDate || undefined,
      priority,
      budget: budget.trim() ? parseFloat(budget) : null,
      // The API accepts null to clear the URL; an empty string would fail the
      // http(s) prefix validator. Use undefined for create (omit) and null for
      // edit-with-cleared-value.
      url: project ? trimmedUrl || null : trimmedUrl || undefined,
      ...(project && { status }),
    });
  };
</script>

<Dialog label={project ? $t('projects.editProject') : $t('projects.newProject')} {onClose}>
  <div
    class="bg-bambu-dark-secondary rounded-lg w-full max-w-md border border-bambu-dark-tertiary flex flex-col max-h-[calc(100vh-2rem)]"
  >
    <div class="p-4 border-b border-bambu-dark-tertiary flex-shrink-0">
      <h2 class="text-lg font-semibold text-white">
        {project ? $t('projects.editProject') : $t('projects.newProject')}
      </h2>
    </div>
    <form onsubmit={handleSubmit} class="flex flex-col flex-1 min-h-0">
      <div class="p-4 space-y-4 overflow-y-auto flex-1">
        <div>
          <label for="project-name" class="block text-sm font-medium text-white mb-1">
            {$t('common.name')}
          </label>
          <input
            id="project-name"
            type="text"
            value={name}
            oninput={(e) => (name = e.currentTarget.value)}
            class="w-full bg-bambu-dark border border-bambu-dark-tertiary rounded px-3 py-2 text-white placeholder-bambu-gray focus:outline-none focus:border-bambu-green"
            placeholder={$t('projects.namePlaceholder')}
            required
          />
        </div>
        <div>
          <label for="project-description" class="block text-sm font-medium text-white mb-1">
            {$t('common.description')}
          </label>
          <textarea
            id="project-description"
            value={description}
            oninput={(e) => (description = e.currentTarget.value)}
            class="w-full bg-bambu-dark border border-bambu-dark-tertiary rounded px-3 py-2 text-white placeholder-bambu-gray focus:outline-none focus:border-bambu-green resize-none"
            placeholder={$t('projects.descriptionPlaceholder')}
            rows={2}></textarea>
        </div>
        <!-- #1155: External URL -->
        <div>
          <label for="project-url" class="block text-sm font-medium text-white mb-1">
            {$t('projects.urlLabel')}
          </label>
          <input
            id="project-url"
            type="url"
            value={url}
            oninput={(e) => {
              url = e.currentTarget.value;
              if (urlError) urlError = null;
            }}
            class={`w-full bg-bambu-dark border rounded px-3 py-2 text-white placeholder-bambu-gray focus:outline-none ${
              urlError
                ? 'border-red-500 focus:border-red-500'
                : 'border-bambu-dark-tertiary focus:border-bambu-green'
            }`}
            placeholder={$t('projects.urlPlaceholder')}
            maxlength={2048}
          />
          {#if urlError}
            <p class="text-xs text-red-600 dark:text-red-400 mt-1">{urlError}</p>
          {/if}
        </div>
        {#if project}
          <div>
            <span class="block text-sm font-medium text-white mb-1">{$t('projects.coverImageLabel')}</span>
            <div class="flex items-center gap-3">
              <div
                class="w-20 h-20 rounded bg-bambu-dark border border-bambu-dark-tertiary overflow-hidden flex items-center justify-center flex-shrink-0"
              >
                {#if coverImageFilename}
                  <img
                    src={auth.authEnabled && !currentMediaToken()
                      ? undefined
                      : api.getProjectCoverImageUrl(project.id, coverCacheKey)}
                    alt={$t('projects.coverImageAlt')}
                    class="w-full h-full object-cover"
                  />
                {:else}
                  <ImageIcon class="w-6 h-6 text-bambu-gray" />
                {/if}
              </div>
              <div class="flex flex-col gap-2">
                <input
                  bind:this={coverFileInputRef}
                  type="file"
                  accept="image/jpeg,image/png,image/gif,image/webp"
                  onchange={handleCoverFileChange}
                  class="hidden"
                />
                <Button
                  type="button"
                  variant="secondary"
                  onclick={() => coverFileInputRef?.click()}
                  disabled={coverUploading}
                >
                  {#if coverUploading}
                    <Loader2 class="w-4 h-4 animate-spin" />
                  {:else}
                    <Upload class="w-4 h-4 mr-1" />
                  {/if}
                  {coverImageFilename ? $t('projects.coverImageReplace') : $t('projects.coverImageUpload')}
                </Button>
                {#if coverImageFilename}
                  <Button
                    type="button"
                    variant="secondary"
                    onclick={handleRemoveCover}
                    disabled={coverUploading}
                  >
                    <X class="w-4 h-4 mr-1" />
                    {$t('projects.coverImageRemove')}
                  </Button>
                {/if}
              </div>
            </div>
          </div>
        {/if}
        <div>
          <span class="block text-sm font-medium text-white mb-1">{$t('projects.color')}</span>
          <div class="flex gap-2 flex-wrap">
            {#each PROJECT_COLORS as c (c)}
              <button
                type="button"
                aria-label={`${$t('projects.color')} ${getColorName(c)} ${c}`}
                aria-pressed={color === c}
                onclick={() => (color = c)}
                class={`w-8 h-8 rounded-full transition-transform ${
                  color === c
                    ? 'ring-2 ring-white ring-offset-2 ring-offset-bambu-dark-secondary scale-110'
                    : ''
                }`}
                style:background-color={c}
              ></button>
            {/each}
          </div>
        </div>
        <!-- Target Counts - Plates and Parts side by side -->
        <div class="grid grid-cols-2 gap-4">
          <div>
            <label for="project-target-plates" class="block text-sm font-medium text-white mb-1">
              {$t('projects.targetPlates')}
            </label>
            <input
              id="project-target-plates"
              type="number"
              value={targetCount}
              oninput={(e) => (targetCount = e.currentTarget.value)}
              class="w-full bg-bambu-dark border border-bambu-dark-tertiary rounded px-3 py-2 text-white placeholder-bambu-gray focus:outline-none focus:border-bambu-green"
              placeholder={$t('projects.targetPlatesPlaceholder')}
              min="1"
            />
            <p class="text-xs text-bambu-gray mt-1">{$t('projects.targetPlatesHelp')}</p>
          </div>
          <div>
            <label for="project-target-parts" class="block text-sm font-medium text-white mb-1">
              {$t('projects.targetParts')}
            </label>
            <input
              id="project-target-parts"
              type="number"
              value={targetPartsCount}
              oninput={(e) => (targetPartsCount = e.currentTarget.value)}
              class="w-full bg-bambu-dark border border-bambu-dark-tertiary rounded px-3 py-2 text-white placeholder-bambu-gray focus:outline-none focus:border-bambu-green"
              placeholder={$t('projects.targetPartsPlaceholder')}
              min="1"
            />
            <p class="text-xs text-bambu-gray mt-1">{$t('projects.targetPartsHelp')}</p>
          </div>
        </div>
        <!-- Tags -->
        <div>
          <label for="project-tags" class="block text-sm font-medium text-white mb-1">
            {$t('projects.tagsLabel')}
          </label>
          <input
            id="project-tags"
            type="text"
            value={tags}
            oninput={(e) => (tags = e.currentTarget.value)}
            class="w-full bg-bambu-dark border border-bambu-dark-tertiary rounded px-3 py-2 text-white placeholder-bambu-gray focus:outline-none focus:border-bambu-green"
            placeholder={$t('projects.tagsPlaceholder')}
          />
        </div>
        <!-- Due Date and Priority in a row -->
        <div class="grid grid-cols-2 gap-4">
          <div>
            <label for="project-due-date" class="block text-sm font-medium text-white mb-1">
              {$t('projects.dueDate')}
            </label>
            <input
              id="project-due-date"
              type="date"
              value={dueDate}
              oninput={(e) => (dueDate = e.currentTarget.value)}
              class="w-full bg-bambu-dark border border-bambu-dark-tertiary rounded px-3 py-2 text-white focus:outline-none focus:border-bambu-green"
            />
          </div>
          <div>
            <label for="project-priority" class="block text-sm font-medium text-white mb-1">
              {$t('projects.priority')}
            </label>
            <select
              id="project-priority"
              value={priority}
              onchange={(e) => (priority = e.currentTarget.value)}
              class="w-full bg-bambu-dark border border-bambu-dark-tertiary rounded px-3 py-2 text-white focus:outline-none focus:border-bambu-green"
            >
              <option value="low">{$t('projects.priorityLow')}</option>
              <option value="normal">{$t('projects.priorityNormal')}</option>
              <option value="high">{$t('projects.priorityHigh')}</option>
              <option value="urgent">{$t('projects.priorityUrgent')}</option>
            </select>
          </div>
        </div>
        <div>
          <label for="project-budget" class="block text-sm font-medium text-white mb-1">
            {$t('projectDetail.cost.budget')}
          </label>
          <div class="relative">
            <span class="absolute left-3 top-1/2 -translate-y-1/2 text-bambu-gray pointer-events-none">
              {currencySymbol}
            </span>
            <input
              id="project-budget"
              type="number"
              step="0.01"
              min="0"
              value={budget}
              oninput={(e) => (budget = e.currentTarget.value)}
              class="w-full bg-bambu-dark border border-bambu-dark-tertiary rounded pl-8 pr-3 py-2 text-white placeholder-bambu-gray focus:outline-none focus:border-bambu-green"
              placeholder="0.00"
            />
          </div>
        </div>
        {#if project}
          <div>
            <label for="project-status" class="block text-sm font-medium text-white mb-1">
              {$t('common.status')}
            </label>
            <select
              id="project-status"
              value={status}
              onchange={(e) => (status = e.currentTarget.value)}
              class="w-full bg-bambu-dark border border-bambu-dark-tertiary rounded px-3 py-2 text-white focus:outline-none focus:border-bambu-green"
            >
              <option value="active">{$t('projects.statusActive')}</option>
              <option value="completed">{$t('projects.statusCompleted')}</option>
              <option value="archived">{$t('projects.statusArchived')}</option>
            </select>
          </div>
        {/if}
      </div>
      <div class="flex justify-end gap-2 p-4 border-t border-bambu-dark-tertiary flex-shrink-0">
        <Button type="button" variant="secondary" onclick={onClose}>{$t('common.cancel')}</Button>
        <Button type="submit" disabled={!name.trim() || isLoading}>
          {#if isLoading}
            <Loader2 class="w-4 h-4 animate-spin" />
          {:else}
            {project ? $t('common.save') : $t('projects.create')}
          {/if}
        </Button>
      </div>
    </form>
  </div>
</Dialog>
