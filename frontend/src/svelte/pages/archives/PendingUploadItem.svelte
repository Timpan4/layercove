<script lang="ts">
  import { Trash2, Clock, Loader2, FileBox, ChevronDown, ChevronUp, Archive } from '@lucide/svelte';
  import Button from '../../Button.svelte';
  import ConfirmModal from './ConfirmModal.svelte';
  import { untrack } from 'svelte';
  import type { PendingUpload, ProjectListItem } from '../../../api/client';
  import { formatFileSize } from '../../../utils/file';

  function formatTimeAgo(dateStr: string): string {
    const date = new Date(dateStr);
    const now = new Date();
    const diffMs = now.getTime() - date.getTime();
    const diffMins = Math.floor(diffMs / 60000);

    if (diffMins < 1) return 'Just now';
    if (diffMins < 60) return `${diffMins}m ago`;
    const diffHours = Math.floor(diffMins / 60);
    if (diffHours < 24) return `${diffHours}h ago`;
    const diffDays = Math.floor(diffHours / 24);
    return `${diffDays}d ago`;
  }

  interface PendingUploadItemProps {
    upload: PendingUpload;
    projects: ProjectListItem[];
    onArchive: (id: number, data?: { tags?: string; notes?: string; project_id?: number }) => void;
    onDiscard: (id: number) => void;
    isArchiving: boolean;
    isDiscarding: boolean;
  }
  let { upload, projects, onArchive, onDiscard, isArchiving, isDiscarding }: PendingUploadItemProps =
    $props();
  const initial = untrack(() => upload);
  let expanded = $state(false);
  let tags = $state(initial.tags || '');
  let notes = $state(initial.notes || '');
  let projectId = $state<number | null>(initial.project_id);
  let showDiscardConfirm = $state(false);
</script>

<div class="bg-bambu-dark-secondary rounded-xl border border-bambu-dark-tertiary card-shadow">
  <div class="p-6 py-3">
    <div class="flex flex-wrap gap-2 items-center justify-between">
      <div class="flex items-center gap-3">
        <FileBox class="w-8 h-8 text-bambu-green flex-shrink-0" />
        <div>
          <p class="text-white font-medium" title={upload.filename}>
            {upload.display_name || upload.filename}
          </p>
          <div class="flex items-center gap-2 text-xs text-bambu-gray">
            <span>{formatFileSize(upload.file_size)}</span>
            <span>·</span>
            <span class="flex items-center gap-1">
              <Clock class="w-3 h-3" />
              {formatTimeAgo(upload.uploaded_at)}
            </span>
            {#if upload.source_ip}
              <span>·</span>
              <span>from {upload.source_ip}</span>
            {/if}
          </div>
        </div>
      </div>
      <div class="flex items-center gap-2">
        <button
          aria-label={upload.filename}
          aria-expanded={expanded}
          onclick={() => (expanded = !expanded)}
          class="p-1 text-bambu-gray hover:text-white transition-colors"
        >
          {#if expanded}
            <ChevronUp class="w-5 h-5" />
          {:else}
            <ChevronDown class="w-5 h-5" />
          {/if}
        </button>
        <Button
          variant="primary"
          size="sm"
          onclick={() => onArchive(upload.id, { tags, notes, project_id: projectId || undefined })}
          disabled={isArchiving}
        >
          {#if isArchiving}
            <Loader2 class="w-4 h-4 animate-spin" />
          {:else}
            <Archive class="w-4 h-4" />
            Archive
          {/if}
        </Button>
        <Button
          variant="secondary"
          size="sm"
          onclick={() => (showDiscardConfirm = true)}
          disabled={isDiscarding}
        >
          {#if isDiscarding}
            <Loader2 class="w-4 h-4 animate-spin" />
          {:else}
            <Trash2 class="w-4 h-4 text-red-600 dark:text-red-400" />
          {/if}
        </Button>
      </div>
    </div>
    <!-- Discard Confirmation Modal -->
    {#if showDiscardConfirm}
      <ConfirmModal
        title="Discard Upload"
        message={`Are you sure you want to discard "${upload.filename}"? This cannot be undone.`}
        confirmText="Discard"
        variant="danger"
        onConfirm={() => {
          onDiscard(upload.id);
          showDiscardConfirm = false;
        }}
        onCancel={() => (showDiscardConfirm = false)}
      />
    {/if}
    <!-- Expanded details for adding tags/notes/project -->
    {#if expanded}
      <div class="mt-4 pt-4 border-t border-bambu-dark-tertiary space-y-3">
        <div>
          <label for={'pending-Tags-' + upload.id} class="block text-sm text-bambu-gray mb-1">Tags</label>
          <input
            id={'pending-Tags-' + upload.id}
            type="text"
            value={tags}
            oninput={(e) => (tags = e.currentTarget.value)}
            placeholder="e.g., functional, prototype, gift"
            class="w-full bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-md px-3 py-2 text-white placeholder-bambu-gray text-sm"
          />
        </div>
        <div>
          <label for={'pending-Notes-' + upload.id} class="block text-sm text-bambu-gray mb-1">Notes</label>
          <textarea
            id={'pending-Notes-' + upload.id}
            value={notes}
            oninput={(e) => (notes = e.currentTarget.value)}
            placeholder="Add notes about this print..."
            rows={2}
            class="w-full bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-md px-3 py-2 text-white placeholder-bambu-gray text-sm resize-none"
          ></textarea>
        </div>
        <div>
          <label for={'pending-Project-' + upload.id} class="block text-sm text-bambu-gray mb-1">
            Project
          </label>
          <select
            id={'pending-Project-' + upload.id}
            value={projectId || ''}
            onchange={(e) => (projectId = e.currentTarget.value ? Number(e.currentTarget.value) : null)}
            class="w-full bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-md px-3 py-2 text-white text-sm"
          >
            <option value="">No project</option>
            {#each projects as project (project.id)}
              <option value={project.id}>{project.name}</option>
            {/each}
          </select>
        </div>
      </div>
    {/if}
  </div>
</div>
