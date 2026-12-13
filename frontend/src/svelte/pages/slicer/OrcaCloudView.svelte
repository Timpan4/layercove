<script lang="ts">
  import { LogOut, Loader2 } from '@lucide/svelte';
  import { api } from '../../../api/client';
  import { type OrcaOAuthProvider } from '../../../api/client';
  import { t } from '../../i18n';
  import { auth, hasPermission } from '../../auth.svelte';
  import { showToast } from '../../toast.svelte';
  import { createQuery, createMutation, queryClient } from '../inventory/query.svelte';
  import Button from '../../Button.svelte';
  import ConnectFlow from './ConnectFlow.svelte';
  import OrcaCloudProfilesView from './OrcaCloudProfilesView.svelte';
  const canManage = $derived(hasPermission('orca_cloud:auth'));
  // Paste-flow local state: once the user clicks an OAuth provider, we hold
  // the returned auth_url so the same URL stays clickable while they go
  // fetch the callback URL from their browser. ``mode`` drives which
  // sub-form is showing: picker → OAuth paste-flow → email/password form.
  let mode = $state<'picker' | 'paste' | 'password'>('picker');
  let authUrl = $state<string | null>(null);
  let pastedUrl = $state('');
  let pasteError = $state<string | null>(null);
  let passwordEmail = $state('');
  let passwordValue = $state('');
  let passwordError = $state<string | null>(null);
  const user = $derived(auth.user?.id ?? null);
  const statusQuery = createQuery(() => ({
    queryKey: ['orcaCloudStatus', user],
    queryFn: api.orcaCloudStatus,
  }));
  const { data: status, isLoading: statusLoading } = $derived(statusQuery.current);
  const connected = $derived(!!status?.connected);
  const scope = $derived([user, status?.user_id ?? status?.email ?? null] as const);
  const profilesDataQuery = createQuery(() => ({
    queryKey: ['orcaCloudProfiles', ...scope, 'list'],
    queryFn: api.orcaCloudListProfiles,
    enabled: connected,
    retry: false,
    staleTime: 1000 * 60 * 5,
  }));
  const {
    data: profilesData,
    isLoading: profilesLoading,
    refetch: refetchProfiles,
    isRefetching: profilesRefetching,
    error: profilesError,
    dataUpdatedAt: profilesUpdatedAt,
  } = $derived(profilesDataQuery.current);
  let lastSyncTime = $state<Date | undefined>();
  $effect(() => {
    if (profilesUpdatedAt) lastSyncTime = new Date(profilesUpdatedAt);
  });
  const startAuthMutation = createMutation({
    mutationFn: (provider: OrcaOAuthProvider) => api.orcaCloudStartAuth(provider),
    onSuccess: (data) => {
      authUrl = data.auth_url;
      pastedUrl = '';
      pasteError = null;
      mode = 'paste';
      // Open in a new tab so the user can keep Bambuddy open in their
      // current tab while they sign in.
      window.open(data.auth_url, '_blank', 'noopener,noreferrer');
    },
    onError: (err: Error) => {
      showToast(err.message || $t('profiles.orcaCloud.errors.startFailed'), 'error');
    },
  });
  const finishAuthMutation = createMutation({
    mutationFn: (url: string) => api.orcaCloudFinishAuth(url),
    onSuccess: (data) => {
      authUrl = null;
      pastedUrl = '';
      pasteError = null;
      mode = 'picker';
      queryClient.invalidateQueries({ queryKey: ['orcaCloudStatus'] });
      queryClient.invalidateQueries({ queryKey: ['orcaCloudProfiles'] });
      showToast($t('profiles.orcaCloud.toast.connected', { email: data.email || '' }));
    },
    onError: (err: Error) => {
      // Surface the backend's error message in the paste-error slot so the
      // user can fix the input (rather than a transient toast they might miss).
      pasteError = err.message || $t('profiles.orcaCloud.errors.finishFailed');
    },
  });
  const passwordLoginMutation = createMutation({
    mutationFn: ({ email, password }: { email: string; password: string }) =>
      api.orcaCloudPasswordLogin(email, password),
    onSuccess: (data) => {
      passwordEmail = '';
      passwordValue = '';
      passwordError = null;
      mode = 'picker';
      queryClient.invalidateQueries({ queryKey: ['orcaCloudStatus'] });
      queryClient.invalidateQueries({ queryKey: ['orcaCloudProfiles'] });
      showToast($t('profiles.orcaCloud.toast.connected', { email: data.email || '' }));
    },
    onError: (err: Error) => {
      passwordError = err.message || $t('profiles.orcaCloud.errors.passwordFailed');
    },
  });
  const logoutMutation = createMutation({
    mutationFn: api.orcaCloudLogout,
    onSuccess: () => {
      queryClient.setQueryData(['orcaCloudStatus', user], { connected: false, email: null, user_id: null });
      queryClient.removeQueries({ queryKey: ['orcaCloudProfiles', user] });
      void queryClient.invalidateQueries({ queryKey: ['orcaCloudStatus', user] });
      showToast($t('profiles.orcaCloud.toast.disconnected'));
    },
    onError: (error) => showToast(error.message || $t('common.error'), 'error'),
  });
  const handleSubmitPaste = (e: SubmitEvent) => {
    e.preventDefault();
    pasteError = null;
    const trimmed = pastedUrl.trim();
    if (!trimmed) {
      pasteError = $t('profiles.orcaCloud.errors.emptyPaste');
      return;
    }
    if (!trimmed.includes('code=')) {
      pasteError = $t('profiles.orcaCloud.errors.noCode');
      return;
    }
    finishAuthMutation.mutate(trimmed);
  };
  const handleSubmitPassword = (e: SubmitEvent) => {
    e.preventDefault();
    passwordError = null;
    const email = passwordEmail.trim();
    if (!email || !passwordValue) {
      passwordError = $t('profiles.orcaCloud.errors.passwordEmpty');
      return;
    }
    passwordLoginMutation.mutate({ email, password: passwordValue });
  };
  const resetToPicker = () => {
    mode = 'picker';
    authUrl = null;
    pastedUrl = '';
    pasteError = null;
    passwordEmail = '';
    passwordValue = '';
    passwordError = null;
  };
</script>

{#if statusLoading}
  <div class="flex items-center justify-center py-16">
    <Loader2 class="w-8 h-8 text-bambu-green animate-spin" />
  </div>
{:else if statusQuery.current.error || !status}
  <p role="alert">{statusQuery.current.error?.message || $t('common.errorLoading')}</p>
  <Button onclick={() => void statusQuery.current.refetch()}>{$t('profiles.orcaCloud.retry')}</Button>
{:else}
  <div>
    {#if connected}
      <div
        class="flex items-center justify-between p-3 mb-6 bg-bambu-dark rounded-lg border border-bambu-dark-tertiary"
      >
        <div class="flex items-center gap-3">
          <div class="w-2 h-2 rounded-full bg-bambu-green animate-pulse"></div>
          <span class="text-sm text-bambu-gray">
            {$t('profiles.orcaCloud.connectedAs')}{' '} <span class="text-white">{status?.email}</span>
          </span>
        </div>
        <Button
          variant="secondary"
          size="sm"
          onclick={() => logoutMutation.mutate()}
          disabled={logoutMutation.isPending || !canManage}
          title={!canManage ? $t('profiles.orcaCloud.noLogoutPermission') : undefined}
        >
          <LogOut class="w-4 h-4" />
          {$t('profiles.orcaCloud.logout')}
        </Button>
      </div>
    {/if}
    {#if !connected}
      <ConnectFlow
        {mode}
        {authUrl}
        {pastedUrl}
        setPastedUrl={(next) => {
          pastedUrl = next;
        }}
        {pasteError}
        {passwordEmail}
        setPasswordEmail={(next) => {
          passwordEmail = next;
        }}
        {passwordValue}
        setPasswordValue={(next) => {
          passwordValue = next;
        }}
        {passwordError}
        onPickProvider={(provider) => startAuthMutation.mutate(provider)}
        onPickPassword={() => {
          mode = 'password';
          passwordError = null;
        }}
        onSubmitPaste={handleSubmitPaste}
        onSubmitPassword={handleSubmitPassword}
        onBack={resetToPicker}
        isStarting={startAuthMutation.isPending}
        isFinishing={finishAuthMutation.isPending}
        isPasswordLoading={passwordLoginMutation.isPending}
        {canManage}
        t={$t}
      />
    {:else}
      {#if profilesLoading}
        <div class="flex items-center justify-center py-16">
          <Loader2 class="w-8 h-8 text-bambu-green animate-spin" />
        </div>
      {:else}
        {#if profilesError}
          <div class="text-center py-16">
            <p class="text-bambu-gray mb-4">{(profilesError as Error).message}</p>
            <Button onclick={() => refetchProfiles()}>{$t('profiles.orcaCloud.retry')}</Button>
          </div>
        {:else}
          {#if profilesData}
            {#key JSON.stringify(scope)}
              <OrcaCloudProfilesView
                {scope}
                settings={profilesData}
                {lastSyncTime}
                onRefresh={() => refetchProfiles()}
                isRefreshing={profilesRefetching}
                t={$t}
              />
            {/key}
          {/if}
        {/if}
      {/if}
    {/if}
  </div>
{/if}
