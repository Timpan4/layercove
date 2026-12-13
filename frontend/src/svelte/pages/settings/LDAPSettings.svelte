<script lang="ts">
  import { Shield, Lock, Unlock, AlertTriangle, CheckCircle, Loader2, Send } from '@lucide/svelte';
  import { api } from '../../../api/client';
  import { type AppSettings } from '../../../api/client';
  import Card from './Card.svelte';
  import CardContent from './CardContent.svelte';
  import CardHeader from './CardHeader.svelte';
  import Button from '../../Button.svelte';
  import Collapsible from './Collapsible.svelte';
  import { t } from '../../i18n';
  import { showToast } from '../../toast.svelte';
  import { auth } from '../../auth.svelte';
  import { queryClient, createQuery, createMutation as mutation } from '../inventory/query.svelte';

  const SECURITY_PORT_MAP: Record<string, string> = {
    starttls: '389',
    ldaps: '636',
  };

  interface LDAPFormState {
    ldap_server_url: string;
    ldap_bind_dn: string;
    ldap_bind_password: string;
    ldap_search_base: string;
    ldap_user_filter: string;
    ldap_security: string;
    ldap_group_mapping: string;
    ldap_auto_provision: boolean;
    ldap_default_group: string;
  }

  const authEnabled = $derived(auth.authEnabled);

  const idPrefix = $props.id();

  const inputId = (name: string) => `${idPrefix}-${name}`;

  let form = $state.raw<LDAPFormState>({
    ldap_server_url: '',
    ldap_bind_dn: '',
    ldap_bind_password: '',
    ldap_search_base: '',
    ldap_user_filter: '(sAMAccountName={username})',
    ldap_security: 'starttls',
    ldap_group_mapping: '',
    ldap_auto_provision: false,
    ldap_default_group: '',
  });

  // Fetch settings
  const settingsRequest = createQuery(() => ({
    queryKey: ['settings'],
    queryFn: () => api.getSettings(),
  }));
  const { data: settings, isLoading } = $derived(settingsRequest.current);

  // Fetch LDAP status
  const ldapStatusRequest = createQuery(() => ({
    queryKey: ['ldapStatus'],
    queryFn: () => api.getLDAPStatus(),
  }));
  const { data: ldapStatus } = $derived(ldapStatusRequest.current);

  // Fetch groups for mapping display
  const groupsRequest = createQuery(() => ({
    queryKey: ['groups'],
    queryFn: () => api.getGroups(),
  }));
  const { data: groups = [] } = $derived(groupsRequest.current);

  // Load settings into form
  $effect(() => {
    if (settings) {
      form = {
        ldap_server_url: settings.ldap_server_url || '',
        ldap_bind_dn: settings.ldap_bind_dn || '',
        ldap_bind_password: '', // Never show password
        ldap_search_base: settings.ldap_search_base || '',
        ldap_user_filter: settings.ldap_user_filter || '(sAMAccountName={username})',
        ldap_security: settings.ldap_security || 'starttls',
        ldap_group_mapping: settings.ldap_group_mapping || '',
        ldap_auto_provision: settings.ldap_auto_provision ?? false,
        ldap_default_group: settings.ldap_default_group || '',
      };
    }
  });

  // Save settings
  const saveMutation = mutation({
    mutationFn: (data: Partial<AppSettings>) => api.updateSettings(data),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['settings'] });
      queryClient.invalidateQueries({ queryKey: ['ldapStatus'] });
      showToast($t('settings.ldap.settingsSaved') || 'LDAP settings saved', 'success');
    },
    onError: (error: Error) => {
      showToast(error.message, 'error');
    },
  });

  // Toggle LDAP
  const toggleMutation = mutation({
    mutationFn: (enabled: boolean) => api.updateSettings({ ldap_enabled: enabled }),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['settings'] });
      queryClient.invalidateQueries({ queryKey: ['ldapStatus'] });
      showToast(
        ldapStatus?.ldap_enabled
          ? $t('settings.ldap.disabled') || 'LDAP authentication disabled'
          : $t('settings.ldap.enabled') || 'LDAP authentication enabled',
        'success',
      );
    },
    onError: (error: Error) => {
      showToast(error.message, 'error');
    },
  });

  // Test connection
  const testMutation = mutation({
    mutationFn: () => api.testLDAP(),
    onSuccess: (data: { success: boolean; message: string }) => {
      showToast(data.message, data.success ? 'success' : 'error');
    },
    onError: (error: Error) => {
      showToast(error.message, 'error');
    },
  });

  const handleSave = () => {
    if (!form.ldap_server_url) {
      showToast($t('settings.ldap.errors.serverRequired') || 'LDAP server URL is required', 'error');
      return;
    }
    if (!form.ldap_search_base) {
      showToast($t('settings.ldap.errors.searchBaseRequired') || 'Search base DN is required', 'error');
      return;
    }

    // Build the update payload — only include password if user entered one
    const update: Record<string, unknown> = {
      ldap_server_url: form.ldap_server_url,
      ldap_bind_dn: form.ldap_bind_dn,
      ldap_search_base: form.ldap_search_base,
      ldap_user_filter: form.ldap_user_filter,
      ldap_security: form.ldap_security,
      ldap_group_mapping: form.ldap_group_mapping,
      ldap_auto_provision: form.ldap_auto_provision,
      ldap_default_group: form.ldap_default_group,
    };
    if (form.ldap_bind_password) {
      update.ldap_bind_password = form.ldap_bind_password;
    }
    saveMutation.mutate(update as Partial<AppSettings>);
  };

  const handleToggle = () => {
    if (!authEnabled) {
      showToast($t('settings.ldap.errors.enableAuthFirst') || 'Enable authentication first', 'error');
      return;
    }
    if (!ldapStatus?.ldap_enabled && !ldapStatus?.ldap_configured) {
      showToast($t('settings.ldap.errors.configureLdapFirst') || 'Save LDAP settings first', 'error');
      return;
    }
    toggleMutation.mutate(!ldapStatus?.ldap_enabled);
  };

  const ldapEnabled = $derived(ldapStatus?.ldap_enabled ?? false);

  const inputClasses =
    'w-full px-3 py-2 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg text-white placeholder-bambu-gray focus:outline-none focus:ring-2 focus:ring-bambu-green/50 focus:border-bambu-green transition-colors';
</script>

{#if isLoading}
  <div class="flex items-center justify-center p-12">
    <Loader2 class="w-8 h-8 animate-spin text-bambu-green" />
  </div>
{:else}
  <div class="space-y-3">
    <!-- LDAP Toggle -->
    <Card id="card-ldap-toggle">
      <CardHeader>
        <div class="flex items-center justify-between">
          <div class="flex items-center gap-2">
            <Shield class="w-5 h-5 text-bambu-green" />
            <h2 class="text-lg font-semibold text-white">
              {$t('settings.ldap.title') || 'LDAP Authentication'}
            </h2>
          </div>
          <Button
            onclick={handleToggle}
            disabled={toggleMutation.isPending}
            variant={ldapEnabled ? 'danger' : 'primary'}
          >
            {#if ldapEnabled}
              <Unlock class="w-4 h-4" />
              {$t('common.disable') || 'Disable'}
            {:else}
              <Lock class="w-4 h-4" />
              {$t('common.enable') || 'Enable'}
            {/if}
          </Button>
        </div>
      </CardHeader>
      <CardContent>
        {#if ldapEnabled}<div
            class="bg-green-50 dark:bg-green-500/10 border border-green-300 dark:border-green-500/30 rounded-lg p-4"
          >
            <div class="flex items-start gap-3">
              <CheckCircle class="w-5 h-5 text-green-600 dark:text-green-400 mt-0.5 flex-shrink-0" />
              <div class="space-y-2">
                <p class="text-white font-medium">
                  {$t('settings.ldap.enabledDesc') || 'LDAP authentication is enabled'}
                </p>
                <ul class="text-sm text-green-700 dark:text-green-300 space-y-1 list-disc list-inside">
                  <li>{$t('settings.ldap.feature1') || 'Users can login with LDAP credentials'}</li>
                  <li>{$t('settings.ldap.feature2') || 'Local admin account remains as fallback'}</li>
                  <li>
                    {$t('settings.ldap.feature3') || 'LDAP groups are mapped to BamBuddy groups on login'}
                  </li>
                </ul>
              </div>
            </div>
          </div>{:else}<div
            class="bg-yellow-50 dark:bg-yellow-500/10 border border-yellow-300 dark:border-yellow-500/30 rounded-lg p-4"
          >
            <div class="flex items-start gap-3">
              <AlertTriangle class="w-5 h-5 text-yellow-600 dark:text-yellow-400 mt-0.5 flex-shrink-0" />
              <div>
                <p class="text-white font-medium">
                  {$t('settings.ldap.disabledDesc') || 'LDAP authentication is disabled'}
                </p>
                <p class="text-sm text-yellow-700 dark:text-yellow-300 mt-1">
                  {$t('settings.ldap.disabledHint') || 'Configure and save LDAP settings below, then enable.'}
                </p>
              </div>
            </div>
          </div>{/if}
      </CardContent>
    </Card>

    <!-- LDAP Server Configuration -->
    <Card id="card-ldap-server">
      <CardHeader>
        <h2 class="text-lg font-semibold text-white">
          {$t('settings.ldap.serverConfig') || 'LDAP Server Configuration'}
        </h2>
      </CardHeader>
      <CardContent>
        <div class="space-y-3">
          <!-- Server URL + Security (side by side) -->
          <div class="grid grid-cols-1 md:grid-cols-3 gap-3">
            <div class="md:col-span-2">
              <label for={inputId('server-url')} class="block text-sm font-medium text-bambu-gray mb-1">
                {$t('settings.ldap.serverUrl') || 'Server URL'}
              </label>
              <input
                id={inputId('server-url')}
                type="text"
                class={inputClasses}
                placeholder="ldaps://ldap.example.com:636"
                value={form.ldap_server_url}
                oninput={(e) => (form = { ...form, ldap_server_url: e.currentTarget.value })}
              />
              <p class="text-xs text-bambu-gray mt-1">
                {$t('settings.ldap.serverUrlHint') || 'Use ldaps:// for SSL or ldap:// with StartTLS'}
              </p>
            </div>
            <div>
              <span id={inputId('security-label')} class="block text-sm font-medium text-bambu-gray mb-1">
                {$t('settings.ldap.security') || 'Security'}
              </span>
              <div role="group" aria-labelledby={inputId('security-label')} class="flex gap-2">
                {#each ['starttls', 'ldaps'] as const as sec (sec)}
                  <button
                    onclick={() => (form = { ...form, ldap_security: sec })}
                    class={`flex-1 px-2 py-2 rounded-lg text-sm font-medium transition-colors ${
                      form.ldap_security === sec
                        ? 'bg-bambu-green text-black'
                        : 'bg-bambu-dark-secondary text-bambu-gray hover:text-white border border-bambu-dark-tertiary'
                    }`}
                  >
                    {sec === 'starttls' ? 'StartTLS' : 'LDAPS'}
                  </button>
                {/each}
              </div>
              <p class="text-xs text-bambu-gray mt-1">
                {$t('settings.ldap.securityHint') || `Default port: ${SECURITY_PORT_MAP[form.ldap_security]}`}
              </p>
            </div>
          </div>

          <!-- Bind DN + Password (side by side) -->
          <div class="grid grid-cols-1 md:grid-cols-2 gap-3">
            <div>
              <label for={inputId('bind-dn')} class="block text-sm font-medium text-bambu-gray mb-1">
                {$t('settings.ldap.bindDn') || 'Bind DN (Service Account)'}
              </label>
              <input
                id={inputId('bind-dn')}
                type="text"
                class={inputClasses}
                placeholder="cn=service-account,ou=service,dc=example,dc=com"
                value={form.ldap_bind_dn}
                oninput={(e) => (form = { ...form, ldap_bind_dn: e.currentTarget.value })}
              />
            </div>
            <div>
              <label for={inputId('bind-password')} class="block text-sm font-medium text-bambu-gray mb-1">
                {$t('settings.ldap.bindPassword') || 'Bind Password'}
              </label>
              <input
                id={inputId('bind-password')}
                type="password"
                class={inputClasses}
                placeholder={settings?.ldap_bind_dn ? '••••••••' : ''}
                value={form.ldap_bind_password}
                oninput={(e) => (form = { ...form, ldap_bind_password: e.currentTarget.value })}
              />
            </div>
          </div>

          <!-- Search Base + User Filter (side by side) -->
          <div class="grid grid-cols-1 md:grid-cols-2 gap-3">
            <div>
              <label for={inputId('search-base')} class="block text-sm font-medium text-bambu-gray mb-1">
                {$t('settings.ldap.searchBase') || 'Search Base DN'}
              </label>
              <input
                id={inputId('search-base')}
                type="text"
                class={inputClasses}
                placeholder="ou=users,dc=example,dc=com"
                value={form.ldap_search_base}
                oninput={(e) => (form = { ...form, ldap_search_base: e.currentTarget.value })}
              />
            </div>
            <div>
              <label for={inputId('user-filter')} class="block text-sm font-medium text-bambu-gray mb-1">
                {$t('settings.ldap.userFilter') || 'User Search Filter'}
              </label>
              <input
                id={inputId('user-filter')}
                type="text"
                class={inputClasses}
                placeholder={'(sAMAccountName={username})'}
                value={form.ldap_user_filter}
                oninput={(e) => (form = { ...form, ldap_user_filter: e.currentTarget.value })}
              />
            </div>
          </div>

          <!-- Advanced (collapsed by default) -->
          <Collapsible className="border-t border-bambu-dark-tertiary pt-3" summaryClassName="py-1">
            {#snippet summary()}<span class="text-sm font-medium text-bambu-gray">
                {$t('settings.ldap.advanced') || 'Advanced'}
              </span>{/snippet}

            <div class="space-y-3">
              <!-- Auto Provision -->
              <div class="flex items-center justify-between">
                <div>
                  <label for={inputId('auto-provision')} class="block text-sm font-medium text-white">
                    {$t('settings.ldap.autoProvision') || 'Auto-provision users'}
                  </label>
                  <p class="text-xs text-bambu-gray mt-0.5">
                    {$t('settings.ldap.autoProvisionHint') ||
                      'Automatically create a BamBuddy account on first LDAP login'}
                  </p>
                </div>
                <button
                  aria-label={$t('settings.ldap.autoProvision')}
                  aria-pressed={form.ldap_auto_provision}
                  id={inputId('auto-provision')}
                  onclick={() => (form = { ...form, ldap_auto_provision: !form.ldap_auto_provision })}
                  class={`relative inline-flex h-6 w-11 items-center rounded-full transition-colors flex-shrink-0 ${
                    form.ldap_auto_provision ? 'bg-bambu-green' : 'bg-bambu-dark-tertiary'
                  }`}
                >
                  <span
                    class={`inline-block h-4 w-4 transform rounded-full bg-white transition-transform ${
                      form.ldap_auto_provision ? 'translate-x-6' : 'translate-x-1'
                    }`}
                  ></span>
                </button>
              </div>

              <!-- Default Group (fallback for users with no mapped groups) -->
              <div>
                <label for={inputId('default-group')} class="block text-sm font-medium text-bambu-gray mb-1">
                  {$t('settings.ldap.defaultGroup') || 'Default group'}
                </label>
                <select
                  id={inputId('default-group')}
                  class={inputClasses}
                  value={form.ldap_default_group}
                  onchange={(e) => (form = { ...form, ldap_default_group: e.currentTarget.value })}
                >
                  <option value="">
                    {$t('settings.ldap.defaultGroupNone') || '— None (reject login) —'}
                  </option>
                  {#each groups as g (g.id)}
                    <option value={g.name}>{g.name}</option>
                  {/each}
                </select>
                <p class="text-xs text-bambu-gray mt-1">
                  {$t('settings.ldap.defaultGroupHint') ||
                    'Fallback group assigned when an LDAP user authenticates but is not listed in any mapped group. Leave empty to leave unmapped users without permissions.'}
                </p>
              </div>

              <!-- Group Mapping -->
              <div>
                <label for={inputId('group-mapping')} class="block text-sm font-medium text-bambu-gray mb-1">
                  {$t('settings.ldap.groupMapping') || 'Group Mapping (JSON)'}
                </label>
                <textarea
                  id={inputId('group-mapping')}
                  class={`${inputClasses} font-mono text-sm`}
                  rows={4}
                  placeholder={'{\n  "CN=PrintFarm_Admins,OU=Groups,DC=example,DC=com": "Administrators",\n  "CN=PrintFarm_Users,OU=Groups,DC=example,DC=com": "Operators"\n}'}
                  value={form.ldap_group_mapping}
                  oninput={(e) => (form = { ...form, ldap_group_mapping: e.currentTarget.value })}></textarea>
                <p class="text-xs text-bambu-gray mt-1">
                  {$t('settings.ldap.groupMappingHint') ||
                    'Map LDAP group DNs to BamBuddy groups. Available groups: '}{groups
                    .map((g) => g.name)
                    .join(', ')}
                </p>
              </div>
            </div>
          </Collapsible>

          <!-- Action Buttons -->
          <div class="flex gap-3 pt-2">
            <Button onclick={handleSave} disabled={saveMutation.isPending}>
              {#if saveMutation.isPending}<Loader2 class="w-4 h-4 animate-spin" />{:else}<CheckCircle
                  class="w-4 h-4"
                />{/if}
              {$t('common.save') || 'Save'}
            </Button>
            <Button
              variant="secondary"
              onclick={() => testMutation.mutate()}
              disabled={testMutation.isPending}
            >
              {#if testMutation.isPending}<Loader2 class="w-4 h-4 animate-spin" />{:else}<Send
                  class="w-4 h-4"
                />{/if}
              {$t('settings.ldap.testConnection') || 'Test Connection'}
            </Button>
          </div>
        </div>
      </CardContent>
    </Card>
  </div>
{/if}
