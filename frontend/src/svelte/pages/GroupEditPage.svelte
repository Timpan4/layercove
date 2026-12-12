<script lang="ts">
  import { onDestroy } from 'svelte';
  import { ArrowLeft, Save, Loader2, Search, Check, Minus, Shield, AlertTriangle } from '@lucide/svelte';
  import { api } from '../../api/client';
  import { type Permission, type PermissionCategory } from '../../api/client';
  import Button from '../Button.svelte';
  import Card from './settings/Card.svelte';
  import { t } from '../i18n';
  import { showToast } from '../toast.svelte';
  import { url, navigate } from '../router';
  import { queryClient, createQuery, createMutation as mutation } from './inventory/query.svelte';

  const group = $derived($url.pathname.split('/')[2]);
  const id = $derived(group === 'new' ? undefined : group);

  const isEditing = $derived(Boolean(id));

  let name = $state('');

  let description = $state('');

  let permissions = $state.raw<Permission[]>([]);

  let search = $state('');

  let initialized = $state(false);
  let active = true;
  onDestroy(() => { active = false; });

  const groupDataRequest = createQuery(() => ({
    queryKey: ['group', id],
    queryFn: () => api.getGroup(Number(id)),
    enabled: isEditing,
  }));
  const { data: groupData, isLoading: groupLoading } = $derived(groupDataRequest.current);

  const permissionsDataRequest = createQuery(() => ({
    queryKey: ['permissions'],
    queryFn: () => api.getPermissions(),
  }));
  const { data: permissionsData, isLoading: permissionsLoading } = $derived(permissionsDataRequest.current);

  $effect(() => {
    if (isEditing && groupData && !initialized) {
      name = groupData.name;
      description = groupData.description || '';
      permissions = groupData.permissions;
      initialized = true;
    }
  });

  const createMutation = mutation({
    mutationFn: (data: { name: string; description?: string; permissions: Permission[] }) =>
      api.createGroup(data),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['groups'] });
      queryClient.invalidateQueries({ queryKey: ['group'] });
      showToast($t('groups.toast.created'));
      if (active) navigate('/settings?tab=users');
    },
    onError: (error: Error) => {
      showToast(error.message, 'error');
    },
  });

  const updateMutation = mutation({
    mutationFn: (data: { name?: string; description?: string; permissions: Permission[] }) =>
      api.updateGroup(Number(id), data),
    onSuccess: (updatedGroup) => {
      queryClient.invalidateQueries({ queryKey: ['groups'] });
      // Prime the single-group detail cache with the PATCH response body so
      // reopening the editor within the 60s default staleTime shows the
      // newly-saved permissions instead of the stale pre-update snapshot
      // (#1083). setQueryData alone is enough — we intentionally do NOT also
      // invalidate ['group', id] because that would trigger an immediate
      // background refetch that could race with / overwrite this primed value
      // in test environments where the GET handler is a static mock; in
      // production the server's GET would match this payload anyway.
      if (updatedGroup) {
        queryClient.setQueryData(['group', id], updatedGroup);
      }
      showToast($t('groups.toast.updated'));
      if (active) navigate('/settings?tab=users');
    },
    onError: (error: Error) => {
      showToast(error.message, 'error');
    },
  });

  const isSaving = $derived(createMutation.isPending || updateMutation.isPending);

  const handleSave = () => {
    if (!permissionsData || (isEditing && (!groupData || !initialized)) || isSaving) return;
    if (!name.trim()) {
      showToast($t('groups.toast.enterGroupName'), 'error');
      return;
    }
    if (isEditing) {
      updateMutation.mutate({
        name: name !== groupData?.name ? name : undefined,
        description,
        permissions,
      });
    } else {
      createMutation.mutate({
        name,
        description: description || undefined,
        permissions,
      });
    }
  };

  const togglePermission = (perm: Permission) => {
    permissions = permissions.includes(perm) ? permissions.filter((p) => p !== perm) : [...permissions, perm];
  };

  const toggleCategoryPermissions = (category: PermissionCategory, checked: boolean) => {
    const categoryPerms = category.permissions.map((p) => p.value);
    permissions = (() => {
      const otherPerms = permissions.filter((p) => !categoryPerms.includes(p));
      return checked ? [...otherPerms, ...categoryPerms] : otherPerms;
    })();
  };

  const isCategoryFullySelected = (category: PermissionCategory) =>
    category.permissions.every((p) => permissions.includes(p.value));

  const isCategoryPartiallySelected = (category: PermissionCategory) => {
    const count = category.permissions.filter((p) => permissions.includes(p.value)).length;
    return count > 0 && count < category.permissions.length;
  };

  const selectAll = () => {
    if (permissionsData) {
      permissions = permissionsData.all_permissions;
    }
  };

  const clearAll = () => {
    permissions = [];
  };

  const searchLower = $derived(search.toLowerCase());

  const filteredCategories = $derived.by(() => {
    if (!permissionsData) return [];
    if (!searchLower) return permissionsData.categories;
    return permissionsData.categories
      .map((cat) => ({
        ...cat,
        permissions: cat.permissions.filter((p) => p.label.toLowerCase().includes(searchLower)),
      }))
      .filter((cat) => cat.permissions.length > 0);
  });

  const totalPermissions = $derived(permissionsData?.all_permissions.length ?? 0);
</script>

{#if (isEditing && !groupData && groupDataRequest.current.isError) || (!permissionsData && permissionsDataRequest.current.isError)}
  <p role="alert">{groupDataRequest.current.error?.message ?? permissionsDataRequest.current.error?.message}</p>
  <Button onclick={() => {
    if (isEditing && !groupData) void groupDataRequest.current.refetch();
    if (!permissionsData) void permissionsDataRequest.current.refetch();
  }}>{$t('common.retry')}</Button>
{:else if groupLoading || permissionsLoading}
  <div class="flex items-center justify-center py-16">
    <Loader2 class="w-8 h-8 text-bambu-green animate-spin" />
  </div>
{:else}
  <div class="space-y-6 max-w-5xl mx-auto">
    <!-- Header -->
    <div class="flex items-center gap-3">
      <button
        aria-label={$t('common.back')}
        onclick={() => navigate('/settings?tab=users')}
        class="p-2 rounded-lg hover:bg-bambu-dark-tertiary text-bambu-gray hover:text-white transition-colors"
      >
        <ArrowLeft class="w-5 h-5" />
      </button>
      <h1 class="text-xl font-bold text-white">
        {isEditing ? $t('groups.editor.title') : $t('groups.editor.createTitle')}
      </h1>
    </div>

    <!-- System group warning -->
    {#if isEditing && groupData?.is_system}<div
        class="flex items-center gap-3 px-4 py-3 rounded-lg bg-yellow-50 dark:bg-yellow-500/10 border border-yellow-300 dark:border-yellow-500/20 text-yellow-700 dark:text-yellow-400 text-sm"
      >
        <AlertTriangle class="w-4 h-4 shrink-0" />
        {$t('groups.form.systemGroupWarning')}
      </div>{/if}

    <!-- Name + Description -->
    <div class="grid grid-cols-1 md:grid-cols-2 gap-4">
      <div>
        <label for="group-name" class="block text-sm font-medium text-white mb-2">
          {$t('groups.form.groupName')}
        </label>
        <input
          id="group-name"
          type="text"
          value={name}
          oninput={(e) => (name = e.currentTarget.value)}
          disabled={isEditing && groupData?.is_system}
          class="w-full px-4 py-3 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg text-white placeholder-bambu-gray focus:outline-none focus:ring-2 focus:ring-bambu-green/50 focus:border-bambu-green transition-colors disabled:opacity-50"
          placeholder={$t('groups.form.groupNamePlaceholder')}
        />
      </div>
      <div>
        <label for="group-description" class="block text-sm font-medium text-white mb-2">
          {$t('groups.form.description')}
        </label>
        <input
          id="group-description"
          type="text"
          value={description}
          oninput={(e) => (description = e.currentTarget.value)}
          class="w-full px-4 py-3 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg text-white placeholder-bambu-gray focus:outline-none focus:ring-2 focus:ring-bambu-green/50 focus:border-bambu-green transition-colors"
          placeholder={$t('groups.form.descriptionPlaceholder')}
        />
      </div>
    </div>

    <!-- Toolbar -->
    <div class="flex items-center justify-between flex-wrap gap-3">
      <div class="flex items-center gap-3">
        <span class="text-sm text-bambu-gray">
          {$t('groups.editor.permissionsSelected', { count: permissions.length })} / {totalPermissions}
        </span>
        <Button size="sm" variant="ghost" onclick={selectAll}>
          {$t('groups.editor.selectAll')}
        </Button>
        <Button size="sm" variant="ghost" onclick={clearAll}>
          {$t('groups.editor.clearAll')}
        </Button>
      </div>
      <div class="relative">
        <Search class="w-4 h-4 absolute left-3 top-1/2 -translate-y-1/2 text-bambu-gray" />
        <input
          type="text"
          value={search}
          oninput={(e) => (search = e.currentTarget.value)}
          aria-label={$t('groups.editor.search')}
          placeholder={$t('groups.editor.search')}
          class="pl-9 pr-4 py-2 text-sm bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg text-white placeholder-bambu-gray focus:outline-none focus:ring-2 focus:ring-bambu-green/50 focus:border-bambu-green transition-colors w-64"
        />
      </div>
    </div>

    <!-- Permission grid -->
    {#if filteredCategories.length === 0}<div class="text-center py-12 text-bambu-gray">
        {$t('groups.editor.noResults')}
      </div>{:else}<div class="grid grid-cols-1 md:grid-cols-2 gap-4">
        {#each filteredCategories as category}
          {@const fullCategory = permissionsData!.categories.find((c) => c.name === category.name)!}
          {@const selectedCount = fullCategory.permissions.filter((p) =>
            permissions.includes(p.value),
          ).length}
          {@const totalCount = fullCategory.permissions.length}
          {@const fullySelected = isCategoryFullySelected(fullCategory)}
          {@const partiallySelected = isCategoryPartiallySelected(fullCategory)}
          <Card>
            <div
              class="sticky top-0 z-10 flex items-center justify-between px-4 py-3 bg-bambu-dark-secondary border-b border-bambu-dark-tertiary rounded-t-xl"
            >
              <div class="flex items-center gap-3">
                <button
                  type="button"
                  role="checkbox"
                  aria-label={category.name}
                  aria-checked={fullySelected ? true : partiallySelected ? 'mixed' : false}
                  onclick={() => toggleCategoryPermissions(fullCategory, !fullySelected)}
                  class={`w-5 h-5 rounded border flex items-center justify-center transition-colors shrink-0 ${
                    fullySelected
                      ? 'bg-bambu-green border-bambu-green'
                      : partiallySelected
                        ? 'bg-bambu-green/50 border-bambu-green'
                        : 'border-bambu-gray hover:border-white'
                  }`}
                >
                  {#if fullySelected}<Check class="w-3 h-3 text-white" />{/if}
                  {#if partiallySelected && !fullySelected}<Minus class="w-3 h-3 text-white" />{/if}
                </button>
                <Shield class="w-4 h-4 text-bambu-gray shrink-0" />
                <span class="text-white font-medium text-sm">{category.name}</span>
              </div>
              <span class="text-xs text-bambu-gray tabular-nums">
                {selectedCount}/{totalCount}
              </span>
            </div>
            <div class="p-3 space-y-1">
              {#each category.permissions as perm (perm.value)}
                <label
                  class="flex items-center gap-3 px-2 py-1.5 rounded hover:bg-bambu-dark-secondary cursor-pointer"
                >
                  <input
                    type="checkbox"
                    checked={permissions.includes(perm.value)}
                    onchange={() => togglePermission(perm.value)}
                    class="w-4 h-4 shrink-0 rounded border-bambu-gray text-bambu-green focus:ring-bambu-green focus:ring-offset-0 bg-bambu-dark-secondary"
                  />
                  <span class="flex flex-col">
                    <span class="text-sm text-bambu-gray">{perm.label}</span>
                    {#if perm.value === 'websocket:connect'}<span class="text-xs text-bambu-gray/60">
                        {$t('groups.editor.websocketHint')}
                      </span>{/if}
                  </span>
                </label>
              {/each}
            </div>
          </Card>
        {/each}
      </div>{/if}

    <!-- Spacer for fixed bottom bar -->
    <div class="h-16"></div>

    <!-- Fixed bottom bar -->
    <div
      class="fixed bottom-0 left-0 right-0 z-20 px-6 py-3 bg-bambu-dark-secondary border-t border-bambu-dark-tertiary flex items-center justify-center gap-3"
    >
      <Button variant="secondary" onclick={() => navigate('/settings?tab=users')}>
        {$t('common.cancel')}
      </Button>
      <Button onclick={handleSave} disabled={isSaving || !name.trim()}>
        {#if isSaving}
          <Loader2 class="w-4 h-4 animate-spin" />
          {$t('common.saving')}
        {:else}
          <Save class="w-4 h-4" />
          {$t('common.save')}
        {/if}
      </Button>
    </div>
  </div>
{/if}
