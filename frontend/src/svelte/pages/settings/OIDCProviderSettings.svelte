<script lang="ts">
  import { Plus, Edit2, Trash2, Globe, Check, X, RefreshCw, ExternalLink, ImageOff } from '@lucide/svelte';
  import { api } from '../../../api/client';
  import { type OIDCProvider, type OIDCProviderCreate } from '../../../api/client';
  import Card from './Card.svelte';
  import CardContent from './CardContent.svelte';
  import CardHeader from './CardHeader.svelte';
  import Button from '../../Button.svelte';
  import Toggle from './Toggle.svelte';
  import ConfirmModal from './ConfirmModal.svelte';
  import ProviderForm from './ProviderForm.svelte';
  import ProviderIconAvatar from './ProviderIconAvatar.svelte';
  import { t } from '../../i18n';
  import { showToast } from '../../toast.svelte';
  import { queryClient, createQuery, createMutation as mutation } from '../inventory/query.svelte';

  const EMPTY_FORM: OIDCProviderCreate = {
    name: '',
    issuer_url: '',
    client_id: '',
    client_secret: '',
    scopes: 'openid email profile',
    is_enabled: true,
    auto_create_users: false,
    auto_link_existing_accounts: false,
    email_claim: 'email',
    require_email_verified: true,
    icon_url: undefined,
    default_group_id: null,
    is_autologin: false,
  };

  let showCreate = $state(false);

  let editingId = $state.raw<number | null>(null);

  let deleteTarget = $state.raw<OIDCProvider | null>(null);

  const providersRequest = createQuery(() => ({
    queryKey: ['oidc-providers-all'],
    queryFn: () => api.getOIDCProvidersAll(),
  }));
  const { data: providers, isLoading } = $derived(providersRequest.current);

  const groupsRequest = createQuery(() => ({
    queryKey: ['groups'],
    queryFn: () => api.getGroups(),
  }));
  const { data: groups = [] } = $derived(groupsRequest.current);

  const createMutation = mutation({
    mutationFn: (data: OIDCProviderCreate) => api.createOIDCProvider(data),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['oidc-providers-all'] });
      showCreate = false;
      showToast($t('settings.oidc.created'), 'success');
    },
    onError: (e: Error) => showToast(e.message, 'error'),
  });

  let iconRevisions = $state<Record<number, number>>({});
  function refreshAvatar(id: number) {
    iconRevisions[id] = Date.now();
  }

  const updateMutation = mutation({
    mutationFn: ({ id, data }: { id: number; data: Partial<OIDCProviderCreate> }) =>
      api.updateOIDCProvider(id, data),
    onSuccess: (_, { id, data }) => {
      queryClient.invalidateQueries({ queryKey: ['oidc-providers-all'] });
      if ('name' in data) {
        refreshAvatar(id);
        if (editingId === id) editingId = null;
      }
      showToast($t('settings.oidc.updated'), 'success');
    },
    onError: (e: Error) => showToast(e.message, 'error'),
  });

  const deleteMutation = mutation({
    mutationFn: (id: number) => api.deleteOIDCProvider(id),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['oidc-providers-all'] });
      deleteTarget = null;
      showToast($t('settings.oidc.deleted'), 'success');
    },
    onError: (e: Error) => showToast(e.message, 'error'),
  });

  // Icon-proxy mutations (#1333). Refresh re-fetches from the stored
  // icon_url; remove clears the cached bytes but keeps icon_url.
  const refreshIconMutation = mutation({
    mutationFn: (id: number) => api.refreshOIDCProviderIcon(id),
    onSuccess: (_, id) => {
      refreshAvatar(id);
      queryClient.invalidateQueries({ queryKey: ['oidc-providers-all'] });
      queryClient.invalidateQueries({ queryKey: ['oidc-providers'] });
      showToast($t('settings.oidc.iconRefreshed'), 'success');
    },
    onError: (e: Error) => showToast(e.message || $t('settings.oidc.iconFetchFailed'), 'error'),
  });

  const removeIconMutation = mutation({
    mutationFn: (id: number) => api.deleteOIDCProviderIcon(id),
    onSuccess: (_, id) => {
      refreshAvatar(id);
      queryClient.invalidateQueries({ queryKey: ['oidc-providers-all'] });
      queryClient.invalidateQueries({ queryKey: ['oidc-providers'] });
      showToast($t('settings.oidc.iconRemoved'), 'success');
    },
    onError: (e: Error) => showToast(e.message, 'error'),
  });

  const toggleEnabled = (provider: OIDCProvider) =>
    updateMutation.mutate({ id: provider.id, data: { is_enabled: !provider.is_enabled } });
</script>

{#if isLoading}
  <div class="flex items-center justify-center py-12">
    <RefreshCw class="w-6 h-6 animate-spin text-bambu-green" />
  </div>
{:else}
  <div class="space-y-6">
    <!-- Header -->
    <Card id="card-oidc">
      <CardHeader>
        <div class="flex items-center justify-between">
          <div>
            <h3 class="text-white font-semibold">{$t('settings.oidc.title')}</h3>
            <p class="text-bambu-gray text-sm">{$t('settings.oidc.desc')}</p>
          </div>
          {#if !showCreate}<Button
              variant="primary"
              size="sm"
              onclick={() => (showCreate = true)}
              class="flex items-center gap-2"
            >
              <Plus class="w-4 h-4" />
              {$t('settings.oidc.addProvider')}
            </Button>{/if}
        </div>
      </CardHeader>

      {#if showCreate}<CardContent>
          <div class="border-t border-bambu-dark-tertiary pt-4">
            <h4 class="text-white font-medium mb-4">{$t('settings.oidc.newProvider')}</h4>
            <ProviderForm
              initial={EMPTY_FORM}
              {groups}
              onSave={(data) => createMutation.mutate(data)}
              onCancel={() => (showCreate = false)}
              isPending={createMutation.isPending}
            />
          </div>
        </CardContent>{/if}
    </Card>

    <!-- Provider list -->
    {#if providers && providers.length === 0 && !showCreate}<Card id="card-oidc-empty">
        <CardContent>
          <div class="text-center py-8 space-y-3">
            <Globe class="w-12 h-12 text-bambu-gray mx-auto" />
            <p class="text-bambu-gray">{$t('settings.oidc.empty')}</p>
            <Button
              variant="primary"
              size="sm"
              onclick={() => (showCreate = true)}
              class="inline-flex items-center gap-2"
            >
              <Plus class="w-4 h-4" />
              {$t('settings.oidc.addProvider')}
            </Button>
          </div>
        </CardContent>
      </Card>{/if}

    {#each providers ?? [] as provider (provider.id)}
      <Card>
        <CardHeader>
          <div class="flex items-center gap-3">
            <ProviderIconAvatar {provider} revision={iconRevisions[provider.id]} />
            <div class="flex-1">
              <div class="flex items-center gap-2">
                <h4 class="text-white font-medium">{provider.name}</h4>
                {#if provider.is_enabled}<span
                    class="flex items-center gap-1 text-xs text-green-700 dark:text-green-400 bg-green-50 dark:bg-green-400/10 px-2 py-0.5 rounded-full"
                  >
                    <Check class="w-3 h-3" />
                    {$t('common.enabled')}
                  </span>{:else}<span
                    class="flex items-center gap-1 text-xs text-bambu-gray bg-bambu-dark-tertiary px-2 py-0.5 rounded-full"
                  >
                    <X class="w-3 h-3" />
                    {$t('common.disabled')}
                  </span>{/if}
              </div>
              <div class="flex items-center gap-1 text-bambu-gray text-xs mt-0.5">
                <ExternalLink class="w-3 h-3" />
                <span>{provider.issuer_url}</span>
              </div>
            </div>
            <div class="flex items-center gap-2">
              {#if provider.icon_url}<Button
                  variant="secondary"
                  size="sm"
                  onclick={() => refreshIconMutation.mutate(provider.id)}
                  disabled={refreshIconMutation.isPending}
                  title={$t('settings.oidc.refreshIcon')}
                  data-testid={`refresh-icon-${provider.id}`}
                >
                  <RefreshCw class={`w-4 h-4 ${refreshIconMutation.isPending ? 'animate-spin' : ''}`} />
                </Button>{/if}
              {#if provider.has_icon}<Button
                  variant="secondary"
                  size="sm"
                  onclick={() => removeIconMutation.mutate(provider.id)}
                  disabled={removeIconMutation.isPending}
                  title={$t('settings.oidc.removeIcon')}
                  data-testid={`remove-icon-${provider.id}`}
                >
                  <ImageOff class="w-4 h-4" />
                </Button>{/if}
              <Toggle
                ariaLabel={`${$t('settings.oidc.form.enabled')}: ${provider.name}`}
                checked={provider.is_enabled}
                onChange={() => toggleEnabled(provider)}
                disabled={updateMutation.isPending}
              />
              <Button
                variant="secondary"
                size="sm"
                onclick={() => (editingId = editingId === provider.id ? null : provider.id)}
              >
                <Edit2 class="w-4 h-4" />
              </Button>
              <Button variant="danger" size="sm" onclick={() => (deleteTarget = provider)}>
                <Trash2 class="w-4 h-4" />
              </Button>
            </div>
          </div>
        </CardHeader>

        {#if editingId === provider.id}<CardContent>
            <div class="border-t border-bambu-dark-tertiary pt-4">
              <ProviderForm
                isEdit={true}
                {groups}
                initial={{
                  name: provider.name,
                  issuer_url: provider.issuer_url,
                  client_id: provider.client_id,
                  client_secret: '',
                  scopes: provider.scopes,
                  is_enabled: provider.is_enabled,
                  auto_create_users: provider.auto_create_users,
                  auto_link_existing_accounts: provider.auto_link_existing_accounts,
                  email_claim: provider.email_claim,
                  require_email_verified: provider.require_email_verified,
                  icon_url: provider.icon_url ?? undefined,
                  default_group_id: provider.default_group_id ?? null,
                  is_autologin: provider.is_autologin,
                }}
                onSave={(data) => updateMutation.mutate({ id: provider.id, data })}
                onCancel={() => (editingId = null)}
                isPending={updateMutation.isPending}
              />
            </div>
          </CardContent>{/if}

        {#if editingId !== provider.id}<CardContent>
            <dl class="grid grid-cols-2 sm:grid-cols-3 gap-x-6 gap-y-2 text-sm">
              <div>
                <dt class="text-bambu-gray">{$t('settings.oidc.form.clientId')}</dt>
                <dd class="text-white font-mono truncate">{provider.client_id}</dd>
              </div>
              <div>
                <dt class="text-bambu-gray">{$t('settings.oidc.form.scopes')}</dt>
                <dd class="text-white">{provider.scopes}</dd>
              </div>
              <div>
                <dt class="text-bambu-gray">{$t('settings.oidc.form.autoCreate')}</dt>
                <dd
                  class={provider.auto_create_users
                    ? 'text-green-700 dark:text-green-400'
                    : 'text-bambu-gray'}
                >
                  {provider.auto_create_users ? $t('common.yes') : $t('common.no')}
                </dd>
              </div>
              <div>
                <dt class="text-bambu-gray">{$t('settings.oidc.form.autoLink')}</dt>
                <dd
                  class={provider.auto_link_existing_accounts
                    ? 'text-green-700 dark:text-green-400'
                    : 'text-bambu-gray'}
                >
                  {provider.auto_link_existing_accounts ? $t('common.yes') : $t('common.no')}
                </dd>
              </div>
              <div>
                <dt class="text-bambu-gray">{$t('settings.oidc.form.emailClaim')}</dt>
                <dd class="text-white font-mono">{provider.email_claim}</dd>
              </div>
              <div>
                <dt class="text-bambu-gray">{$t('settings.oidc.form.requireEmailVerified')}</dt>
                <dd
                  class={provider.require_email_verified
                    ? 'text-green-700 dark:text-green-400'
                    : 'text-red-700 dark:text-red-400'}
                >
                  {provider.require_email_verified ? $t('common.yes') : $t('common.no')}
                </dd>
              </div>
              <div>
                <dt class="text-bambu-gray">{$t('settings.oidc.form.defaultGroup')}</dt>
                <dd class="text-white">
                  {provider.default_group_id
                    ? (groups.find((g) => g.id === provider.default_group_id)?.name ??
                      $t('settings.oidc.form.defaultGroupViewersFallback'))
                    : $t('settings.oidc.form.defaultGroupViewersFallback')}
                </dd>
              </div>
            </dl>
          </CardContent>{/if}
      </Card>
    {/each}

    <!-- Delete confirm -->
    {#if deleteTarget}<ConfirmModal
        title={$t('settings.oidc.deleteTitle')}
        message={$t('settings.oidc.deleteMessage', { name: deleteTarget.name })}
        confirmText={$t('common.delete')}
        variant="danger"
        onConfirm={() => deleteTarget && deleteMutation.mutate(deleteTarget.id)}
        onCancel={() => (deleteTarget = null)}
      />{/if}
  </div>
{/if}
