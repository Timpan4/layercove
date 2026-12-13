<script lang="ts">
  import { auth, hasPermission } from '../../auth.svelte';
  import { X, Save, Loader2, Upload, Trash2 } from '@lucide/svelte';
  import { api } from '../../../api/client';
  import { type ExternalLink, type ExternalLinkCreate, type ExternalLinkUpdate } from '../../../api/client';
  import { getIconByName } from './icons';
  import Button from '../../Button.svelte';
  import IconPicker from './IconPicker.svelte';
  import { untrack } from 'svelte';
  import { t } from '../../i18n';
  import { queryClient, createMutation as mutation } from '../inventory/query.svelte';

  interface AddExternalLinkModalProps {
    link?: ExternalLink | null;
    onClose: () => void;
  }

  let createdId = $state<number>();
  const canUpload = $derived(!auth.authEnabled || hasPermission('external_links:update'));
  let { link, onClose }: AddExternalLinkModalProps = $props();

  const isEditing = $derived(!!link);

  let fileInputRef = $state<HTMLInputElement | null>(null);

  let name = $state(untrack(() => link?.name || ''));

  let url = $state(untrack(() => link?.url || ''));

  let icon = $state(untrack(() => link?.icon || 'link'));

  let openInNewTab = $state(untrack(() => link?.open_in_new_tab || false));

  let useCustomIcon = $state(untrack(() => !!link?.custom_icon));

  let customIconPreview = $state.raw<string | null>(
    untrack(() => (link?.custom_icon ? api.getExternalLinkIconUrl(link.id) : null)),
  );

  let pendingIconFile = $state.raw<File | null>(null);

  let error = $state.raw<string | null>(null);

  // Close on Escape key
  $effect(() => {
    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') onClose();
    };
    window.addEventListener('keydown', handleKeyDown);
    return () => window.removeEventListener('keydown', handleKeyDown);
  });

  // Create mutation
  const createMutation = mutation({
    mutationFn: async (data: ExternalLinkCreate) => {
      if (createdId === undefined) {
        const created = await api.createExternalLink(data);
        createdId = created.id;
        if (pendingIconFile) void queryClient.invalidateQueries({ queryKey: ['external-links'] });
      }
      if (pendingIconFile) {
        await api.uploadExternalLinkIcon(createdId, pendingIconFile);
        void queryClient.invalidateQueries({ queryKey: ['external-link', String(createdId)] });
      }
    },
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['external-links'] });
      onClose();
    },
    onError: (err: Error) => {
      error = err.message;
    },
  });

  // Update mutation
  const updateMutation = mutation({
    mutationFn: async (data: ExternalLinkUpdate) => {
      const id = link!.id;
      await api.updateExternalLink(id, data);
      try {
        if (pendingIconFile) {
          await api.uploadExternalLinkIcon(id, pendingIconFile);
        } else if (!useCustomIcon && link?.custom_icon) {
          await api.deleteExternalLinkIcon(id);
        }
      } finally {
        void queryClient.invalidateQueries({ queryKey: ['external-link', String(id)] });
        void queryClient.invalidateQueries({ queryKey: ['external-links'] });
      }
    },
    onSuccess: () => onClose(),
    onError: (err: Error) => {
      error = err.message;
    },
  });

  const handleFileSelect = (e: Event & { currentTarget: HTMLInputElement }) => {
    const file = e.currentTarget.files?.[0];
    if (file) {
      // Validate file type
      const validTypes = [
        'image/png',
        'image/jpeg',
        'image/gif',
        'image/svg+xml',
        'image/webp',
        'image/x-icon',
      ];
      if (!validTypes.includes(file.type)) {
        error = 'Please select a valid image file (PNG, JPG, GIF, SVG, WebP, or ICO)';
        return;
      }

      // Validate file size (max 1MB)
      if (file.size > 1024 * 1024) {
        error = 'Image file must be less than 1MB';
        return;
      }

      pendingIconFile = file;
      useCustomIcon = true;

      // Create preview
      const reader = new FileReader();
      reader.onload = (e) => {
        customIconPreview = e.target?.result as string;
      };
      reader.readAsDataURL(file);
    }
  };

  const handleRemoveCustomIcon = () => {
    pendingIconFile = null;
    customIconPreview = null;
    useCustomIcon = false;
    if (fileInputRef) {
      fileInputRef.value = '';
    }
  };

  const handleSubmit = (e: SubmitEvent) => {
    e.preventDefault();
    error = null;

    if (!name.trim()) {
      error = 'Name is required';
      return;
    }

    if (!url.trim()) {
      error = 'URL is required';
      return;
    }

    // Validate URL
    if (!url.startsWith('http://') && !url.startsWith('https://')) {
      error = 'URL must start with http:// or https://';
      return;
    }

    const data = {
      name: name.trim(),
      url: url.trim(),
      icon: useCustomIcon ? icon : icon, // Keep preset icon as fallback
      open_in_new_tab: openInNewTab,
    };

    if (isEditing) {
      updateMutation.mutate(data);
    } else {
      createMutation.mutate(data);
    }
  };

  const isPending = $derived(createMutation.isPending || updateMutation.isPending);

  const PresetIcon = $derived(getIconByName(icon));
</script>

<div
  role="presentation"
  class="fixed inset-0 bg-black/70 flex items-center justify-center z-50 p-4"
  onclick={onClose}
>
  <div
    role="presentation"
    class="bg-bambu-dark-secondary rounded-xl border border-bambu-dark-tertiary w-full max-w-md"
    onclick={(e) => e.stopPropagation()}
  >
    <!-- Header -->
    <div class="flex items-center justify-between px-6 py-4 border-b border-bambu-dark-tertiary">
      <div class="flex items-center gap-3">
        <div class="p-2 rounded-full bg-bambu-green/20 text-bambu-green">
          {#if useCustomIcon && customIconPreview}<img
              src={customIconPreview}
              alt=""
              class="w-5 h-5 rounded"
            />{:else}<PresetIcon class="w-5 h-5" />{/if}
        </div>
        <h2 class="text-lg font-semibold text-white">
          {isEditing ? 'Edit Link' : 'Add External Link'}
        </h2>
      </div>
      <button
        onclick={onClose}
        aria-label={$t('common.close')}
        class="text-bambu-gray hover:text-white transition-colors"
      >
        <X class="w-5 h-5" />
      </button>
    </div>

    <!-- Form -->
    <form onsubmit={handleSubmit} class="p-6 space-y-4">
      {#if error}<div
          class="p-3 bg-red-100 dark:bg-red-500/20 border border-red-300 dark:border-red-500/50 rounded-lg text-sm text-red-700 dark:text-red-400"
        >
          {error}
        </div>{/if}

      <!-- Name -->
      <div>
        <label for="external-link-name" class="block text-sm text-bambu-gray mb-1">Name *</label>
        <input
          id="external-link-name" disabled={createdId !== undefined}
          type="text"
          value={name}
          oninput={(e) => (name = e.currentTarget.value)}
          placeholder="My Link"
          maxlength={50}
          class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none"
        />
      </div>

      <!-- URL -->
      <div>
        <label for="external-link-url" class="block text-sm text-bambu-gray mb-1">URL *</label>
        <input
          id="external-link-url" disabled={createdId !== undefined}
          type="text"
          value={url}
          oninput={(e) => (url = e.currentTarget.value)}
          placeholder="https://example.com"
          class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none"
        />
      </div>

      <!-- Open in New Tab -->
      <div class="flex items-center justify-between">
        <span id="external-link-open-in-new-tab-label" class="text-sm text-bambu-gray">
          {$t('externalLinks.openInNewTab')}
        </span>
        <button
          type="button"
          role="switch"
          disabled={createdId !== undefined}
              aria-checked={openInNewTab}
          aria-labelledby="external-link-open-in-new-tab-label"
          onclick={() => (openInNewTab = !openInNewTab)}
          class={`relative inline-flex h-6 w-11 items-center rounded-full transition-colors ${
            openInNewTab ? 'bg-bambu-green' : 'bg-bambu-dark-tertiary'
          }`}
        >
          <span
            class={`inline-block h-4 w-4 transform rounded-full bg-white transition-transform ${
              openInNewTab ? 'translate-x-6' : 'translate-x-1'
            }`}
          ></span>
        </button>
      </div>

      <!-- Icon Section -->
      <div class="space-y-3">
        <span class="block text-sm text-bambu-gray">Icon</span>

        {#if canUpload}<!-- Custom Icon Upload -->
        <div class="p-3 rounded-lg bg-bambu-dark border border-bambu-dark-tertiary">
          <div class="flex items-center justify-between mb-2">
            <span class="text-sm text-white">Custom Icon</span>
            <input
              bind:this={fileInputRef}
              type="file"
              accept="image/png,image/jpeg,image/gif,image/svg+xml,image/webp,image/x-icon"
              class="hidden"
              onchange={handleFileSelect}
            />
            {#if useCustomIcon && customIconPreview}<div class="flex items-center gap-2">
                <img
                  src={customIconPreview}
                  alt="Custom icon"
                  class="w-8 h-8 rounded border border-bambu-dark-tertiary"
                />
                <button
                  type="button"
                  onclick={handleRemoveCustomIcon}
                  class="p-1 text-red-700 dark:text-red-400 hover:text-red-800 dark:hover:text-red-300 transition-colors"
                  title="Remove custom icon"
                >
                  <Trash2 class="w-4 h-4" />
                </button>
              </div>{:else}<Button
                type="button"
                variant="secondary"
                size="sm"
                onclick={() => fileInputRef?.click()}
              >
                <Upload class="w-4 h-4" />
                Upload
              </Button>{/if}
          </div>
          <p class="text-xs text-bambu-gray">PNG, JPG, GIF, SVG, WebP, or ICO. Max 1MB.</p>
        </div>

        {/if}
        <!-- Preset Icon Picker -->
        {#if !useCustomIcon && createdId === undefined}<div>
            <span class="text-sm text-bambu-gray block mb-2">Or choose a preset icon</span>
            <IconPicker
              value={icon}
              onChange={(value) => {
                icon = value;
              }}
            />
          </div>{/if}
      </div>

      <!-- Actions -->
      <div class="flex gap-3 pt-2">
        <Button type="button" variant="secondary" onclick={onClose} class="flex-1">Cancel</Button>
        <Button type="submit" disabled={isPending} class="flex-1">
          {#if isPending}<Loader2 class="w-4 h-4 animate-spin" />{:else}<Save class="w-4 h-4" />{/if}
          {createdId !== undefined ? $t('common.retry') : isEditing ? 'Save' : 'Add'}
        </Button>
      </div>
    </form>
  </div>
</div>
