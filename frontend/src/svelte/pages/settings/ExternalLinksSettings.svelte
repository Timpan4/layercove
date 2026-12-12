<script lang="ts">
  import {
    Eye,
    EyeOff,
    Link2,
    Plus,
    Pencil,
    Trash2,
    GripVertical,
    Loader2,
    ExternalLink as ExternalLinkIcon,
    RotateCcw,
  } from '@lucide/svelte';
  import { api } from '../../../api/client';
  import { type ExternalLink } from '../../../api/client';
  import { defaultNavItems } from './navigation';
  import {
    getHiddenSidebarSystemItemIds,
    getSidebarOrder,
    saveHiddenSidebarSystemItemIds,
    saveSidebarOrder,
  } from '../../../utils/sidebarLayout';
  import { getIconByName } from './icons';
  import Card from './Card.svelte';
  import CardContent from './CardContent.svelte';
  import CardHeader from './CardHeader.svelte';
  import Button from '../../Button.svelte';
  import Toggle from './Toggle.svelte';
  import AddExternalLinkModal from './AddExternalLinkModal.svelte';
  import ConfirmModal from './ConfirmModal.svelte';
  import { t } from '../../i18n';
  import { showToast } from '../../toast.svelte';
  import { auth, hasPermission } from '../../auth.svelte';
  import { queryClient, createQuery, createMutation as mutation } from '../inventory/query.svelte';

  type SidebarLayoutItem =
    | { type: 'system'; id: string; navItem: (typeof defaultNavItems)[number] }
    | { type: 'external'; id: string; link: ExternalLink };

  const authEnabled = $derived(auth.authEnabled);

  let showAddModal = $state(false);

  let editingLink = $state.raw<ExternalLink | null>(null);

  let deletingLink = $state.raw<ExternalLink | null>(null);

  let draggedId = $state.raw<string | null>(null);

  let dragOverId = $state.raw<string | null>(null);

  let hiddenSystemItemIds = $state.raw<string[]>(getHiddenSidebarSystemItemIds());

  let sidebarOrder = $state.raw<string[]>((() => getSidebarOrder(defaultNavItems.map((i) => i.id)))());

  const linksRequest = createQuery(() => ({
    queryKey: ['external-links'],
    queryFn: api.getExternalLinks,
  }));
  const { data: links, isLoading } = $derived(linksRequest.current);

  const deleteMutation = mutation({
    mutationFn: (id: number) => api.deleteExternalLink(id),
    onSuccess: (_, id) => {
      queryClient.removeQueries({ queryKey: ['external-link', String(id)] });
      queryClient.invalidateQueries({ queryKey: ['external-links'] });
      deletingLink = null;
    },
    onError: (cause) => showToast(cause.message, 'error'),
  });

  const settingsRequest = createQuery(() => ({
    queryKey: ['settings'],
    queryFn: api.getSettings,
    enabled: authEnabled && hasPermission('settings:update'),
  }));
  const { data: settings } = $derived(settingsRequest.current);

  const updateDefaultSidebarMutation = mutation({
    mutationFn: (defaultSidebarOrder: string) =>
      api.updateSettings({ default_sidebar_order: defaultSidebarOrder }),
    onSuccess: (_data, defaultSidebarOrder) => {
      queryClient.invalidateQueries({ queryKey: ['settings'] });
      queryClient.invalidateQueries({ queryKey: ['default-sidebar-order'] });
      showToast(
        defaultSidebarOrder ? $t('settings.sidebarDefaultSet') : $t('settings.sidebarDefaultCleared'),
        'success',
      );
    },
    onError: () => {
      showToast($t('settings.sidebarDefaultFailed'), 'error');
    },
  });

  const layoutItems = $derived.by<SidebarLayoutItem[]>(() => {
    const navItemsMap = new Map(defaultNavItems.map((item) => [item.id, item]));
    const externalLinksMap = new Map((links || []).map((link) => [`ext-${link.id}`, link]));
    const result: SidebarLayoutItem[] = [];
    const seen = new Set<string>();

    const addItem = (id: string) => {
      if (seen.has(id)) return;

      const navItem = navItemsMap.get(id);
      if (navItem) {
        result.push({ type: 'system', id, navItem });
        seen.add(id);
        return;
      }

      const link = externalLinksMap.get(id);
      if (link) {
        result.push({ type: 'external', id, link });
        seen.add(id);
      }
    };

    sidebarOrder.forEach(addItem);
    defaultNavItems.forEach((item) => addItem(item.id));
    (links || []).forEach((link) => addItem(`ext-${link.id}`));

    return result;
  });

  const persistSidebarOrder = (order: string[]) => {
    sidebarOrder = order;
    saveSidebarOrder(order);
  };

  const handleDragStart = (e: DragEvent, id: string) => {
    draggedId = id;
    if (!e.dataTransfer) return;
    e.dataTransfer.effectAllowed = 'move';
    e.dataTransfer.setData('text/plain', id);
  };

  const handleDragOver = (e: DragEvent, id: string) => {
    e.preventDefault();
    if (e.dataTransfer) e.dataTransfer.dropEffect = 'move';
    dragOverId = id;
  };

  const handleDrop = (e: DragEvent, targetId: string) => {
    e.preventDefault();
    if (draggedId === null || draggedId === targetId) {
      draggedId = null;
      dragOverId = null;
      return;
    }

    const currentOrder = layoutItems.map((item) => item.id);
    const draggedIndex = currentOrder.indexOf(draggedId);
    const targetIndex = currentOrder.indexOf(targetId);

    if (draggedIndex === -1 || targetIndex === -1) {
      draggedId = null;
      dragOverId = null;
      return;
    }

    currentOrder.splice(draggedIndex, 1);
    currentOrder.splice(targetIndex, 0, draggedId);
    persistSidebarOrder(currentOrder);

    draggedId = null;
    dragOverId = null;
  };

  const handleDragEnd = () => {
    draggedId = null;
    dragOverId = null;
  };

  const handleDelete = (link: ExternalLink) => {
    deletingLink = link;
  };

  const confirmDelete = () => {
    if (deletingLink) {
      deleteMutation.mutate(deletingLink.id);
    }
  };

  const resetSidebarLayout = () => {
    const resetOrder = [
      ...defaultNavItems.map((item) => item.id),
      ...(links || []).map((link) => `ext-${link.id}`),
    ];

    hiddenSystemItemIds = [];
    sidebarOrder = resetOrder;
    saveHiddenSidebarSystemItemIds([]);
    saveSidebarOrder(resetOrder);
  };

  const handleToggleDefaultSidebarOrder = (enabled: boolean) => {
    const currentOrder = layoutItems.map((item) => item.id);
    updateDefaultSidebarMutation.mutate(
      enabled
        ? JSON.stringify({
            order: currentOrder,
            hiddenSystemItemIds,
          })
        : '',
    );
  };

  const toggleSystemItemVisibility = (id: string) => {
    if (id === 'settings') return;

    const isHidden = hiddenSystemItemIds.includes(id);
    const nextIds = isHidden
      ? hiddenSystemItemIds.filter((hiddenId) => hiddenId !== id)
      : [...hiddenSystemItemIds, id];

    hiddenSystemItemIds = nextIds;
    saveHiddenSidebarSystemItemIds(nextIds);
  };

  const canSetDefaultSidebarOrder = $derived(authEnabled && hasPermission('settings:update'));

  const isDefaultSidebarEnabled = $derived(!!settings?.default_sidebar_order);
</script>

<Card id="card-sidebar-links">
  <CardHeader>
    <div class="flex flex-wrap items-center justify-between gap-y-2 gap-x-3">
      <div class="flex items-center gap-2">
        <Link2 class="w-5 h-5 text-bambu-green" />
        <h2 class="text-lg font-semibold text-white">{$t('externalLinks.sidebarLayout')}</h2>
      </div>
      <div class="flex flex-wrap items-center gap-2">
        {#if canSetDefaultSidebarOrder}<label class="flex items-center gap-2 text-sm text-bambu-gray">
            <span>{$t('settings.setDefault')}</span>
            <Toggle
              ariaLabel={$t('settings.setDefault')}
              checked={isDefaultSidebarEnabled}
              onChange={handleToggleDefaultSidebarOrder}
              disabled={updateDefaultSidebarMutation.isPending}
            />
          </label>{/if}
        <Button variant="secondary" size="sm" onclick={resetSidebarLayout} class="whitespace-nowrap">
          <RotateCcw class="w-4 h-4" />
          {$t('settings.reset')}
        </Button>
        {#if !authEnabled || hasPermission('external_links:create')}<Button size="sm" onclick={() => (showAddModal = true)} class="whitespace-nowrap">
          <Plus class="w-4 h-4" />
          Add Link
        </Button>{/if}
      </div>
    </div>
  </CardHeader>
  <CardContent>
    <p class="text-sm text-bambu-gray mb-4">
      {$t('externalLinks.sidebarLayoutDescription')}
    </p>

    {#if isLoading}<div class="flex justify-center py-8">
        <Loader2 class="w-6 h-6 text-bambu-green animate-spin" />
      </div>{:else}<div class="space-y-2">
        {#each layoutItems as item (item.id)}
          {@const isHidden = item.type === 'system' && hiddenSystemItemIds.includes(item.id)}
          {@const isSettings = item.id === 'settings'}
          {#if item.type === 'system'}{@const Icon = item.navItem.icon}
            <div
              role="group"
              draggable
              ondragstart={(e) => handleDragStart(e, item.id)}
              ondragover={(e) => handleDragOver(e, item.id)}
              ondragleave={() => (dragOverId = null)}
              ondrop={(e) => handleDrop(e, item.id)}
              ondragend={handleDragEnd}
              class={`relative flex items-center gap-3 p-3 rounded-lg bg-bambu-dark border border-bambu-dark-tertiary transition-colors ${
                draggedId === item.id ? 'opacity-50' : isHidden ? 'opacity-60' : ''
              } ${
                dragOverId === item.id && draggedId !== item.id
                  ? 'before:absolute before:left-3 before:right-3 before:top-0 before:h-0.5 before:bg-bambu-green'
                  : ''
              }`}
            >
              <GripVertical class="w-6 h-6 md:w-4 md:h-4 text-bambu-gray cursor-grab flex-shrink-0" />
              <div class="p-2 rounded-lg bg-bambu-dark-tertiary text-bambu-gray">
                <Icon class="w-4 h-4" />
              </div>
              <div class="flex-1 min-w-0">
                <span class="text-white font-medium truncate block">{$t(item.navItem.labelKey)}</span>
                <span class="text-sm text-bambu-gray truncate block">
                  {isSettings
                    ? $t('externalLinks.requiredInSidebar')
                    : isHidden
                      ? $t('externalLinks.hiddenFromSidebar')
                      : $t('externalLinks.visibleInSidebar')}
                </span>
              </div>
              <button
                onclick={() => toggleSystemItemVisibility(item.id)}
                disabled={isSettings}
                class="p-2 rounded-lg hover:bg-bambu-dark-tertiary text-bambu-gray hover:text-white transition-colors flex-shrink-0 disabled:opacity-40 disabled:cursor-not-allowed disabled:hover:bg-transparent disabled:hover:text-bambu-gray"
                title={isSettings
                  ? $t('externalLinks.settingsCannotBeHidden')
                  : isHidden
                    ? $t('externalLinks.showPage')
                    : $t('externalLinks.hidePage')}
                aria-label={isSettings
                  ? $t('externalLinks.settingsCannotBeHidden')
                  : isHidden
                    ? $t('externalLinks.showPage')
                    : $t('externalLinks.hidePage')}
              >
                {#if isHidden}<EyeOff class="w-4 h-4" />{:else}<Eye class="w-4 h-4" />{/if}
              </button>
            </div>
          {:else}
            {@const link = item.link}
            {@const Icon = getIconByName(link.icon)}
            <div
              role="group"
              draggable
              ondragstart={(e) => handleDragStart(e, item.id)}
              ondragover={(e) => handleDragOver(e, item.id)}
              ondragleave={() => (dragOverId = null)}
              ondrop={(e) => handleDrop(e, item.id)}
              ondragend={handleDragEnd}
              class={`relative flex items-center gap-3 p-3 rounded-lg bg-bambu-dark border border-bambu-dark-tertiary transition-colors ${
                draggedId === item.id ? 'opacity-50' : ''
              } ${
                dragOverId === item.id && draggedId !== item.id
                  ? 'before:absolute before:left-3 before:right-3 before:top-0 before:h-0.5 before:bg-bambu-green'
                  : ''
              }`}
            >
              <GripVertical class="w-6 h-6 md:w-4 md:h-4 text-bambu-gray cursor-grab flex-shrink-0" />
              <div class="p-2 rounded-lg bg-bambu-dark-tertiary text-bambu-gray">
                {#if link.custom_icon}<img
                    src={api.getExternalLinkIconUrl(link.id)}
                    alt=""
                    class="w-4 h-4"
                  />{:else}<Icon class="w-4 h-4" />{/if}
              </div>
              <div class="flex-1 min-w-0">
                <div class="flex items-center gap-2">
                  <span class="text-white font-medium truncate">{link.name}</span>
                  <ExternalLinkIcon class="w-3 h-3 text-bambu-gray flex-shrink-0" />
                </div>
                <span class="text-sm text-bambu-gray truncate block">{link.url}</span>
              </div>
              <div class="flex items-center gap-1 flex-shrink-0">
                {#if !authEnabled || hasPermission('external_links:update')}
                <button
                  onclick={() => (editingLink = link)}
                  class="p-2 rounded-lg hover:bg-bambu-dark-tertiary text-bambu-gray hover:text-white transition-colors"
                  title={$t('common.edit')}
                >
                  <Pencil class="w-4 h-4" />
                </button>
                {/if}
                {#if !authEnabled || hasPermission('external_links:delete')}
                <button
                  onclick={() => handleDelete(link)}
                  disabled={deleteMutation.isPending}
                  class="p-2 rounded-lg hover:bg-red-100 dark:hover:bg-red-500/20 text-bambu-gray hover:text-red-900 dark:hover:text-red-400 transition-colors disabled:opacity-50"
                  title={$t('externalLinks.deleteLink')}
                >
                  <Trash2 class="w-4 h-4" />
                </button>
                {/if}
              </div>
            </div>
          {/if}
        {/each}
      </div>{/if}
  </CardContent>
</Card>

{#if showAddModal || editingLink}<AddExternalLinkModal
    link={editingLink}
    onClose={() => {
      showAddModal = false;
      editingLink = null;
    }}
  />{/if}

{#if deletingLink}<ConfirmModal
    title="Delete Link"
    message={`Are you sure you want to delete "${deletingLink.name}"? This action cannot be undone.`}
    confirmText="Delete"
    cancelText="Cancel"
    variant="danger"
    isLoading={deleteMutation.isPending}
    onConfirm={confirmDelete}
    onCancel={() => (deletingLink = null)}
  />{/if}
