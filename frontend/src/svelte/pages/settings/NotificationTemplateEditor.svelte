<script lang="ts">
  import Modal from '../../Modal.svelte';
  import { X, Save, Loader2, RotateCcw, Plus, Eye } from '@lucide/svelte';
  import { api } from '../../../api/client';
  import { type NotificationTemplate, type NotificationTemplateUpdate } from '../../../api/client';
  import Button from '../../Button.svelte';
  import { untrack } from 'svelte';
  import { t } from '../../i18n';
  import { queryClient, createQuery, createMutation as mutation } from '../inventory/query.svelte';

  interface NotificationTemplateEditorProps {
    template: NotificationTemplate;
    onClose: () => void;
  }

  let { template, onClose }: NotificationTemplateEditorProps = $props();

  let bodyRef = $state<HTMLTextAreaElement | null>(null);

  let titleTemplate = $state(untrack(() => template.title_template));

  let bodyTemplate = $state(untrack(() => template.body_template));

  let error = $state.raw<string | null>(null);

  let showPreview = $state(true);

  // Fetch variables for this event type
  const variablesDataRequest = createQuery(() => ({
    queryKey: ['template-variables'],
    queryFn: api.getTemplateVariables,
  }));
  const { data: variablesData } = $derived(variablesDataRequest.current);

  // Get variables for this template's event type
  const eventVariables = $derived(variablesData?.find((v) => v.event_type === template.event_type));

  // Cancel the previous preview immediately, before the next debounce starts.
  let preview = $state.raw<Awaited<ReturnType<typeof api.previewTemplate>>>();
  let previewLoading = $state(false);
  $effect(() => {
    const draft = { event_type: template.event_type, title_template: titleTemplate, body_template: bodyTemplate };
    preview = undefined;
    const enabled = showPreview && !!titleTemplate && !!bodyTemplate;
    previewLoading = enabled;
    if (!enabled) return;
    const controller = new AbortController();
    const timer = setTimeout(async () => {
      try {
        const result = await api.previewTemplate(draft, controller.signal);
        if (!controller.signal.aborted) preview = result;
      } catch (cause) {
        if (!controller.signal.aborted && cause instanceof Error) error = cause.message;
      } finally {
        if (!controller.signal.aborted) previewLoading = false;
      }
    }, 300);
    return () => {
      clearTimeout(timer);
      controller.abort();
    };
  });

  // Update mutation
  const updateMutation = mutation({
    mutationFn: (data: NotificationTemplateUpdate) => api.updateNotificationTemplate(template.id, data),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['notification-templates'] });
      onClose();
    },
    onError: (err: Error) => {
      error = err.message;
    },
  });

  // Reset mutation
  const resetMutation = mutation({
    mutationFn: () => api.resetNotificationTemplate(template.id),
    onSuccess: (resetTemplate) => {
      titleTemplate = resetTemplate.title_template;
      bodyTemplate = resetTemplate.body_template;
      queryClient.invalidateQueries({ queryKey: ['notification-templates'] });
    },
    onError: (err: Error) => {
      error = err.message;
    },
  });

  const busy = $derived(updateMutation.isPending || resetMutation.isPending);
  const handleSubmit = (e: Event) => {
    e.preventDefault();
    if (busy) return;
    error = null;

    if (!titleTemplate.trim()) {
      error = $t('notifications.titleRequired');
      return;
    }
    if (!bodyTemplate.trim()) {
      error = $t('notifications.bodyRequired');
      return;
    }

    updateMutation.mutate({
      title_template: titleTemplate,
      body_template: bodyTemplate,
    });
  };

  const insertVariable = (variable: string) => {
    const textarea = bodyRef;
    if (!textarea) return;

    const start = textarea.selectionStart;
    const end = textarea.selectionEnd;
    const text = bodyTemplate;
    const before = text.substring(0, start);
    const after = text.substring(end);
    const newValue = before + `{${variable}}` + after;

    bodyTemplate = newValue;

    // Restore focus and cursor position
    setTimeout(() => {
      textarea.focus();
      const newCursor = start + variable.length + 2;
      textarea.setSelectionRange(newCursor, newCursor);
    }, 0);
  };

  const hasChanges = $derived(
    titleTemplate !== template.title_template || bodyTemplate !== template.body_template,
  );
</script>

<Modal label={$t('notifications.editTemplate', { name: template.name })} close={onClose} class="max-w-2xl flex flex-col">
    <!-- Header -->
    <div class="flex items-center justify-between p-4 border-b border-bambu-dark-tertiary shrink-0">
      <h2 class="text-lg font-semibold text-white">
        {$t('notifications.editTemplate', { name: template.name })}
      </h2>
      <button
        onclick={onClose}
        aria-label={$t('common.close')}
        class="p-1 hover:bg-bambu-dark-tertiary rounded transition-colors"
      >
        <X class="w-5 h-5 text-bambu-gray" />
      </button>
    </div>

    <!-- Content -->
    <form onsubmit={handleSubmit} class="flex-1 overflow-y-auto p-4 space-y-4">
      {#if error}<div
          class="p-3 bg-red-100 dark:bg-red-500/20 border border-red-300 dark:border-red-500/50 rounded text-red-700 dark:text-red-400 text-sm"
        >
          {error}
        </div>{/if}

      <!-- Title -->
      <div>
        <label for="notification-template-title" class="block text-sm font-medium text-bambu-gray mb-1">
          {$t('notifications.titleLabel')}
        </label>
        <input
          type="text"
          id="notification-template-title"
          value={titleTemplate}
          oninput={(e) => (titleTemplate = e.currentTarget.value)}
          class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded text-white focus:outline-none focus:ring-1 focus:ring-bambu-green"
          placeholder={$t('notifications.titlePlaceholder')}
        />
      </div>

      <!-- Body -->
      <div>
        <label for="notification-template-body" class="block text-sm font-medium text-bambu-gray mb-1">
          {$t('notifications.bodyLabel')}
        </label>
        <textarea
          bind:this={bodyRef}
          id="notification-template-body"
          value={bodyTemplate}
          oninput={(e) => (bodyTemplate = e.currentTarget.value)}
          rows={4}
          class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded text-white focus:outline-none focus:ring-1 focus:ring-bambu-green font-mono text-sm resize-none"
          placeholder={$t('notifications.bodyPlaceholder')}></textarea>
      </div>

      <!-- Available Variables -->
      {#if eventVariables}<div>
          <span class="block text-sm font-medium text-bambu-gray mb-2">
            {$t('notifications.availableVariables')}
          </span>
          <div class="flex flex-wrap gap-2">
            {#each eventVariables.variables as variable (variable)}
              <button
                type="button"
                onclick={() => insertVariable(variable)}
                class="inline-flex items-center gap-1 px-2 py-1 bg-bambu-dark hover:bg-bambu-dark-tertiary border border-bambu-dark-tertiary rounded text-xs text-bambu-gray hover:text-white transition-colors"
              >
                <Plus class="w-3 h-3" />
                {variable}
              </button>
            {/each}
          </div>
          <p class="text-xs text-bambu-gray/60 mt-1">
            {$t('notifications.clickToInsert')}
          </p>
        </div>{/if}

      <!-- Preview -->
      <div>
        <div class="flex items-center justify-between mb-2">
          <label class="text-sm font-medium text-bambu-gray flex items-center gap-2">
            <Eye class="w-4 h-4" />
            {$t('notifications.livePreview')}
          </label>
          <button
            type="button"
            onclick={() => (showPreview = !showPreview)}
            class="text-xs text-bambu-green hover:text-bambu-green-light"
          >
            {showPreview ? $t('notifications.hide') : $t('notifications.show')}
          </button>
        </div>
        {#if showPreview}<div class="bg-bambu-dark border border-bambu-dark-tertiary rounded p-3 space-y-2">
            {#if previewLoading}<div class="flex items-center gap-2 text-bambu-gray text-sm">
                <Loader2 class="w-4 h-4 animate-spin" />
                {$t('notifications.loadingPreview')}
              </div>{:else}{#if preview}
                <div>
                  <span class="text-xs text-bambu-gray">{$t('notifications.titlePreview')}</span>
                  <div class="text-white font-medium">{preview.title}</div>
                </div>
                <div>
                  <span class="text-xs text-bambu-gray">{$t('notifications.bodyPreview')}</span>
                  <div class="text-white whitespace-pre-wrap text-sm">{preview.body}</div>
                </div>
              {:else}<div class="text-bambu-gray text-sm">
                  {$t('notifications.enterTemplateContent')}
                </div>{/if}{/if}
          </div>{/if}
      </div>
    </form>

    <!-- Footer -->
    <div class="flex items-center justify-between p-4 border-t border-bambu-dark-tertiary shrink-0">
      <Button
        type="button"
        variant="ghost"
        onclick={() => { if (!busy) resetMutation.mutate(); }}
        disabled={busy}
        class="text-orange-600 dark:text-orange-400 hover:text-orange-700 dark:hover:text-orange-300"
      >
        {#if resetMutation.isPending}<Loader2 class="w-4 h-4 animate-spin mr-2" />{:else}<RotateCcw
            class="w-4 h-4 mr-2"
          />{/if}
        {$t('notifications.resetToDefault')}
      </Button>

      <div class="flex gap-2">
        <Button type="button" variant="secondary" onclick={onClose}>
          {$t('notifications.cancel')}
        </Button>
        <Button onclick={handleSubmit} disabled={busy || !hasChanges}>
          {#if updateMutation.isPending}<Loader2 class="w-4 h-4 animate-spin mr-2" />{:else}<Save
              class="w-4 h-4 mr-2"
            />{/if}
          {$t('notifications.save')}
        </Button>
      </div>
    </div>
</Modal>
