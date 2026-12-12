<script lang="ts">
  import {
    Settings2,
    Printer as PrinterIcon,
    Droplet,
    X,
    Pencil,
    Trash2,
    Save,
    AlertTriangle,
    Sparkles,
    Eye,
    EyeOff,
  } from '@lucide/svelte';
  import { showToast } from '../../toast.svelte';
  import {
    type TFunction,
    type CustomTemplate,
    loadCustomTemplates,
    isSettings,
    saveCustomTemplates,
  } from './profiles';
  import Button from '../../Button.svelte';
  import Card from './Card.svelte';
  import CardContent from './CardContent.svelte';
  let {
    onClose,
    onApply,
    t,
  }: {
    onClose: () => void;
    onApply: (template: CustomTemplate) => void;
    t: TFunction;
  } = $props();
  let templates = $state<CustomTemplate[]>(loadCustomTemplates());
  let filterType = $state<'all' | 'filament' | 'print' | 'printer'>('all');
  let editingId = $state<string | null>(null);
  let editName = $state('');
  let editDesc = $state('');
  let editSettings = $state('{}');
  let editSettingsError = $state<string | null>(null);
  let deleteConfirmId = $state<string | null>(null);
  const filteredTemplates = $derived(
    filterType === 'all' ? templates : templates.filter((tpl) => tpl.type === filterType),
  );
  const saveTemplates = (updated: CustomTemplate[]) => {
    try {
      saveCustomTemplates(updated);
    } catch {
      showToast(t('slicerReview.storageError'), 'error');
      return false;
    }
    templates = updated;
    return true;
  };
  const handleDelete = (id: string) => {
    const updated = templates.filter((tpl) => tpl.id !== id);
    if (!saveTemplates(updated)) return;
    deleteConfirmId = null;
    showToast(t('profiles.templates.toast.deleted'));
  };
  const handleEdit = (template: CustomTemplate) => {
    editingId = template.id;
    editName = template.name;
    editDesc = template.description;
    editSettings = JSON.stringify(template.settings, null, 2);
    editSettingsError = null;
  };
  const handleSaveEdit = () => {
    if (!editingId || !editName.trim()) return;
    try {
      const settings: unknown = JSON.parse(editSettings);
      if (!isSettings(settings)) {
        editSettingsError = t('profiles.presets.invalidJson', {
          defaultValue: 'Enter a JSON object with preset settings.',
        });
        return;
      }
      const updated = templates.map((tpl) =>
        tpl.id === editingId
          ? { ...tpl, name: editName.trim(), description: editDesc.trim(), settings }
          : tpl,
      );
      if (!saveTemplates(updated)) return;
      editingId = null;
      showToast(t('profiles.templates.toast.updated'));
    } catch (e) {
      editSettingsError = (e as Error).message;
    }
  };
  const handleCancelEdit = () => {
    editingId = null;
    editName = '';
    editDesc = '';
    editSettings = '{}';
    editSettingsError = null;
  };
  const toggleShowInModal = (id: string) => {
    const updated = templates.map((tpl) => (tpl.id === id ? { ...tpl, showInModal: !tpl.showInModal } : tpl));
    saveTemplates(updated);
  };
  const typeLabels = $derived({
    filament: {
      label: t('profiles.presets.types.filament'),
      icon: Droplet,
      color: 'text-amber-600 dark:text-amber-400',
    },
    print: {
      label: t('profiles.presets.types.process'),
      icon: Settings2,
      color: 'text-blue-600 dark:text-blue-400',
    },
    printer: {
      label: t('profiles.presets.types.printer'),
      icon: PrinterIcon,
      color: 'text-purple-600 dark:text-purple-400',
    },
  });
  const templateToDelete = $derived(
    deleteConfirmId ? templates.find((tpl) => tpl.id === deleteConfirmId) : null,
  );
  // Handle Escape key
  $effect(() => {
    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        if (deleteConfirmId) {
          deleteConfirmId = null;
        } else if (editingId) {
          handleCancelEdit();
        } else {
          onClose();
        }
      }
    };
    window.addEventListener('keydown', handleKeyDown);
    return () => window.removeEventListener('keydown', handleKeyDown);
  });
</script>

<div class="fixed inset-0 bg-black/70 flex items-center justify-center z-50 p-4">
  {#if templateToDelete}
    <div class="fixed inset-0 bg-black/50 flex items-center justify-center z-60">
      <Card className="w-full max-w-md">
        <CardContent className="p-6">
          <div class="flex items-center gap-3 mb-4">
            <div class="p-2 bg-red-500/20 rounded-lg">
              <AlertTriangle class="w-6 h-6 text-red-600 dark:text-red-400" />
            </div>
            <div>
              <h3 class="text-lg font-semibold text-white">{t('profiles.templates.deleteTitle')}</h3>
              <p class="text-sm text-bambu-gray">{t('profiles.templates.deleteWarning')}</p>
            </div>
          </div>
          <p class="text-white mb-6">
            {t('profiles.templates.deleteConfirm', { name: templateToDelete.name })}
          </p>
          <div class="flex gap-2">
            <Button variant="secondary" onclick={() => (deleteConfirmId = null)} class="flex-1">
              {t('common.cancel')}
            </Button>
            <Button onclick={() => handleDelete(deleteConfirmId!)} class="flex-1 bg-red-500 hover:bg-red-600">
              <Trash2 class="w-4 h-4" />
              {t('common.delete')}
            </Button>
          </div>
        </CardContent>
      </Card>
    </div>
  {/if}
  <Card className="w-full max-w-2xl max-h-[80vh] flex flex-col">
    <CardContent className="p-0 flex flex-col h-full">
      <div class="flex items-center justify-between p-4 border-b border-bambu-dark-tertiary">
        <h2 class="text-lg font-semibold text-white flex items-center gap-2">
          <Sparkles class="w-5 h-5 text-amber-600 dark:text-amber-400" />
          {t('profiles.templates.title')}
        </h2>
        <button onclick={onClose} class="text-bambu-gray hover:text-white"> <X class="w-5 h-5" /> </button>
      </div>
      <div class="flex items-center gap-2 p-4 border-b border-bambu-dark-tertiary">
        <span class="text-sm text-bambu-gray">{t('profiles.templates.typeFilter')}</span>
        {#each ['all', 'filament', 'print', 'printer'] as const as type (type)}
          <button
            onclick={() => (filterType = type)}
            class={`px-3 py-1 text-sm rounded-lg transition-colors ${
              filterType === type
                ? 'bg-bambu-green text-white'
                : 'bg-bambu-dark text-bambu-gray hover:text-white'
            }`}
          >
            {type === 'all' ? t('common.all') : typeLabels[type].label}
          </button>
        {/each}
      </div>
      <div class="flex-1 overflow-y-auto p-4">
        {#if filteredTemplates.length === 0}
          <div class="text-center py-12 text-bambu-gray">
            <Sparkles class="w-12 h-12 mx-auto mb-4 opacity-30" />
            <p>{t('profiles.templates.noTemplates')}</p>
            <p class="text-sm mt-1">{t('profiles.templates.createFirst')}</p>
          </div>
        {:else}
          <div class="space-y-2">
            {#each filteredTemplates as template (template.id)}{@const typeInfo = typeLabels[template.type]}
              {@const TypeIcon = typeInfo.icon}
              {#if editingId === template.id}
                <div class="p-4 bg-bambu-dark rounded-lg border border-bambu-green">
                  <div class="grid grid-cols-2 gap-3 mb-3">
                    <input
                      type="text"
                      value={editName}
                      oninput={(e) => (editName = e.currentTarget.value)}
                      placeholder={t('profiles.templates.namePlaceholder')}
                      class="px-3 py-2 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded text-white text-sm focus:border-bambu-green focus:outline-none"
                      {@attach (node) => {
                        node.focus();
                      }}
                    />
                    <input
                      type="text"
                      value={editDesc}
                      oninput={(e) => (editDesc = e.currentTarget.value)}
                      placeholder={t('profiles.templates.descriptionPlaceholder')}
                      class="px-3 py-2 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded text-white text-sm focus:border-bambu-green focus:outline-none"
                    />
                  </div>
                  <div class="mb-3">
                    <label for={'template-' + template.id} class="text-xs text-bambu-gray mb-1 block">
                      {t('profiles.templates.settingsJson')}
                    </label>
                    <textarea
                      id={'template-' + template.id}
                      value={editSettings}
                      oninput={(e) => {
                        editSettings = e.currentTarget.value;
                        editSettingsError = null;
                      }}
                      rows={6}
                      class={`w-full px-3 py-2 bg-bambu-dark-secondary border rounded text-white text-sm font-mono focus:outline-none ${
                        editSettingsError
                          ? 'border-red-500'
                          : 'border-bambu-dark-tertiary focus:border-bambu-green'
                      }`}></textarea>
                    {#if editSettingsError}
                      <p class="text-xs text-red-700 dark:text-red-400 mt-1">{editSettingsError}</p>
                    {/if}
                  </div>
                  <div class="flex gap-2">
                    <Button size="sm" onclick={handleSaveEdit} disabled={!editName.trim()}>
                      <Save class="w-4 h-4" /> Save
                    </Button>
                    <Button size="sm" variant="secondary" onclick={handleCancelEdit}>Cancel</Button>
                  </div>
                </div>
              {:else}
                <div
                  class="flex items-center gap-3 p-3 bg-bambu-dark rounded-lg border border-bambu-dark-tertiary hover:border-bambu-gray-dark transition-colors"
                >
                  <TypeIcon class={`w-5 h-5 ${typeInfo.color} flex-shrink-0`} />
                  <div class="flex-1 min-w-0">
                    <p class="text-sm font-medium text-white">{template.name}</p>
                    <p class="text-xs text-bambu-gray truncate">{template.description}</p>
                  </div>
                  <span class="text-xs text-bambu-gray-dark px-2 py-1 bg-bambu-dark-secondary rounded">
                    {t('profiles.templates.fieldsCount', { count: Object.keys(template.settings).length })}
                  </span>
                  <button
                    onclick={() => toggleShowInModal(template.id)}
                    class={`p-1 transition-colors ${
                      template.showInModal
                        ? 'text-bambu-green hover:text-bambu-green/70'
                        : 'text-bambu-gray hover:text-white'
                    }`}
                    title={template.showInModal
                      ? t('profiles.templates.shownInModals')
                      : t('profiles.templates.hiddenInModals')}
                  >
                    {#if template.showInModal}
                      <Eye class="w-4 h-4" />
                    {:else}
                      <EyeOff class="w-4 h-4" />
                    {/if}
                  </button>
                  <button
                    onclick={() => onApply(template)}
                    class="px-3 py-1 text-xs bg-bambu-green/20 text-bambu-green rounded hover:bg-bambu-green/30 transition-colors"
                  >
                    {t('profiles.templates.apply')}
                  </button>
                  <button
                    onclick={() => handleEdit(template)}
                    class="p-1 text-bambu-gray hover:text-white"
                    title={t('common.edit')}
                  >
                    <Pencil class="w-4 h-4" />
                  </button>
                  <button
                    onclick={() => (deleteConfirmId = template.id)}
                    class="p-1 text-bambu-gray hover:text-red-600 dark:hover:text-red-400"
                    title={t('common.delete')}
                  >
                    <Trash2 class="w-4 h-4" />
                  </button>
                </div>
              {/if}
            {/each}
          </div>
        {/if}
      </div>
    </CardContent>
  </Card>
</div>
