<script lang="ts">
  import { Clock, Plus, Trash2, ChevronDown, Edit3, Calendar, Timer, Printer } from '@lucide/svelte';
  import { type PrinterMaintenanceOverview, type MaintenanceType, type Permission } from '../../../api/client';
  import { focusInput } from './dialog';
  import Button from '../../Button.svelte';
  import ConfirmModal from './ConfirmModal.svelte';
  import { type TFunction, iconMap, getIcon, formatIntervalLabel } from './maintenance';

  let {
    overview,
    types,
    onUpdateInterval,
    onAddType,
    onUpdateType,
    onDeleteType,
    onRestoreDefaults,
    isRestoringDefaults,
    onAssignType,
    onRemoveItem,
    hasPermission,
    t,
  }: {
    overview: PrinterMaintenanceOverview[] | undefined;
    types: MaintenanceType[];
    onUpdateInterval: (
      id: number,
      data: { custom_interval_hours?: number | null; custom_interval_type?: 'hours' | 'days' | null },
    ) => void;
    onAddType: (
      data: {
        name: string;
        description?: string;
        default_interval_hours: number;
        interval_type: 'hours' | 'days';
        icon?: string;
        wiki_url?: string | null;
      },
      printerIds: number[],
    ) => void;
    onUpdateType: (
      id: number,
      data: {
        name?: string;
        default_interval_hours?: number;
        interval_type?: 'hours' | 'days';
        icon?: string;
        wiki_url?: string | null;
      },
    ) => void;
    onDeleteType: (id: number) => void;
    onRestoreDefaults: () => void;
    isRestoringDefaults: boolean;
    onAssignType: (printerId: number, typeId: number) => void;
    onRemoveItem: (itemId: number) => void;
    hasPermission: (permission: Permission) => boolean;
    t: TFunction;
  } = $props();

  let editingInterval = $state<number | null>(null);
  let intervalInput = $state('');
  let intervalTypeInput = $state<'hours' | 'days'>('hours');
  let showAddType = $state(false);
  let newTypeName = $state('');
  let newTypeInterval = $state('100');
  let newTypeIntervalType = $state<'hours' | 'days'>('hours');
  let newTypeIcon = $state('Wrench');
  let newTypeWikiUrl = $state('');
  let selectedPrinters = $state<Set<number>>(new Set());
  let expandedType = $state<number | null>(null);
  let pendingSystemDelete = $state<MaintenanceType | null>(null);
  const printers = $derived.by(() => {
    if (!overview) return [];
    return overview.map((o) => ({ id: o.printer_id, name: o.printer_name }));
  });
  const getAssignedPrinters = (typeId: number) => {
    if (!overview) return [];
    return overview
      .filter((p) => p.maintenance_items.some((item) => item.maintenance_type_id === typeId))
      .map((p) => ({
        printerId: p.printer_id,
        printerName: p.printer_name,
        itemId: p.maintenance_items.find((item) => item.maintenance_type_id === typeId)?.id,
      }));
  };
  const getUnassignedPrinters = (typeId: number) => {
    if (!overview) return [];
    const assignedIds = new Set(getAssignedPrinters(typeId).map((p) => p.printerId));
    return printers.filter((p) => !assignedIds.has(p.id));
  };
  let editingType = $state<MaintenanceType | null>(null);
  let editTypeName = $state('');
  let editTypeInterval = $state('');
  let editTypeIntervalType = $state<'hours' | 'days'>('hours');
  let editTypeIcon = $state('Wrench');
  let editTypeWikiUrl = $state('');
  const startEditType = (type: MaintenanceType) => {
    editingType = type;
    editTypeName = type.name;
    editTypeInterval = type.default_interval_hours.toString();
    editTypeIntervalType = type.interval_type || 'hours';
    editTypeIcon = type.icon || 'Wrench';
    editTypeWikiUrl = type.wiki_url || '';
  };
  const handleSaveEditType = () => {
    if (editingType && editTypeName.trim() && parseFloat(editTypeInterval) > 0) {
      onUpdateType(editingType.id, {
        name: editTypeName.trim(),
        default_interval_hours: parseFloat(editTypeInterval),
        interval_type: editTypeIntervalType,
        icon: editTypeIcon,
        wiki_url: editTypeWikiUrl.trim() || null,
      });
      editingType = null;
    }
  };
  const handleSaveInterval = (itemId: number, defaultInterval: number, defaultIntervalType: 'hours' | 'days') => {
    const newInterval = parseFloat(intervalInput);
    if (!isNaN(newInterval) && newInterval > 0) {
      const customInterval = Math.abs(newInterval - defaultInterval) < 0.01 ? null : newInterval;
      const customIntervalType = intervalTypeInput !== defaultIntervalType ? intervalTypeInput : null;
      onUpdateInterval(itemId, {
        custom_interval_hours: customInterval,
        custom_interval_type: customIntervalType,
      });
    }
    editingInterval = null;
  };
  const handleAddType = (e: SubmitEvent) => {
    e.preventDefault();
    if (newTypeName.trim() && parseFloat(newTypeInterval) > 0 && selectedPrinters.size > 0) {
      onAddType(
        {
          name: newTypeName.trim(),
          default_interval_hours: parseFloat(newTypeInterval),
          interval_type: newTypeIntervalType,
          icon: newTypeIcon,
          wiki_url: newTypeWikiUrl.trim() || null,
        },
        Array.from(selectedPrinters),
      );
      newTypeName = '';
      newTypeInterval = '100';
      newTypeIntervalType = 'hours';
      newTypeWikiUrl = '';
      selectedPrinters = new Set();
      showAddType = false;
    }
  };
  const togglePrinterSelection = (printerId: number) => {
    const next = new Set(selectedPrinters);
    if (next.has(printerId)) next.delete(printerId);
    else next.add(printerId);
    selectedPrinters = next;
  };
  const printerItems = $derived(
    overview
      ?.map((p) => ({
        printerId: p.printer_id,
        printerName: p.printer_name,
        items: [...p.maintenance_items].sort((a, b) => a.maintenance_type_id - b.maintenance_type_id),
      }))
      .sort((a, b) => a.printerName.localeCompare(b.printerName)) || [],
  );
  const systemTypes = $derived(types.filter((t) => t.is_system));
  const customTypes = $derived(types.filter((t) => !t.is_system));
</script>

<div class="space-y-8">
  <div>
    <div class="flex flex-wrap items-center justify-between gap-2 mb-4">
      <div>
        <h2 class="text-lg font-semibold text-white">{t('maintenance.maintenanceTypes')}</h2>
        <p class="text-sm text-bambu-gray mt-1">{t('maintenance.maintenanceTypesDescription')}</p>
      </div>
      <div class="flex items-center gap-2">
        <Button
          variant="secondary"
          onclick={onRestoreDefaults}
          disabled={!hasPermission('maintenance:delete') || isRestoringDefaults}
          title={!hasPermission('maintenance:delete') ? t('maintenance.noPermissionDeleteTypes') : undefined}
        >
          {t('maintenance.restoreDefaults')}
        </Button>
        <Button
          onclick={() => (showAddType = !showAddType)}
          disabled={!hasPermission('maintenance:create')}
          title={!hasPermission('maintenance:create') ? t('maintenance.noPermissionEditTypes') : undefined}
        >
          <Plus class="w-4 h-4" />
          {t('maintenance.addCustomType')}
        </Button>
      </div>
    </div>
    {#if showAddType}
      <div class="bg-bambu-dark-secondary rounded-xl border border-bambu-dark-tertiary card-shadow mb-6">
        <div class="p-6 py-4">
          <form onsubmit={handleAddType}>
            <div class="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-4 gap-4">
              <div class="lg:col-span-2">
                <label for="maintenance-new-name" class="block text-xs text-bambu-gray mb-1.5">
                  {t('common.name')}
                </label>
                <input
                  type="text"
                  id="maintenance-new-name"
                  value={newTypeName}
                  oninput={(e) => (newTypeName = e.currentTarget.value)}
                  class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white text-sm focus:border-bambu-green focus:outline-none"
                  placeholder={t('maintenance.exampleName')}
                  use:focusInput
                />
              </div>
              <div>
                <label for="maintenance-new-interval-type" class="block text-xs text-bambu-gray mb-1.5">
                  {t('maintenance.intervalType')}
                </label>
                <select
                  id="maintenance-new-interval-type"
                  value={newTypeIntervalType}
                  onchange={(e) => {
                    newTypeIntervalType = e.currentTarget.value as 'hours' | 'days';
                    // Set sensible default based on type
                    if (e.currentTarget.value === 'days') {
                      newTypeInterval = '30';
                    } else {
                      newTypeInterval = '100';
                    }
                  }}
                  class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white text-sm focus:border-bambu-green focus:outline-none"
                >
                  <option value="hours">{t('maintenance.printHours')}</option>
                  <option value="days">{t('maintenance.calendarDays')}</option>
                </select>
              </div>
              <div>
                <label for="maintenance-new-interval-value" class="block text-xs text-bambu-gray mb-1.5">
                  {t('maintenance.intervalValue', {
                    type:
                      newTypeIntervalType === 'days'
                        ? t('maintenance.calendarDays').toLowerCase()
                        : t('common.hours'),
                  })}
                </label>
                <input
                  id="maintenance-new-interval-value"
                  type="number"
                  value={newTypeInterval}
                  oninput={(e) => (newTypeInterval = e.currentTarget.value)}
                  class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white text-sm focus:border-bambu-green focus:outline-none"
                  min="1"
                />
              </div>
            </div>
            <div class="mt-4 flex items-end justify-between">
              <div>
                <span class="block text-xs text-bambu-gray mb-1.5">{t('maintenance.icon')}</span>
                <div class="flex flex-wrap gap-1">
                  {#each Object.keys(iconMap) as iconName}
                    {@const IconComp = iconMap[iconName]}
                    <button
                      type="button"
                      aria-label={`${t('maintenance.icon')} ${iconName}`}
                      aria-pressed={newTypeIcon === iconName}
                      onclick={() => (newTypeIcon = iconName)}
                      class={`p-2 rounded-lg transition-colors ${
                        newTypeIcon === iconName
                          ? 'bg-bambu-green text-white'
                          : 'bg-bambu-dark text-bambu-gray hover:text-white hover:bg-bambu-dark-tertiary'
                      }`}
                    >
                      <IconComp class="w-4 h-4" />
                    </button>
                  {/each}
                </div>
              </div>
            </div>
            <div class="mt-4">
              <label for="maintenance-new-link" class="block text-xs text-bambu-gray mb-1.5">
                {t('maintenance.documentationLink')}
              </label>
              <input
                type="url"
                id="maintenance-new-link"
                value={newTypeWikiUrl}
                oninput={(e) => (newTypeWikiUrl = e.currentTarget.value)}
                class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white text-sm focus:border-bambu-green focus:outline-none"
                placeholder="https://wiki.bambulab.com/..."
              />
            </div>
            <div class="mt-4">
              <span class="block text-xs text-bambu-gray mb-1.5">{t('maintenance.assignToPrinters')}</span>
              <div class="flex flex-wrap gap-2">
                {#each printers as p (p.id)}
                  <button
                    type="button"
                    onclick={() => togglePrinterSelection(p.id)}
                    class={`px-3 py-1.5 rounded-lg text-sm transition-colors ${
                      selectedPrinters.has(p.id)
                        ? 'bg-bambu-green text-white'
                        : 'bg-bambu-dark text-bambu-gray hover:text-white hover:bg-bambu-dark-tertiary'
                    }`}
                  >
                    {p.name}
                  </button>
                {/each}
              </div>
              {#if selectedPrinters.size === 0}
                <p class="text-xs text-orange-700 dark:text-orange-400 mt-1">
                  {t('maintenance.selectAtLeastOnePrinter')}
                </p>
              {/if}
            </div>
            <div class="mt-4 flex justify-end gap-2">
              <Button
                type="button"
                variant="secondary"
                onclick={() => {
                  showAddType = false;
                  selectedPrinters = new Set();
                }}
              >
                {t('common.cancel')}
              </Button>
              <Button type="submit" disabled={!newTypeName.trim() || selectedPrinters.size === 0}>
                {t('maintenance.addType')}
              </Button>
            </div>
          </form>
        </div>
      </div>
    {/if}
    <div class="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-3 gap-3">
      {#each systemTypes as type}
        {@const Icon = getIcon(type.icon)}
        {@const intervalType = type.interval_type || 'hours'}
        <div class="bg-bambu-dark-secondary rounded-xl p-4 border border-bambu-dark-tertiary">
          <div class="flex items-center gap-3">
            <div class="p-2.5 bg-bambu-dark rounded-lg"><Icon class="w-5 h-5 text-bambu-gray" /></div>
            <div class="flex-1 min-w-0">
              <div class="text-sm font-medium text-white truncate">{type.name}</div>
              <div class="text-xs text-bambu-gray mt-0.5 flex items-center gap-1">
                {#if intervalType === 'days'}
                  <Calendar class="w-3 h-3" />
                {:else}
                  <Timer class="w-3 h-3" />
                {/if}
                {formatIntervalLabel(type.default_interval_hours, intervalType, t)}
              </div>
            </div>
            <button
              aria-label={`${t('common.delete')} ${type.name}`}
              onclick={() => {
                if (!hasPermission('maintenance:delete')) return;
                pendingSystemDelete = type;
              }}
              disabled={!hasPermission('maintenance:delete')}
              title={!hasPermission('maintenance:delete') ? t('maintenance.noPermissionDeleteTypes') : undefined}
              class={`p-2 rounded-lg hover:bg-bambu-dark text-bambu-gray hover:text-red-600 dark:hover:text-red-400 transition-colors ${!hasPermission('maintenance:delete') ? 'opacity-50 cursor-not-allowed' : ''}`}
            >
              <Trash2 class="w-4 h-4" />
            </button>
          </div>
        </div>
      {/each}
      {#each customTypes as type}
        {@const Icon = getIcon(type.icon)}
        {@const intervalType = type.interval_type || 'hours'}
        {@const isEditing = editingType?.id === type.id}
        {#if isEditing}
          <div class="bg-bambu-dark-secondary rounded-xl p-4 border border-bambu-green">
            <div class="space-y-3">
              <input
                type="text"
                value={editTypeName}
                oninput={(e) => (editTypeName = e.currentTarget.value)}
                class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white text-sm focus:border-bambu-green focus:outline-none"
                placeholder={t('common.name')}
                use:focusInput
              />
              <div class="flex gap-2">
                <select
                  value={editTypeIntervalType}
                  onchange={(e) => (editTypeIntervalType = e.currentTarget.value as 'hours' | 'days')}
                  class="flex-1 px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white text-sm focus:border-bambu-green focus:outline-none"
                >
                  <option value="hours">{t('maintenance.printHours')}</option>
                  <option value="days">{t('maintenance.calendarDays')}</option>
                </select>
                <input
                  type="number"
                  value={editTypeInterval}
                  oninput={(e) => (editTypeInterval = e.currentTarget.value)}
                  class="w-24 px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white text-sm focus:border-bambu-green focus:outline-none"
                  min="1"
                />
              </div>
              <div class="flex flex-wrap gap-1">
                {#each Object.keys(iconMap) as iconName}
                  {@const IconComp = iconMap[iconName]}
                  <button
                    type="button"
                    aria-label={`${t('maintenance.icon')} ${iconName}`}
                    aria-pressed={editTypeIcon === iconName}
                    onclick={() => (editTypeIcon = iconName)}
                    class={`p-1.5 rounded transition-colors ${
                      editTypeIcon === iconName
                        ? 'bg-bambu-green text-white'
                        : 'bg-bambu-dark text-bambu-gray hover:text-white'
                    }`}
                  >
                    <IconComp class="w-3.5 h-3.5" />
                  </button>
                {/each}
              </div>
              <input
                type="url"
                value={editTypeWikiUrl}
                oninput={(e) => (editTypeWikiUrl = e.currentTarget.value)}
                class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white text-sm focus:border-bambu-green focus:outline-none"
                placeholder={t('maintenance.documentationLink')}
              />
              <div class="flex gap-2">
                <Button size="sm" onclick={handleSaveEditType} disabled={!editTypeName.trim()}>
                  {t('common.save')}
                </Button>
                <Button size="sm" variant="secondary" onclick={() => (editingType = null)}>
                  {t('common.cancel')}
                </Button>
              </div>
            </div>
          </div>
        {:else}
          {@const assignedPrinters = getAssignedPrinters(type.id)}
          {@const unassignedPrinters = getUnassignedPrinters(type.id)}
          {@const isExpanded = expandedType === type.id}
          <div class="bg-bambu-dark-secondary rounded-xl p-4 border border-bambu-green/30">
            <div class="flex items-center gap-3">
              <div class="p-2.5 bg-bambu-green/20 rounded-lg"><Icon class="w-5 h-5 text-bambu-green" /></div>
              <div class="flex-1 min-w-0">
                <div class="flex items-center gap-2">
                  <span class="text-sm font-medium text-white truncate">{type.name}</span>
                  <span class="px-1.5 py-0.5 bg-bambu-green/20 text-bambu-green text-[10px] font-medium rounded">
                    {t('maintenance.custom')}
                  </span>
                </div>
                <div class="text-xs text-bambu-gray mt-0.5 flex items-center gap-1">
                  {#if intervalType === 'days'}
                    <Calendar class="w-3 h-3" />
                  {:else}
                    <Timer class="w-3 h-3" />
                  {/if}
                  {formatIntervalLabel(type.default_interval_hours, intervalType, t)}
                </div>
              </div>
              <button
                onclick={() => (expandedType = isExpanded ? null : type.id)}
                class={`px-2 py-1 rounded-lg border transition-colors flex items-center gap-1 ${
                  assignedPrinters.length > 0
                    ? 'border-bambu-green/50 bg-bambu-green/10 text-bambu-green hover:bg-bambu-green/20'
                    : 'border-orange-300 bg-orange-50 text-orange-700 hover:bg-orange-100 dark:border-orange-400/50 dark:bg-orange-400/10 dark:text-orange-400 dark:hover:bg-orange-400/20'
                }`}
                title={t('maintenance.printersAssignedClick', { count: assignedPrinters.length })}
              >
                <Printer class="w-3 h-3" />
                <span class="text-xs font-medium">{assignedPrinters.length}</span>
                <ChevronDown class={`w-3 h-3 transition-transform ${isExpanded ? 'rotate-180' : ''}`} />
              </button>
              <button
                onclick={() => startEditType(type)}
                disabled={!hasPermission('maintenance:update')}
                title={!hasPermission('maintenance:update') ? t('maintenance.noPermissionEditTypes') : undefined}
                class={`p-2 rounded-lg hover:bg-bambu-dark text-bambu-gray hover:text-white transition-colors ${!hasPermission('maintenance:update') ? 'opacity-50 cursor-not-allowed' : ''}`}
              >
                <Edit3 class="w-4 h-4" />
              </button>
              <button
                onclick={() => {
                  if (confirm(t('maintenance.deleteTypeConfirm', { name: type.name }))) {
                    onDeleteType(type.id);
                  }
                }}
                disabled={!hasPermission('maintenance:delete')}
                title={!hasPermission('maintenance:delete') ? t('maintenance.noPermissionDeleteTypes') : undefined}
                class={`p-2 rounded-lg hover:bg-bambu-dark text-bambu-gray hover:text-red-600 dark:hover:text-red-400 transition-colors ${!hasPermission('maintenance:delete') ? 'opacity-50 cursor-not-allowed' : ''}`}
              >
                <Trash2 class="w-4 h-4" />
              </button>
            </div>
            {#if isExpanded}
              <div class="mt-3 pt-3 border-t border-bambu-dark-tertiary">
                <p class="text-xs text-bambu-gray mb-2">{t('maintenance.assignedToPrinters')}</p>
                {#if assignedPrinters.length === 0}
                  <p class="text-xs text-orange-700 dark:text-orange-400">{t('maintenance.noPrintersAssigned')}</p>
                {:else}
                  <div class="flex flex-wrap gap-1 mb-2">
                    {#each assignedPrinters as p (p.printerId)}
                      <span
                        class="inline-flex items-center gap-1 px-2 py-1 bg-bambu-dark rounded text-xs text-white"
                      >
                        {p.printerName}
                        <button
                          onclick={() => p.itemId && onRemoveItem(p.itemId)}
                          disabled={!hasPermission('maintenance:delete')}
                          title={!hasPermission('maintenance:delete')
                            ? t('maintenance.noPermissionRemovePrinter')
                            : t('maintenance.removeFromPrinter')}
                          class={`ml-1 ${hasPermission('maintenance:delete') ? 'hover:text-red-600 dark:hover:text-red-400' : 'opacity-50 cursor-not-allowed'}`}
                        >
                          ×
                        </button>
                      </span>
                    {/each}
                  </div>
                {/if}
                {#if unassignedPrinters.length > 0}
                  <div class="flex flex-wrap gap-1">
                    <span class="text-xs text-bambu-gray mr-1">{t('maintenance.addPrinterShort')}</span>
                    {#each unassignedPrinters as p (p.id)}
                      <button
                        onclick={() => onAssignType(p.id, type.id)}
                        disabled={!hasPermission('maintenance:create')}
                        title={!hasPermission('maintenance:create')
                          ? t('maintenance.noPermissionAssignPrinter')
                          : undefined}
                        class={`px-2 py-1 bg-bambu-dark rounded text-xs transition-colors ${hasPermission('maintenance:create') ? 'hover:bg-bambu-green/20 text-bambu-gray hover:text-bambu-green' : 'opacity-50 cursor-not-allowed text-bambu-gray'}`}
                      >
                        +
                        {p.name}
                      </button>
                    {/each}
                  </div>
                {/if}
              </div>
            {/if}
          </div>
        {/if}
      {/each}
    </div>
  </div>
  {#if printerItems.length > 0}
    <div>
      <div class="mb-4">
        <h2 class="text-lg font-semibold text-white">{t('maintenance.intervalOverrides')}</h2>
        <p class="text-sm text-bambu-gray mt-1">{t('maintenance.intervalOverridesDescription')}</p>
      </div>
      <div class="space-y-4">
        {#each printerItems as printer (printer.printerId)}
          <div class="bg-bambu-dark-secondary rounded-xl border border-bambu-dark-tertiary card-shadow">
            <div class="p-6 py-4">
              <h3 class="text-sm font-medium text-white mb-3">{printer.printerName}</h3>
              <div class="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-3 gap-2">
                {#each printer.items as item}
                  {@const Icon = getIcon(item.maintenance_type_icon)}
                  {@const typeInfo = types.find((t) => t.id === item.maintenance_type_id)}
                  {@const defaultInterval = typeInfo?.default_interval_hours || item.interval_hours}
                  {@const defaultIntervalType = typeInfo?.interval_type || 'hours'}
                  {@const intervalType = item.interval_type || 'hours'}
                  {@const isEditing = editingInterval === item.id}
                  <div class="flex items-center gap-2 p-2.5 bg-bambu-dark rounded-lg">
                    <Icon class="w-4 h-4 text-bambu-gray shrink-0" />
                    <span class="text-xs text-bambu-gray flex-1 truncate">{item.maintenance_type_name}</span>
                    {#if isEditing}
                      <div class="flex items-center gap-1">
                        {#if intervalTypeInput === 'days'}
                          <Calendar class="w-3.5 h-3.5 text-bambu-gray shrink-0" />
                        {:else}
                          <Timer class="w-3.5 h-3.5 text-bambu-gray shrink-0" />
                        {/if}
                        <select
                          value={intervalTypeInput}
                          onchange={(e) => (intervalTypeInput = e.currentTarget.value as 'hours' | 'days')}
                          class="px-1.5 py-1 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded text-white text-xs"
                        >
                          <option value="hours">{t('maintenance.printHours')}</option>
                          <option value="days">{t('maintenance.calendarDays')}</option>
                        </select>
                        <input
                          type="number"
                          value={intervalInput}
                          oninput={(e) => (intervalInput = e.currentTarget.value)}
                          onkeydown={(e) => {
                            if (e.key === 'Enter')
                              handleSaveInterval(item.id, defaultInterval, defaultIntervalType);
                            if (e.key === 'Escape') editingInterval = null;
                          }}
                          class="w-16 px-2 py-1 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded text-white text-xs"
                          min="1"
                        />
                        <Button
                          size="sm"
                          onclick={() => handleSaveInterval(item.id, defaultInterval, defaultIntervalType)}
                        >
                          OK
                        </Button>
                      </div>
                    {:else}
                      <button
                        onclick={() => {
                          if (!hasPermission('maintenance:update')) return;
                          editingInterval = item.id;
                          intervalInput = item.interval_hours.toString();
                          intervalTypeInput = intervalType;
                        }}
                        disabled={!hasPermission('maintenance:update')}
                        title={!hasPermission('maintenance:update')
                          ? t('maintenance.noPermissionEditIntervals')
                          : undefined}
                        class={`px-2 py-1 bg-bambu-dark-tertiary border border-bambu-dark-tertiary rounded text-xs font-medium text-white transition-colors flex items-center gap-1 ${hasPermission('maintenance:update') ? 'hover:bg-bambu-dark-secondary hover:border-bambu-green' : 'opacity-50 cursor-not-allowed'}`}
                      >
                        {#if intervalType === 'days'}
                          <Calendar class="w-3 h-3" />
                        {:else}
                          <Timer class="w-3 h-3" />
                        {/if}
                        {formatIntervalLabel(item.interval_hours, intervalType, t)}
                        <Edit3 class="w-3 h-3 text-bambu-gray" />
                      </button>
                    {/if}
                  </div>
                {/each}
              </div>
            </div>
          </div>
        {/each}
      </div>
    </div>
  {/if}
  {#if printerItems.length === 0}
    <div class="bg-bambu-dark-secondary rounded-xl border border-bambu-dark-tertiary card-shadow">
      <div class="p-6 text-center py-12">
        <Clock class="w-12 h-12 mx-auto mb-4 text-bambu-gray/30" />
        <p class="text-bambu-gray">{t('common.noPrinters')}</p>
        <p class="text-sm text-bambu-gray/70 mt-1">{t('maintenance.intervalOverridesDescription')}</p>
      </div>
    </div>
  {/if}
  {#if pendingSystemDelete}
    <ConfirmModal
      title={t('maintenance.deleteSystemTypeTitle')}
      message={t('maintenance.deleteSystemTypeMessage', { name: pendingSystemDelete.name })}
      confirmText={t('common.delete')}
      cancelText={t('common.cancel')}
      variant="danger"
      cancelVariant="primary"
      cardClassName="bg-red-950/70 border border-red-800/70"
      onConfirm={() => {
        if (pendingSystemDelete) onDeleteType(pendingSystemDelete.id);
        pendingSystemDelete = null;
      }}
      onCancel={() => (pendingSystemDelete = null)}
    />
  {/if}
</div>
