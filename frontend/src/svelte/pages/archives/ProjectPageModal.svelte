<script lang="ts">
  import {
    ExternalLink,
    X,
    Calendar,
    FileText,
    ChevronLeft,
    ChevronRight,
    User,
    Edit3,
    Save,
    Image,
  } from '@lucide/svelte';
  import { api } from '../../../api/client';
  import { t } from '../../i18n';
  import { auth } from '../../auth.svelte';
  import { showToast } from '../../toast.svelte';
  import { queryClient, createQuery, createMutation } from '../fleet/queries.svelte';
  import { currentMediaToken } from '../fleet/live.svelte';
  import Button from '../../Button.svelte';
  import Dialog from './Dialog.svelte';
  import RichTextEditor from './RichTextEditor.svelte';
  import DOMPurify from 'dompurify';
  import { withMediaToken } from '../../../api/client';

  let {
    archiveId,
    archiveName,
    onClose,
    returnFocusTo,
    canEdit,
  }: {
    archiveId: number;
    archiveName?: string;
    onClose: () => void;
    returnFocusTo?: HTMLElement | null;
    canEdit: boolean;
  } = $props();

  let galleryOpenerRef = $state<HTMLButtonElement>();
  let isEditing = $state(false);
  let selectedImageIndex = $state<number | null>(null);
  let editData = $state<{
    title?: string;
    description?: string;
    designer?: string;
    license?: string;
    profile_title?: string;
    profile_description?: string;
  }>({});

  const projectPageQuery = createQuery(() => ({
    queryKey: ['archive-project-page', archiveId],
    queryFn: () => api.getArchiveProjectPage(archiveId),
  }));
  const projectPage = $derived(projectPageQuery.data);
  const isLoading = $derived(projectPageQuery.current.isLoading);
  const error = $derived(projectPageQuery.current.error);

  const updateMutation = createMutation({
    mutationFn: (data: typeof editData) => api.updateArchiveProjectPage(archiveId, data),
    onError: (error) => showToast(error.message, 'error'),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['archive-project-page', archiveId] });
      isEditing = false;
      editData = {};
    },
  });
  const allImages = $derived([
    ...(projectPage?.model_pictures || []),
    ...(projectPage?.profile_pictures || []),
  ]);

  const handleStartEdit = () => {
    editData = {
      title: projectPage?.title || '',
      description: projectPage?.description || '',
      designer: projectPage?.designer || '',
      license: projectPage?.license || '',
      profile_title: projectPage?.profile_title || '',
      profile_description: projectPage?.profile_description || '',
    };
    isEditing = true;
  };

  const handleSave = () => {
    updateMutation.mutate(editData);
  };

  const handleCancelEdit = () => {
    isEditing = false;
    editData = {};
  };

  const sanitizeHtml = (html: string) => {
    return DOMPurify.sanitize(html, {
      ALLOWED_TAGS: ['p', 'br', 'b', 'strong', 'i', 'em', 'u', 'a', 'ul', 'ol', 'li', 'figure', 'img'],
      ALLOWED_ATTR: ['href', 'src', 'target', 'rel', 'style'],
      ADD_ATTR: ['target'],
    });
  };
  const hasContent = $derived(
    projectPage &&
      (projectPage.title ||
        projectPage.description ||
        projectPage.designer ||
        projectPage.profile_title ||
        allImages.length > 0),
  );

  function moveImage(direction: number) {
    if (selectedImageIndex !== null) {
      selectedImageIndex = Math.max(0, Math.min(allImages.length - 1, selectedImageIndex + direction));
    }
  }
</script>

<Dialog
  label={archiveName ? 'Project Page - ' + archiveName : 'Project Page'}
  {returnFocusTo}
  onClose={() => (isEditing ? handleCancelEdit() : onClose())}
>
  <div class="bg-bambu-dark-secondary rounded-xl max-w-4xl w-full max-h-[90vh] overflow-hidden flex flex-col">
    <div class="flex items-center justify-between p-4 border-b border-bambu-dark-tertiary">
      <div class="flex items-center gap-3">
        <FileText class="w-5 h-5 text-bambu-green" />
        <h2 class="text-lg font-semibold text-white">
          Project Page
          {#if archiveName}
            <span class="text-bambu-gray ml-2">- {archiveName}</span>
          {/if}
        </h2>
      </div>
      <div class="flex items-center gap-2">
        {#if !isEditing && hasContent && canEdit}
          <Button variant="ghost" size="sm" onclick={handleStartEdit}>
            <Edit3 class="w-4 h-4 mr-1" />
            Edit
          </Button>
        {/if}
        {#if isEditing}
          <Button variant="ghost" size="sm" onclick={handleCancelEdit}>Cancel</Button>
          <Button variant="primary" size="sm" onclick={handleSave} disabled={updateMutation.isPending}>
            <Save class="w-4 h-4 mr-1" />
            Save
          </Button>
        {/if}
        <button
          onclick={onClose}
          aria-label={$t('common.close')}
          class="p-2 hover:bg-bambu-dark-tertiary rounded-lg transition-colors"
        >
          <X class="w-5 h-5 text-bambu-gray" />
        </button>
      </div>
    </div>
    <!-- Content -->
    <div class="flex-1 overflow-y-auto p-6">
      {#if isLoading}
        <div class="flex items-center justify-center py-12">
          <div
            class="animate-spin rounded-full h-8 w-8 border-2 border-bambu-green border-t-transparent"
          ></div>
        </div>
      {/if}
      {#if error}
        <div class="text-red-700 dark:text-red-400 text-center py-12">Failed to load project page data</div>
      {/if}
      {#if projectPage && !hasContent}
        <div class="text-bambu-gray text-center py-12">
          <FileText class="w-12 h-12 mx-auto mb-4 opacity-50" />
          <p>No project page data found in this 3MF file.</p>
          <p class="text-sm mt-2">
            Project pages are typically included in files downloaded from MakerWorld.
          </p>
        </div>
      {/if}
      {#if projectPage && hasContent}
        <div class="space-y-6">
          <!-- Title & Designer -->
          <div class="space-y-4">
            {#if isEditing}
              <input
                type="text"
                value={editData.title || ''}
                oninput={(e) => (editData = { ...editData, title: e.currentTarget.value })}
                placeholder="Title"
                class="w-full bg-bambu-dark border border-bambu-dark-tertiary rounded-lg px-4 py-2 text-white text-xl font-semibold"
              />
            {:else}
              {#if projectPage.title}
                <h3 class="text-xl font-semibold text-white">{projectPage.title}</h3>
              {/if}
            {/if}
            <div class="flex flex-wrap gap-4 text-sm">
              {#if isEditing}
                <div class="flex items-center gap-2">
                  <User class="w-4 h-4 text-bambu-gray" />
                  <input
                    type="text"
                    value={editData.designer || ''}
                    oninput={(e) => (editData = { ...editData, designer: e.currentTarget.value })}
                    placeholder="Designer"
                    class="bg-bambu-dark border border-bambu-dark-tertiary rounded px-2 py-1 text-white"
                  />
                </div>
              {:else}
                {#if projectPage.designer}
                  <div class="flex items-center gap-2 text-bambu-gray">
                    <User class="w-4 h-4" />
                    <span>{projectPage.designer}</span>
                    {#if projectPage.designer_user_id}
                      <a
                        href={`https://makerworld.com/en/@${projectPage.designer_user_id}`}
                        target="_blank"
                        rel="noopener noreferrer"
                        class="text-bambu-green hover:underline"
                      >
                        <ExternalLink class="w-3 h-3" />
                      </a>
                    {/if}
                  </div>
                {/if}
              {/if}
              {#if projectPage.creation_date}
                <div class="flex items-center gap-2 text-bambu-gray">
                  <Calendar class="w-4 h-4" />
                  <span>{projectPage.creation_date}</span>
                </div>
              {/if}
              {#if isEditing}
                <div class="flex items-center gap-2">
                  <FileText class="w-4 h-4 text-bambu-gray" />
                  <input
                    type="text"
                    value={editData.license || ''}
                    oninput={(e) => (editData = { ...editData, license: e.currentTarget.value })}
                    placeholder="License"
                    class="bg-bambu-dark border border-bambu-dark-tertiary rounded px-2 py-1 text-white"
                  />
                </div>
              {:else}
                {#if projectPage.license}
                  <div class="flex items-center gap-2 text-bambu-gray">
                    <FileText class="w-4 h-4" />
                    <span>{projectPage.license}</span>
                  </div>
                {/if}
              {/if}
              {#if projectPage.origin}
                <span class="px-2 py-0.5 bg-bambu-dark rounded text-bambu-gray">{projectPage.origin}</span>
              {/if}
            </div>
          </div>
          <!-- Description -->
          {#if projectPage.description || isEditing}
            <div class="space-y-2">
              <h4 class="text-sm font-medium text-bambu-gray uppercase tracking-wide">Description</h4>
              {#if isEditing}
                <RichTextEditor
                  content={editData.description || ''}
                  onChange={(html) => (editData = { ...editData, description: html })}
                  placeholder="Enter description..."
                />
              {:else}
                <div class="prose prose-invert prose-sm max-w-none text-bambu-gray-light">
                  {@html sanitizeHtml(projectPage.description || '')}
                </div>
              {/if}
            </div>
          {/if}
          <!-- Profile Info -->
          {#if projectPage.profile_title || projectPage.profile_description || isEditing}
            <div class="space-y-2 p-4 bg-bambu-dark rounded-lg">
              <h4 class="text-sm font-medium text-bambu-gray uppercase tracking-wide">Print Profile</h4>
              {#if isEditing}
                <div class="space-y-2">
                  <input
                    type="text"
                    value={editData.profile_title || ''}
                    oninput={(e) => (editData = { ...editData, profile_title: e.currentTarget.value })}
                    placeholder="Profile Title"
                    class="w-full bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded px-3 py-2 text-white"
                  />
                  <RichTextEditor
                    content={editData.profile_description || ''}
                    onChange={(html) => (editData = { ...editData, profile_description: html })}
                    placeholder="Profile description..."
                  />
                </div>
              {:else}
                {#if projectPage.profile_title}
                  <p class="text-white font-medium">{projectPage.profile_title}</p>
                {/if}
                {#if projectPage.profile_description}
                  <div class="prose prose-invert prose-sm max-w-none text-bambu-gray-light">
                    {@html sanitizeHtml(projectPage.profile_description)}
                  </div>
                {/if}
                {#if projectPage.profile_user_name}
                  <p class="text-sm text-bambu-gray">by {projectPage.profile_user_name}</p>
                {/if}
              {/if}
            </div>
          {/if}
          <!-- Image Gallery -->
          {#if allImages.length > 0}
            <div class="space-y-2">
              <h4 class="text-sm font-medium text-bambu-gray uppercase tracking-wide flex items-center gap-2">
                <Image class="w-4 h-4" />
                Images ({allImages.length})
              </h4>
              <div class="grid grid-cols-3 sm:grid-cols-4 md:grid-cols-5 gap-2">
                {#each allImages as img, index (img.path)}
                  <button
                    onclick={(e) => {
                      galleryOpenerRef = e.currentTarget;
                      selectedImageIndex = index;
                    }}
                    class="aspect-square rounded-lg overflow-hidden border border-bambu-dark-tertiary hover:border-bambu-green transition-colors"
                  >
                    <img
                      src={auth.authEnabled && !currentMediaToken() ? undefined : withMediaToken(img.url)}
                      alt={img.name}
                      class="w-full h-full object-cover"
                    />
                  </button>
                {/each}
              </div>
            </div>
          {/if}
          <!-- MakerWorld Link -->
          {#if projectPage.design_model_id}
            <div class="pt-4 border-t border-bambu-dark-tertiary">
              <a
                href={`https://makerworld.com/en/models/${projectPage.design_model_id}`}
                target="_blank"
                rel="noopener noreferrer"
                class="inline-flex items-center gap-2 text-bambu-green hover:underline"
              >
                <ExternalLink class="w-4 h-4" />
                View on MakerWorld
              </a>
            </div>
          {/if}
        </div>
      {/if}
    </div>
  </div>
  <!-- Image Lightbox -->
  {#if selectedImageIndex !== null && allImages[selectedImageIndex]}
    <Dialog
      label={allImages[selectedImageIndex].name}
      returnFocusTo={galleryOpenerRef}
      onClose={() => (selectedImageIndex = null)}
      onKey={(key) => {
        if (key === 'ArrowLeft') moveImage(-1);
        if (key === 'ArrowRight') moveImage(1);
      }}
    >
      <button
        onclick={() => moveImage(-1)}
        disabled={selectedImageIndex === 0}
        aria-label={$t('common.previous')}
        class="absolute left-4 p-2 bg-bambu-dark-secondary rounded-full hover:bg-bambu-dark-tertiary disabled:opacity-30"
      >
        <ChevronLeft class="w-6 h-6 text-white" />
      </button>
      <img
        src={auth.authEnabled && !currentMediaToken()
          ? undefined
          : withMediaToken(allImages[selectedImageIndex].url)}
        alt={allImages[selectedImageIndex].name}
        class="max-w-[90vw] max-h-[90vh] object-contain"
      />
      <button
        onclick={() => moveImage(1)}
        disabled={selectedImageIndex === allImages.length - 1}
        aria-label={$t('common.next')}
        class="absolute right-4 p-2 bg-bambu-dark-secondary rounded-full hover:bg-bambu-dark-tertiary disabled:opacity-30"
      >
        <ChevronRight class="w-6 h-6 text-white" />
      </button>
      <button
        onclick={() => (selectedImageIndex = null)}
        aria-label={$t('common.close')}
        class="absolute top-4 right-4 p-2 bg-bambu-dark-secondary rounded-full hover:bg-bambu-dark-tertiary"
      >
        <X class="w-6 h-6 text-white" />
      </button>
      <div class="absolute bottom-4 text-white text-sm">{selectedImageIndex + 1} / {allImages.length}</div>
    </Dialog>
  {/if}
</Dialog>
