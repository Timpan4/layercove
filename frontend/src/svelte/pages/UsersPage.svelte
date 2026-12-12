<script lang="ts">
  import {
    X,
    Plus,
    Edit2,
    Trash2,
    Save,
    Loader2,
    Users as UsersIcon,
    Shield,
    ArrowLeft,
    RotateCcw,
  } from '@lucide/svelte';
  import { api } from '../../api/client';
  import { type UserCreate, type UserUpdate, type UserResponse } from '../../api/client';
  import Button from '../Button.svelte';
  import Card from './settings/Card.svelte';
  import CardContent from './settings/CardContent.svelte';
  import CardHeader from './settings/CardHeader.svelte';
  import ConfirmModal from './settings/ConfirmModal.svelte';
  import CreateUserAdvancedAuthModal from './settings/CreateUserAdvancedAuthModal.svelte';
  import LdapUserPicker from './settings/LdapUserPicker.svelte';
  import { t } from '../i18n';
  import { showToast } from '../toast.svelte';
  import { navigate } from '../router';
  import { auth, hasPermission } from '../auth.svelte';
  import { queryClient, createQuery, createMutation as mutation } from './inventory/query.svelte';

  interface FormData extends UserCreate {
    group_ids: number[];
    confirmPassword: string;
    email?: string;
  }

  const currentUser = $derived(auth.user);

  let showCreateModal = $state(false);

  // Basic-mode (non-advanced-auth) modal: track which tab is active so the
  // LDAP picker can replace the local form when LDAP is enabled.
  let basicCreateTab = $state.raw<'local' | 'ldap'>('local');

  let showEditModal = $state(false);

  let editingUserId = $state.raw<number | null>(null);

  let deleteUserId = $state.raw<number | null>(null);

  let formData = $state.raw<FormData>({
    username: '',
    password: '',
    email: '',
    confirmPassword: '',
    role: 'user',
    group_ids: [],
  });

  // Check if advanced auth is enabled
  const advancedAuthStatusRequest = createQuery(() => ({
    queryKey: ['advancedAuthStatus'],
    queryFn: () => api.getAdvancedAuthStatus(),
  }));
  const { data: advancedAuthStatus = { advanced_auth_enabled: false, smtp_configured: false } } = $derived(
    advancedAuthStatusRequest.current,
  );

  // LDAP status — drives whether the LDAP tab is rendered in the create modal.
  const ldapStatusRequest = createQuery(() => ({
    queryKey: ['ldapStatus'],
    queryFn: () => api.getLDAPStatus(),
  }));
  const { data: ldapStatus = { ldap_enabled: false, ldap_configured: false } } = $derived(
    ldapStatusRequest.current,
  );

  // Close modal on Escape key
  $effect(() => {
    if (!showCreateModal && !showEditModal) return;
    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        if (showCreateModal) {
          showCreateModal = false;
          basicCreateTab = 'local';
          formData = {
            username: '',
            password: '',
            email: '',
            confirmPassword: '',
            role: 'user',
            group_ids: [],
          };
        }
        if (showEditModal) {
          showEditModal = false;
          editingUserId = null;
          formData = {
            username: '',
            password: '',
            email: '',
            confirmPassword: '',
            role: 'user',
            group_ids: [],
          };
        }
      }
    };
    window.addEventListener('keydown', handleKeyDown);
    return () => window.removeEventListener('keydown', handleKeyDown);
  });

  const usersRequest = createQuery(() => ({
    queryKey: ['users'],
    queryFn: () => api.getUsers(),
    enabled: hasPermission('users:read'),
  }));
  const { data: users = [], isLoading } = $derived(usersRequest.current);

  const groupsRequest = createQuery(() => ({
    queryKey: ['groups'],
    queryFn: () => api.getGroups(),
    enabled: hasPermission('groups:read'),
  }));
  const { data: groups = [] } = $derived(groupsRequest.current);

  const createMutation = mutation({
    mutationFn: (data: UserCreate) => api.createUser(data),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['users'] });
      queryClient.invalidateQueries({ queryKey: ['groups'] });
      showCreateModal = false;
      formData = { username: '', password: '', email: '', confirmPassword: '', role: 'user', group_ids: [] };
      showToast($t('users.toast.created'));
    },
    onError: (error: Error) => {
      showToast(error.message, 'error');
    },
  });

  const updateMutation = mutation({
    mutationFn: ({ id, data }: { id: number; data: UserUpdate }) => api.updateUser(id, data),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['users'] });
      queryClient.invalidateQueries({ queryKey: ['groups'] });
      showEditModal = false;
      editingUserId = null;
      formData = { username: '', password: '', email: '', confirmPassword: '', role: 'user', group_ids: [] };
      showToast($t('users.toast.updated'));
    },
    onError: (error: Error) => {
      showToast(error.message, 'error');
    },
  });

  const deleteMutation = mutation({
    mutationFn: (id: number) => api.deleteUser(id),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['users'] });
      showToast($t('users.toast.deleted'));
    },
    onError: (error: Error) => {
      showToast(error.message, 'error');
    },
  });

  const resetPasswordMutation = mutation({
    mutationFn: (userId: number) => api.resetUserPassword({ user_id: userId }),
    onSuccess: (data) => {
      showToast(data.message, 'success');
    },
    onError: (error: Error) => {
      showToast(error.message, 'error');
    },
  });

  // Validation for create user button
  const isCreateButtonDisabled = $derived.by(() => {
    if (createMutation.isPending || !formData.username) {
      return true;
    }
    if (advancedAuthStatus?.advanced_auth_enabled) {
      // When advanced auth is enabled, require email (password is auto-generated)
      return !formData.email;
    }
    // When advanced auth is disabled, require valid password
    return (
      !formData.password || formData.password !== formData.confirmPassword || formData.password.length < 6
    );
  });

  const handleCreate = () => {
    // Use the status from the query hook
    const advancedAuthEnabled = advancedAuthStatus?.advanced_auth_enabled || false;

    if (!formData.username) {
      const errorMsg = $t('users.toast.fillRequired');
      showToast(errorMsg, 'error');
      if (advancedAuthEnabled) {
        console.error('[Advanced Auth] Create user failed: Username is required');
      }
      return;
    }

    // Email is required when advanced auth is enabled
    if (advancedAuthEnabled && !formData.email) {
      const errorMsg = 'Email is required when advanced authentication is enabled';
      showToast(errorMsg, 'error');
      console.error(
        '[Advanced Auth] Create user failed: Email is required when advanced authentication is enabled',
      );
      return;
    }

    // Password validation only when advanced auth is disabled
    if (!advancedAuthEnabled) {
      if (!formData.password) {
        showToast($t('users.toast.fillRequired'), 'error');
        return;
      }
      if (formData.password !== formData.confirmPassword) {
        showToast($t('users.toast.passwordsDoNotMatch'), 'error');
        return;
      }
      if (formData.password.length < 6) {
        showToast($t('users.toast.passwordTooShort'), 'error');
        return;
      }
    }

    createMutation.mutate({
      username: formData.username,
      password: advancedAuthEnabled ? undefined : formData.password,
      email: formData.email || undefined,
      role: formData.role,
      group_ids: formData.group_ids.length > 0 ? formData.group_ids : undefined,
    });
  };

  const handleUpdate = (id: number) => {
    // Validate password confirmation if a new password is being set
    if (formData.password) {
      if (formData.password !== formData.confirmPassword) {
        showToast($t('users.toast.passwordsDoNotMatch'), 'error');
        return;
      }
      if (formData.password.length < 6) {
        showToast($t('users.toast.passwordTooShort'), 'error');
        return;
      }
    }
    const updateData: UserUpdate = {
      username: formData.username || undefined,
      password: formData.password || undefined,
      email: formData.email || undefined,
      role: formData.role,
      group_ids: formData.group_ids,
    };
    // Remove password if empty
    if (!updateData.password) {
      delete updateData.password;
    }
    if (!formData.email && users.find((user) => user.id === id)?.email) {
      updateData.email = null;
    }
    updateMutation.mutate({ id, data: updateData });
  };

  const handleDelete = (id: number) => {
    deleteUserId = id;
  };

  const startEdit = (user: UserResponse) => {
    editingUserId = user.id;
    formData = {
      username: user.username,
      password: '',
      email: user.email || '',
      confirmPassword: '',
      role: user.role,
      group_ids: user.groups?.map((g) => g.id) || [],
    };
    showEditModal = true;
  };

  const closeEditModal = () => {
    showEditModal = false;
    editingUserId = null;
    formData = { username: '', password: '', email: '', confirmPassword: '', role: 'user', group_ids: [] };
  };

  const toggleGroup = (groupId: number) => {
    formData = {
      ...formData,
      group_ids: formData.group_ids.includes(groupId)
        ? formData.group_ids.filter((id) => id !== groupId)
        : [...formData.group_ids, groupId],
    };
  };
</script>

{#if !hasPermission('users:read')}
  <div class="p-6">
    <Card>
      <CardContent className="py-6">
        <div class="flex items-center gap-3 text-red-700 dark:text-red-400">
          <Shield class="w-5 h-5" />
          <p class="text-white">{$t('users.noPermission')}</p>
        </div>
      </CardContent>
    </Card>
  </div>
{:else}
  <div class="p-6">
    <div class="flex justify-between items-center mb-6">
      <div class="flex items-center gap-4">
        <button
          onclick={() => navigate('/settings?tab=users')}
          class="p-2 rounded-lg bg-bambu-dark-secondary hover:bg-bambu-dark-tertiary text-bambu-gray hover:text-white transition-colors"
          title={$t('users.backToSettings')}
        >
          <ArrowLeft class="w-5 h-5" />
        </button>
        <div>
          <h1 class="text-2xl font-bold text-white flex items-center gap-2">
            <UsersIcon class="w-6 h-6 text-bambu-green" />
            {$t('users.title')}
          </h1>
          <p class="text-sm text-bambu-gray mt-1">
            {$t('users.subtitle')}
          </p>
        </div>
      </div>
{#if auth.isAdmin && hasPermission('users:create')}
      <Button
        onclick={() => {
          showCreateModal = true;
          formData = {
            username: '',
            password: '',
            email: '',
            confirmPassword: '',
            role: 'user',
            group_ids: [],
          };
        }}
      >
        <Plus class="w-4 h-4" />
        {$t('users.createUser')}
      </Button>
{/if}
    </div>

    {#if isLoading}<div class="flex items-center justify-center py-12">
        <Loader2 class="w-8 h-8 text-bambu-green animate-spin" />
      </div>{:else}<Card>
        <div class="overflow-x-auto">
          <table class="min-w-full divide-y divide-bambu-dark-tertiary">
            <thead>
              <tr>
                <th class="px-6 py-3 text-left text-xs font-medium text-bambu-gray uppercase tracking-wider">
                  {$t('users.table.username')}
                </th>
                <th class="px-6 py-3 text-left text-xs font-medium text-bambu-gray uppercase tracking-wider">
                  {$t('users.table.groups')}
                </th>
                <th class="px-6 py-3 text-left text-xs font-medium text-bambu-gray uppercase tracking-wider">
                  {$t('users.table.status')}
                </th>
                <th class="px-6 py-3 text-left text-xs font-medium text-bambu-gray uppercase tracking-wider">
                  {$t('users.table.actions')}
                </th>
              </tr>
            </thead>
            <tbody class="divide-y divide-bambu-dark-tertiary">
              {#each users as user (user.id)}
                <tr class="hover:bg-bambu-dark-tertiary/50 transition-colors">
                  <td class="px-6 py-4 whitespace-nowrap text-sm font-medium text-white">
                    {user.username}
                  </td>
                  <td class="px-6 py-4 text-sm">
                    <div class="flex flex-wrap gap-1">
                      {#if user.is_admin}<span
                          class="px-2 py-0.5 rounded-full text-xs font-medium bg-purple-100 dark:bg-purple-500/20 text-purple-700 dark:text-purple-300"
                        >
                          {$t('users.admin')}
                        </span>{/if}
                      {#each user.groups ?? [] as group (group.id)}
                        <span
                          class={`px-2 py-0.5 rounded-full text-xs font-medium ${
                            group.name === 'Administrators'
                              ? 'bg-purple-100 dark:bg-purple-500/20 text-purple-700 dark:text-purple-300'
                              : group.name === 'Operators'
                                ? 'bg-blue-100 dark:bg-blue-500/20 text-blue-700 dark:text-blue-300'
                                : group.name === 'Viewers'
                                  ? 'bg-green-100 dark:bg-green-500/20 text-green-700 dark:text-green-300'
                                  : 'bg-gray-500/20 text-gray-300'
                          }`}
                        >
                          {group.name}
                        </span>
                      {/each}
                      {#if (!user.groups || user.groups.length === 0) && !user.is_admin}<span
                          class="text-bambu-gray"
                        >
                          {$t('users.noGroups')}
                        </span>{/if}
                    </div>
                  </td>
                  <td class="px-6 py-4 whitespace-nowrap text-sm">
                    <span
                      class={`px-3 py-1 rounded-full text-xs font-medium ${
                        user.is_active
                          ? 'bg-bambu-green/20 text-bambu-green'
                          : 'bg-red-100 dark:bg-red-500/20 text-red-700 dark:text-red-400'
                      }`}
                    >
                      {user.is_active ? $t('users.active') : $t('users.inactive')}
                    </span>
                  </td>
                  <td class="px-6 py-4 whitespace-nowrap text-sm font-medium">
                    <div class="flex items-center gap-2">
{#if auth.isAdmin && hasPermission('users:update')}
                      <Button size="sm" variant="ghost" onclick={() => startEdit(user)}>
                        <Edit2 class="w-4 h-4" />
                        {$t('users.edit')}
                      </Button>
{/if}
                      {#if auth.isAdmin && hasPermission('users:delete') && user.id !== currentUser?.id}<Button
                          size="sm"
                          variant="ghost"
                          onclick={() => handleDelete(user.id)}
                        >
                          <Trash2 class="w-4 h-4" />
                          {$t('users.delete')}
                        </Button>{/if}
                      {#if auth.isAdmin && advancedAuthStatus?.advanced_auth_enabled && user.email && user.auth_source === 'local' && user.id !== currentUser?.id}<Button
                          size="sm"
                          variant="ghost"
                          onclick={() => resetPasswordMutation.mutate(user.id)}
                          disabled={resetPasswordMutation.isPending}
                        >
                          <RotateCcw class="w-4 h-4" />
                          {$t('users.form.resetPassword') || 'Reset Password'}
                        </Button>{/if}
                    </div>
                  </td>
                </tr>
              {/each}
            </tbody>
          </table>
        </div>
      </Card>{/if}

    <!-- Create User Modal -->
    {#if showCreateModal && !advancedAuthStatus?.advanced_auth_enabled}<div
        role="presentation"
        class="fixed inset-0 bg-black/70 flex items-center justify-center z-50 p-4"
        onclick={() => {
          showCreateModal = false;
          basicCreateTab = 'local';
          formData = {
            username: '',
            password: '',
            email: '',
            confirmPassword: '',
            role: 'user',
            group_ids: [],
          };
        }}
      >
        <Card className="w-full max-w-md" onclick={(e: MouseEvent) => e.stopPropagation()}>
          <CardHeader>
            <div class="flex items-center justify-between">
              <div class="flex items-center gap-2">
                <UsersIcon class="w-5 h-5 text-bambu-green" />
                <h2 class="text-lg font-semibold text-white">{$t('users.modal.createUser')}</h2>
              </div>
              <Button
                variant="ghost"
                size="sm"
                onclick={() => {
                  showCreateModal = false;
                  basicCreateTab = 'local';
                  formData = {
                    username: '',
                    password: '',
                    email: '',
                    confirmPassword: '',
                    role: 'user',
                    group_ids: [],
                  };
                }}
              >
                <X class="w-5 h-5" />
              </Button>
            </div>
          </CardHeader>
          <CardContent>
            {#if ldapStatus?.ldap_enabled}<div
                class="mb-4 flex items-center gap-1 p-1 bg-bambu-dark-secondary rounded-lg"
                role="tablist"
                aria-label={$t('users.modal.tabsAriaLabel')}
              >
                <button
                  type="button"
                  role="tab"
                  aria-selected={basicCreateTab === 'local'}
                  onclick={() => (basicCreateTab = 'local')}
                  class={`flex-1 px-3 py-2 text-sm rounded-md transition-colors ${
                    basicCreateTab === 'local'
                      ? 'bg-bambu-green/15 text-bambu-green'
                      : 'text-bambu-gray hover:text-white'
                  }`}
                >
                  {$t('users.modal.localTab')}
                </button>
                <button
                  type="button"
                  role="tab"
                  aria-selected={basicCreateTab === 'ldap'}
                  onclick={() => (basicCreateTab = 'ldap')}
                  class={`flex-1 px-3 py-2 text-sm rounded-md transition-colors ${
                    basicCreateTab === 'ldap'
                      ? 'bg-bambu-green/15 text-bambu-green'
                      : 'text-bambu-gray hover:text-white'
                  }`}
                >
                  {$t('users.modal.ldapTab')}
                </button>
              </div>{/if}

            {#if basicCreateTab === 'ldap' && ldapStatus?.ldap_enabled}
              <LdapUserPicker
                onSuccess={(user) => {
                  showCreateModal = false;
                  basicCreateTab = 'local';
                  formData = {
                    username: '',
                    password: '',
                    email: '',
                    confirmPassword: '',
                    role: 'user',
                    group_ids: [],
                  };
                  showToast($t('users.toast.ldapProvisioned', { username: user.username }));
                }}
              />
              <div class="mt-6 flex justify-end">
                <Button
                  variant="secondary"
                  onclick={() => {
                    showCreateModal = false;
                    basicCreateTab = 'local';
                    formData = {
                      username: '',
                      password: '',
                      email: '',
                      confirmPassword: '',
                      role: 'user',
                      group_ids: [],
                    };
                  }}
                >
                  {$t('users.modal.cancel')}
                </Button>
              </div>
            {:else}
              <div class="space-y-4">
                <div>
                  <label for="settings-username" class="block text-sm font-medium text-white mb-2">
                    {$t('users.form.username')}
                  </label>
                  <input
                    id="settings-username"
                    type="text"
                    value={formData.username}
                    oninput={(e) => (formData = { ...formData, username: e.currentTarget.value })}
                    class="w-full px-4 py-3 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg text-white placeholder-bambu-gray focus:outline-none focus:ring-2 focus:ring-bambu-green/50 focus:border-bambu-green transition-colors"
                    placeholder={$t('users.form.usernamePlaceholder')}
                    autocomplete="username"
                  />
                </div>
                <div>
                  <label for="settings-password" class="block text-sm font-medium text-white mb-2">
                    {$t('users.form.password')}
                  </label>
                  <input
                    id="settings-password"
                    type="password"
                    value={formData.password}
                    oninput={(e) => (formData = { ...formData, password: e.currentTarget.value })}
                    class="w-full px-4 py-3 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg text-white placeholder-bambu-gray focus:outline-none focus:ring-2 focus:ring-bambu-green/50 focus:border-bambu-green transition-colors"
                    placeholder={$t('users.form.passwordPlaceholder')}
                    autocomplete="new-password"
                    minlength={6}
                  />
                </div>
                <div>
                  <label for="settings-confirm-password" class="block text-sm font-medium text-white mb-2">
                    {$t('users.form.confirmPassword')}
                  </label>
                  <input
                    id="settings-confirm-password"
                    type="password"
                    value={formData.confirmPassword}
                    oninput={(e) => (formData = { ...formData, confirmPassword: e.currentTarget.value })}
                    class={`w-full px-4 py-3 bg-bambu-dark-secondary border rounded-lg text-white placeholder-bambu-gray focus:outline-none focus:ring-2 focus:ring-bambu-green/50 focus:border-bambu-green transition-colors ${
                      formData.confirmPassword && formData.password !== formData.confirmPassword
                        ? 'border-red-500'
                        : 'border-bambu-dark-tertiary'
                    }`}
                    placeholder={$t('users.form.confirmPasswordPlaceholder')}
                    autocomplete="new-password"
                    minlength={6}
                  />
                  {#if formData.confirmPassword && formData.password !== formData.confirmPassword}<p
                      class="text-red-700 dark:text-red-400 text-xs mt-1"
                    >
                      {$t('users.toast.passwordsDoNotMatch')}
                    </p>{/if}
                </div>
                <div>
                  <span class="block text-sm font-medium text-white mb-2">
                    {$t('users.form.groups')}
                  </span>
                  <div
                    class="space-y-2 max-h-40 overflow-y-auto p-2 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg"
                  >
                    {#each groups as group (group.id)}
                      <label
                        class="flex items-center gap-3 px-2 py-1.5 rounded hover:bg-bambu-dark-tertiary cursor-pointer"
                      >
                        <input
                          type="checkbox"
                          checked={formData.group_ids.includes(group.id)}
                          onchange={() => toggleGroup(group.id)}
                          class="w-4 h-4 rounded border-bambu-gray text-bambu-green focus:ring-bambu-green focus:ring-offset-0 bg-bambu-dark"
                        />
                        <span class="text-sm text-white">{group.name}</span>
                        {#if group.is_system}<span class="text-xs text-yellow-700 dark:text-yellow-400">
                            ({$t('users.system')})
                          </span>{/if}
                      </label>
                    {/each}
                    {#if groups.length === 0}<p class="text-sm text-bambu-gray">
                        {$t('users.noGroupsAvailable')}
                      </p>{/if}
                  </div>
                </div>
              </div>
              <div class="mt-6 flex justify-end gap-3">
                <Button
                  variant="secondary"
                  onclick={() => {
                    showCreateModal = false;
                    formData = {
                      username: '',
                      password: '',
                      email: '',
                      confirmPassword: '',
                      role: 'user',
                      group_ids: [],
                    };
                  }}
                >
                  {$t('users.modal.cancel')}
                </Button>
                <Button onclick={handleCreate} disabled={isCreateButtonDisabled}>
                  {#if createMutation.isPending}
                    <Loader2 class="w-4 h-4 animate-spin" />
                    {$t('users.modal.creating')}
                  {:else}
                    <Plus class="w-4 h-4" />
                    {$t('users.modal.createUser')}
                  {/if}
                </Button>
              </div>
            {/if}
          </CardContent>
        </Card>
      </div>{/if}

    <!-- Create User Modal - Advanced Authentication -->
    {#if showCreateModal && advancedAuthStatus?.advanced_auth_enabled}<CreateUserAdvancedAuthModal
        {formData}
        setFormData={(value) => {
          formData = value;
        }}
        {groups}
        onClose={() => {
          showCreateModal = false;
          formData = {
            username: '',
            password: '',
            email: '',
            confirmPassword: '',
            role: 'user',
            group_ids: [],
          };
        }}
        onCreate={handleCreate}
        isCreating={createMutation.isPending}
        {isCreateButtonDisabled}
        ldapEnabled={ldapStatus?.ldap_enabled}
        onLdapProvisioned={(user) => {
          showCreateModal = false;
          formData = {
            username: '',
            password: '',
            email: '',
            confirmPassword: '',
            role: 'user',
            group_ids: [],
          };
          showToast($t('users.toast.ldapProvisioned', { username: user.username }));
        }}
      />{/if}

    <!-- Edit User Modal -->
    {#if showEditModal && editingUserId !== null}<div
        role="presentation"
        class="fixed inset-0 bg-black/70 flex items-center justify-center z-50 p-4"
        onclick={closeEditModal}
      >
        <Card className="w-full max-w-md" onclick={(e: MouseEvent) => e.stopPropagation()}>
          <CardHeader>
            <div class="flex items-center justify-between">
              <div class="flex items-center gap-2">
                <Edit2 class="w-5 h-5 text-bambu-green" />
                <h2 class="text-lg font-semibold text-white">{$t('users.modal.editUser')}</h2>
              </div>
              <Button variant="ghost" size="sm" onclick={closeEditModal}>
                <X class="w-5 h-5" />
              </Button>
            </div>
          </CardHeader>
          <CardContent>
            <div class="space-y-4">
              <div>
                <label for="settings-username-second" class="block text-sm font-medium text-white mb-2">
                  {$t('users.form.username')}
                </label>
                <input
                  id="settings-username-second"
                  type="text"
                  value={formData.username}
                  oninput={(e) => (formData = { ...formData, username: e.currentTarget.value })}
                  class="w-full px-4 py-3 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg text-white placeholder-bambu-gray focus:outline-none focus:ring-2 focus:ring-bambu-green/50 focus:border-bambu-green transition-colors"
                  placeholder={$t('users.form.usernamePlaceholder')}
                  autocomplete="username"
                />
              </div>
              <div>
                <label for="settings-email" class="block text-sm font-medium text-white mb-2">
                  {$t('users.form.email') || 'Email'}
                  <span class="text-bambu-gray font-normal">({$t('users.form.optional') || 'optional'})</span>
                </label>
                <input
                  id="settings-email"
                  type="email"
                  value={formData.email}
                  oninput={(e) => (formData = { ...formData, email: e.currentTarget.value })}
                  class="w-full px-4 py-3 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg text-white placeholder-bambu-gray focus:outline-none focus:ring-2 focus:ring-bambu-green/50 focus:border-bambu-green transition-colors"
                  placeholder={$t('users.form.emailPlaceholder') || 'user@example.com'}
                />
              </div>
              <div>
                <label for="settings-password-second" class="block text-sm font-medium text-white mb-2">
                  {$t('users.form.password')}
                  <span class="text-bambu-gray font-normal">({$t('users.form.leaveBlankToKeep')})</span>
                </label>
                <input
                  id="settings-password-second"
                  type="password"
                  value={formData.password}
                  oninput={(e) =>
                    (formData = { ...formData, password: e.currentTarget.value, confirmPassword: '' })}
                  class="w-full px-4 py-3 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg text-white placeholder-bambu-gray focus:outline-none focus:ring-2 focus:ring-bambu-green/50 focus:border-bambu-green transition-colors"
                  placeholder={$t('users.form.newPasswordPlaceholder')}
                  autocomplete="new-password"
                  minlength={6}
                />
              </div>
              {#if formData.password}<div>
                  <label
                    for="settings-confirm-password-second"
                    class="block text-sm font-medium text-white mb-2"
                  >
                    {$t('users.form.confirmPassword')}
                  </label>
                  <input
                    id="settings-confirm-password-second"
                    type="password"
                    value={formData.confirmPassword}
                    oninput={(e) => (formData = { ...formData, confirmPassword: e.currentTarget.value })}
                    class={`w-full px-4 py-3 bg-bambu-dark-secondary border rounded-lg text-white placeholder-bambu-gray focus:outline-none focus:ring-2 focus:ring-bambu-green/50 focus:border-bambu-green transition-colors ${
                      formData.confirmPassword && formData.password !== formData.confirmPassword
                        ? 'border-red-500'
                        : 'border-bambu-dark-tertiary'
                    }`}
                    placeholder={$t('users.form.confirmNewPasswordPlaceholder')}
                    autocomplete="new-password"
                    minlength={6}
                  />
                  {#if formData.confirmPassword && formData.password !== formData.confirmPassword}<p
                      class="text-red-700 dark:text-red-400 text-xs mt-1"
                    >
                      {$t('users.toast.passwordsDoNotMatch')}
                    </p>{/if}
                </div>{/if}
              <div>
                <span class="block text-sm font-medium text-white mb-2">
                  {$t('users.form.groups')}
                </span>
                <div
                  class="space-y-2 max-h-40 overflow-y-auto p-2 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg"
                >
                  {#each groups as group (group.id)}
                    <label
                      class="flex items-center gap-3 px-2 py-1.5 rounded hover:bg-bambu-dark-tertiary cursor-pointer"
                    >
                      <input
                        type="checkbox"
                        checked={formData.group_ids.includes(group.id)}
                        onchange={() => toggleGroup(group.id)}
                        class="w-4 h-4 rounded border-bambu-gray text-bambu-green focus:ring-bambu-green focus:ring-offset-0 bg-bambu-dark"
                      />
                      <span class="text-sm text-white">{group.name}</span>
                      {#if group.is_system}<span class="text-xs text-yellow-700 dark:text-yellow-400">
                          ({$t('users.system')})
                        </span>{/if}
                    </label>
                  {/each}
                  {#if groups.length === 0}<p class="text-sm text-bambu-gray">
                      {$t('users.noGroupsAvailable')}
                    </p>{/if}
                </div>
              </div>
            </div>
            <div class="mt-6 flex justify-end gap-3">
              <Button variant="secondary" onclick={closeEditModal}>
                {$t('users.modal.cancel')}
              </Button>
              <Button
                onclick={() => editingUserId !== null && handleUpdate(editingUserId)}
                disabled={updateMutation.isPending ||
                  !formData.username ||
                  !!(
                    formData.password &&
                    (formData.password !== formData.confirmPassword || formData.password.length < 6)
                  )}
              >
                {#if updateMutation.isPending}
                  <Loader2 class="w-4 h-4 animate-spin" />
                  {$t('users.modal.saving')}
                {:else}
                  <Save class="w-4 h-4" />
                  {$t('users.modal.saveChanges')}
                {/if}
              </Button>
            </div>
          </CardContent>
        </Card>
      </div>{/if}

    <!-- Delete Confirmation Modal -->
    {#if deleteUserId !== null}<ConfirmModal
        title={$t('users.deleteModal.title')}
        message={$t('users.deleteModal.message')}
        confirmText={$t('users.deleteModal.confirm')}
        variant="danger"
        onConfirm={() => {
          if (deleteUserId !== null) deleteMutation.mutate(deleteUserId);
          deleteUserId = null;
        }}
        onCancel={() => (deleteUserId = null)}
      />{/if}
  </div>
{/if}
