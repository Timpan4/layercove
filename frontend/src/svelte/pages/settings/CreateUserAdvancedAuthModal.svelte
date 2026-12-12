<script lang="ts">
  import { X, Plus, Loader2, Users as UsersIcon } from '@lucide/svelte';
  import { type Group, type UserCreate, type UserResponse } from '../../../api/client';
  import Card from './Card.svelte';
  import CardContent from './CardContent.svelte';
  import CardHeader from './CardHeader.svelte';
  import Button from '../../Button.svelte';
  import LdapUserPicker from './LdapUserPicker.svelte';
  import { t } from '../../i18n';

  interface AdvancedAuthFormData extends UserCreate {
    group_ids: number[];
    confirmPassword: string;
    email?: string;
  }

  interface CreateUserAdvancedAuthModalProps {
    formData: AdvancedAuthFormData;
    setFormData: (data: AdvancedAuthFormData) => void;
    groups: Group[];
    onClose: () => void;
    onCreate: () => void;
    isCreating: boolean;
    isCreateButtonDisabled: boolean;
    // When LDAP is enabled in settings, the modal shows a "LDAP" tab beside
    // "Local"; the picker handles its own provision call and reports success
    // back through onLdapProvisioned.
    ldapEnabled?: boolean;
    onLdapProvisioned?: (user: UserResponse) => void;
  }

  type Tab = 'local' | 'ldap';

  let {
    formData,
    setFormData,
    groups,
    onClose,
    onCreate,
    isCreating,
    isCreateButtonDisabled,
    ldapEnabled = false,
    onLdapProvisioned,
  }: CreateUserAdvancedAuthModalProps = $props();

  let tab = $state.raw<Tab>('local');

  // Close modal on Escape key
  $effect(() => {
    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        onClose();
      }
    };
    window.addEventListener('keydown', handleKeyDown);
    return () => window.removeEventListener('keydown', handleKeyDown);
  });

  const toggleGroup = (groupId: number) => {
    setFormData({
      ...formData,
      group_ids: formData.group_ids.includes(groupId)
        ? formData.group_ids.filter((id) => id !== groupId)
        : [...formData.group_ids, groupId],
    });
  };
</script>

<div
  role="presentation"
  class="fixed inset-0 bg-black/70 flex items-center justify-center z-50 p-4"
  onclick={onClose}
>
  <Card className="w-full max-w-md" onclick={(e: MouseEvent) => e.stopPropagation()}>
    <CardHeader>
      <div class="flex items-center justify-between">
        <div class="flex flex-col gap-1">
          <div class="flex items-center gap-2">
            <UsersIcon class="w-5 h-5 text-bambu-green" />
            <h2 class="text-lg font-semibold text-white">{$t('users.modal.createUser')}</h2>
          </div>
          <p class="text-sm text-bambu-gray ml-7">
            {$t('users.modal.advancedAuthSubtitle') || 'with Advanced Authentication'}
          </p>
        </div>
        <Button variant="ghost" size="sm" onclick={onClose}>
          <X class="w-5 h-5" />
        </Button>
      </div>
    </CardHeader>
    <CardContent>
      {#if ldapEnabled}<div
          class="mb-4 flex items-center gap-1 p-1 bg-bambu-dark-secondary rounded-lg"
          role="tablist"
          aria-label={$t('users.modal.tabsAriaLabel')}
        >
          <button
            type="button"
            role="tab"
            aria-selected={tab === 'local'}
            onclick={() => (tab = 'local')}
            class={`flex-1 px-3 py-2 text-sm rounded-md transition-colors ${
              tab === 'local' ? 'bg-bambu-green/15 text-bambu-green' : 'text-bambu-gray hover:text-white'
            }`}
          >
            {$t('users.modal.localTab')}
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={tab === 'ldap'}
            onclick={() => (tab = 'ldap')}
            class={`flex-1 px-3 py-2 text-sm rounded-md transition-colors ${
              tab === 'ldap' ? 'bg-bambu-green/15 text-bambu-green' : 'text-bambu-gray hover:text-white'
            }`}
          >
            {$t('users.modal.ldapTab')}
          </button>
        </div>{/if}

      {#if tab === 'ldap' && ldapEnabled}<LdapUserPicker
          onSuccess={(user) => {
            onLdapProvisioned?.(user);
          }}
        />{:else}<div class="space-y-4">
          <!-- Username Field -->
          <div>
            <label for="create-user-advanced-username" class="block text-sm font-medium text-white mb-2">
              {$t('users.form.username')} <span class="text-red-600 dark:text-red-400">*</span>
            </label>
            <input
              id="create-user-advanced-username"
              type="text"
              value={formData.username}
              oninput={(e) => setFormData({ ...formData, username: e.currentTarget.value })}
              class="w-full px-4 py-3 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg text-white placeholder-bambu-gray focus:outline-none focus:ring-2 focus:ring-bambu-green/50 focus:border-bambu-green transition-colors"
              placeholder={$t('users.form.usernamePlaceholder')}
              autocomplete="username"
              required
            />
          </div>

          <!-- Email Field -->
          <div>
            <label for="create-user-advanced-email" class="block text-sm font-medium text-white mb-2">
              {$t('users.form.email') || 'Email'} <span class="text-red-600 dark:text-red-400">*</span>
            </label>
            <input
              id="create-user-advanced-email"
              type="email"
              value={formData.email}
              oninput={(e) => setFormData({ ...formData, email: e.currentTarget.value })}
              class="w-full px-4 py-3 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg text-white placeholder-bambu-gray focus:outline-none focus:ring-2 focus:ring-bambu-green/50 focus:border-bambu-green transition-colors"
              placeholder={$t('users.form.emailPlaceholder') || 'user@example.com'}
              required
            />
          </div>

          <!-- Info box about auto-generated password -->
          <div class="bg-bambu-dark-secondary/50 border border-bambu-green/20 rounded-lg p-3">
            <p class="text-sm text-bambu-gray">
              {$t('users.form.autoGeneratedPassword') ||
                'A secure password will be automatically generated and emailed to the user.'}
            </p>
          </div>

          <!-- Groups Field -->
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
        </div>{/if}

      <!-- Action Buttons — Cancel always shown; Create only on local tab
              (LDAP picker has its own submit). -->
      <div class="mt-6 flex justify-end gap-3">
        <Button variant="secondary" onclick={onClose}>
          {$t('users.modal.cancel')}
        </Button>
        {#if tab === 'local'}<Button onclick={onCreate} disabled={isCreateButtonDisabled}>
            {#if isCreating}
              <Loader2 class="w-4 h-4 animate-spin" />
              {$t('users.modal.creating')}
            {:else}
              <Plus class="w-4 h-4" />
              {$t('users.modal.createUser')}
            {/if}
          </Button>{/if}
      </div>
    </CardContent>
  </Card>
</div>
