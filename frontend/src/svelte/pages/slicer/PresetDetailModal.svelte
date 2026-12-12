<script lang="ts">
  import { Loader2, X, Pencil, Trash2, AlertTriangle, Copy } from '@lucide/svelte';
  import { api } from '../../../api/client';
  import { type SlicerSetting, type SlicerSettingDetail, type Permission } from '../../../api/client';
  import { showToast } from '../../toast.svelte';
  import { createQuery, createMutation, queryClient } from '../inventory/query.svelte';
  import { type TFunction, extractMetadata, isUserPreset, formatJsonForDisplay } from './profiles';
  import Button from '../../Button.svelte';
  import Card from './Card.svelte';
  import CardContent from './CardContent.svelte';
  let {
    setting,
    onClose,
    onDeleted,
    onDuplicate,
    onEdit,
    hasPermission,
    t,
  }: {
    setting: SlicerSetting;
    onClose: () => void;
    onDeleted: () => void;
    onDuplicate: () => void;
    onEdit: () => void;
    hasPermission: (permission: Permission) => boolean;
    t: TFunction;
  } = $props();
  let showDeleteConfirm = $state(false);
  const detailQuery = createQuery<SlicerSettingDetail>(() => ({
    queryKey: ['cloudSettingDetail', setting.setting_id],
    queryFn: () => api.getCloudSettingDetail(setting.setting_id),
  }));
  const { data: detail, isLoading } = $derived(detailQuery.current);
  const deleteMutation = createMutation({
    mutationFn: () => api.deleteCloudSetting(setting.setting_id),
    onSuccess: () => {
      showToast(t('profiles.presets.toast.deleted'));
      queryClient.invalidateQueries({ queryKey: ['cloudSettings'] });
      onDeleted();
    },
    onError: (error: Error) => showToast(error.message, 'error'),
  });
  const isEditable = $derived(isUserPreset(setting.setting_id));
  const metadata = $derived(extractMetadata(setting.name, detail?.setting?.inherits as string));
</script>

<div class="fixed inset-0 bg-black/50 flex items-center justify-center z-50 p-4">
  <Card className="w-full max-w-3xl max-h-[90vh] flex flex-col overflow-hidden">
    <CardContent className="p-0 flex flex-col min-h-0 flex-1">
      <div class="flex-shrink-0 flex items-center justify-between p-4 border-b border-bambu-dark-tertiary">
        <div class="flex-1 min-w-0">
          <div class="flex items-center gap-2">
            <h2 class="text-xl font-semibold text-white truncate">{setting.name}</h2>
            {#if isEditable}
              <span class="px-2 py-0.5 text-xs font-medium bg-bambu-green/20 text-bambu-green rounded-full">
                {t('profiles.presets.editable')}
              </span>
            {/if}
          </div>
          <div class="flex items-center gap-2 mt-1 text-sm text-bambu-gray">
            <span class="capitalize">{t(`profiles.presets.types.${setting.type}`)}</span>
            {#if metadata.printer}
              <span>•</span><span>{metadata.printer}</span>
            {/if}
          </div>
        </div>
        <button
          onclick={onClose}
          class="p-2 text-bambu-gray hover:text-white hover:bg-bambu-dark-tertiary rounded-lg transition-colors"
        >
          <X class="w-5 h-5" />
        </button>
      </div>
      <div class="flex-1 min-h-0 overflow-y-auto p-4">
        {#if isLoading}
          <div class="flex items-center justify-center py-16">
            <Loader2 class="w-8 h-8 text-bambu-green animate-spin" />
          </div>
        {:else}
          {#if detail}<pre
              class="text-xs text-bambu-gray font-mono whitespace-pre-wrap break-all bg-bambu-dark p-4 rounded-lg border border-bambu-dark-tertiary overflow-x-auto max-w-full"> {formatJsonForDisplay(
                detail,
              )} </pre>
          {:else}
            <div class="text-center py-16 text-bambu-gray">{t('profiles.presets.failedToLoadDetails')}</div>
          {/if}
        {/if}
      </div>
      {#if showDeleteConfirm}
        <div class="flex-shrink-0 p-4 border-t border-bambu-dark-tertiary bg-red-500/5">
          <div class="flex items-center gap-2 mb-3 text-red-700 dark:text-red-400">
            <AlertTriangle class="w-5 h-5" />
            <span class="font-medium">{t('profiles.presets.deleteConfirm')}</span>
          </div>
          <p class="text-sm text-bambu-gray mb-4">
            {t('profiles.presets.deleteWarning', { name: setting.name })}
          </p>
          <div class="flex gap-2">
            <Button
              variant="secondary"
              onclick={() => (showDeleteConfirm = false)}
              disabled={deleteMutation.isPending}
              class="flex-1"
            >
              {t('common.cancel')}
            </Button>
            <Button
              variant="danger"
              onclick={() => deleteMutation.mutate()}
              disabled={deleteMutation.isPending}
              class="flex-1"
            >
              {#if deleteMutation.isPending}
                <Loader2 class="w-4 h-4 animate-spin" />
              {:else}
                <Trash2 class="w-4 h-4" />
              {/if}
              {t('common.delete')}
            </Button>
          </div>
        </div>
      {:else}
        <div class="flex-shrink-0 p-4 border-t border-bambu-dark-tertiary">
          <div class="flex gap-2">
            <Button variant="secondary" onclick={onClose} class="flex-1">{t('common.close')}</Button>
            <Button
              variant="secondary"
              onclick={onDuplicate}
              disabled={!hasPermission('cloud:auth')}
              title={!hasPermission('cloud:auth') ? t('profiles.presets.noDuplicatePermission') : undefined}
            >
              <Copy class="w-4 h-4" />
              {t('profiles.presets.duplicate')}
            </Button>
            {#if isEditable}
              <Button
                variant="secondary"
                onclick={onEdit}
                disabled={isLoading || !detail || !hasPermission('cloud:auth')}
                title={!hasPermission('cloud:auth') ? t('profiles.presets.noEditPermission') : undefined}
              >
                <Pencil class="w-4 h-4" />
                {t('common.edit')}
              </Button>
              <Button
                variant="danger"
                onclick={() => (showDeleteConfirm = true)}
                disabled={!hasPermission('cloud:auth')}
                title={!hasPermission('cloud:auth') ? t('profiles.presets.noDeletePermission') : undefined}
              >
                <Trash2 class="w-4 h-4" />
              </Button>
            {/if}
          </div>
        </div>
      {/if}
    </CardContent>
  </Card>
</div>
