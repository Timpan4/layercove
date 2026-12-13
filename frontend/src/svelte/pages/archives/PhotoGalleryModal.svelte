<script lang="ts">
  import { Download, Trash2, X, ChevronLeft, ChevronRight } from '@lucide/svelte';
  import { api } from '../../../api/client';
  import { t } from '../../i18n';
  import { auth } from '../../auth.svelte';
  import { currentMediaToken } from '../fleet/live.svelte';
  import Button from '../../Button.svelte';
  import Dialog from './Dialog.svelte';
  import ConfirmModal from './ConfirmModal.svelte';
  interface PhotoGalleryModalProps {
    archiveId: number;
    archiveName: string;
    photos: string[];
    onClose: () => void;
    onDelete?: (filename: string) => void;
  }
  let { archiveId, archiveName, photos, onClose, onDelete }: PhotoGalleryModalProps = $props();
  let currentIndex = $state(0);
  let showDeleteConfirm = $state(false);
  $effect(() => {
    if (currentIndex >= photos.length) currentIndex = Math.max(0, photos.length - 1);
  });
  const currentPhoto = $derived(photos[currentIndex]);
  const photoUrl = $derived(
    auth.authEnabled && !currentMediaToken() ? undefined : api.getArchivePhotoUrl(archiveId, currentPhoto),
  );

  const handleDownload = () => {
    if (!photoUrl) return;
    const link = document.createElement('a');
    link.href = photoUrl;
    link.download = `${archiveName}_photo_${currentIndex + 1}.jpg`;
    link.click();
  };

  const handleDelete = () => {
    if (onDelete) {
      showDeleteConfirm = true;
    }
  };
</script>

<Dialog
  label={archiveName}
  {onClose}
  onKey={(key) => {
    if (key === 'ArrowLeft') currentIndex = Math.max(0, currentIndex - 1);
    if (key === 'ArrowRight') currentIndex = Math.min(photos.length - 1, currentIndex + 1);
  }}
>
  <div class="relative w-full h-full flex flex-col">
    <!-- Header -->
    <div class="flex items-center justify-between px-6 py-4 bg-black/50">
      <div>
        <h2 class="text-lg font-semibold text-white">{archiveName}</h2>
        <p class="text-sm text-bambu-gray">Photo {currentIndex + 1} of {photos.length}</p>
      </div>
      <div class="flex items-center gap-2">
        <Button variant="secondary" size="sm" onclick={handleDownload}>
          <Download class="w-4 h-4" />
          Download
        </Button>
        {#if onDelete}
          <Button
            variant="secondary"
            size="sm"
            onclick={handleDelete}
            class="text-red-400 hover:text-red-300"
          >
            <Trash2 class="w-4 h-4" />
          </Button>
        {/if}
        <button
          aria-label={$t('common.close')}
          onclick={onClose}
          class="p-2 text-bambu-gray hover:text-white transition-colors"
        >
          <X class="w-6 h-6" />
        </button>
      </div>
    </div>
    <!-- Image -->
    <div class="flex-1 min-h-0 flex items-center justify-center p-4 relative overflow-hidden">
      <!-- Previous button -->
      {#if currentIndex > 0}
        <button
          onclick={() => currentIndex--}
          class="absolute left-4 z-10 p-3 bg-black/50 hover:bg-black/70 rounded-full transition-colors"
        >
          <ChevronLeft class="w-8 h-8 text-white" />
        </button>
      {/if}
      <!-- Image -->
      <img
        src={photoUrl}
        alt={`Photo ${currentIndex + 1}`}
        class="max-w-full max-h-full object-contain rounded-lg"
        style:max-height={'calc(100vh - 200px)'}
      />
      <!-- Next button -->
      {#if currentIndex < photos.length - 1}
        <button
          onclick={() => currentIndex++}
          class="absolute right-4 z-10 p-3 bg-black/50 hover:bg-black/70 rounded-full transition-colors"
        >
          <ChevronRight class="w-8 h-8 text-white" />
        </button>
      {/if}
    </div>
    <!-- Thumbnails -->
    {#if photos.length > 1}
      <div class="flex justify-center gap-2 p-4 bg-black/50">
        {#each photos as photo, index (photo)}
          <button
            onclick={() => (currentIndex = index)}
            class={`w-16 h-16 rounded-lg overflow-hidden border-2 transition-colors ${
              index === currentIndex ? 'border-bambu-green' : 'border-transparent hover:border-bambu-gray'
            }`}
          >
            <img
              src={auth.authEnabled && !currentMediaToken()
                ? undefined
                : api.getArchivePhotoUrl(archiveId, photo)}
              alt={`Thumbnail ${index + 1}`}
              class="w-full h-full object-cover"
            />
          </button>
        {/each}
      </div>
    {/if}
  </div>
  <!-- Delete Confirmation Modal -->
  {#if showDeleteConfirm}
    <ConfirmModal
      title="Delete Photo"
      message="Delete this photo? This cannot be undone."
      confirmText="Delete"
      variant="danger"
      onConfirm={() => {
        onDelete?.(currentPhoto);
        showDeleteConfirm = false;
      }}
      onCancel={() => (showDeleteConfirm = false)}
    />
  {/if}
</Dialog>
