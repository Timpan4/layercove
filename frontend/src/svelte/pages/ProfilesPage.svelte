<script lang="ts">
  import {
    Cloud,
    LogOut,
    Loader2,
    SlidersHorizontal,
    Gauge,
    AlertTriangle,
    Layers,
    HardDrive,
  } from '@lucide/svelte';
  import { api } from '../../api/client';
  import { t } from '../i18n';
  import { url } from '../router';
  import { auth, hasPermission } from '../auth.svelte';
  import { showToast } from '../toast.svelte';
  import { createQuery, createMutation, queryClient } from './inventory/query.svelte';
  import { type ProfileTab } from './slicer/profiles';
  import Button from '../Button.svelte';
  import LoginForm from './slicer/LoginForm.svelte';
  import ScrollToTop from './slicer/ScrollToTop.svelte';
  import CloudProfilesView from './slicer/CloudProfilesView.svelte';
  import GuidedCalibration from './GuidedCalibration.svelte';
  import OrcaCloudView from './slicer/OrcaCloudView.svelte';
  import SlicerCatalogAdmin from './slicer/SlicerCatalogAdmin.svelte';
  import KProfilesView from './slicer/KProfilesView.svelte';
  import LocalProfilesView from './slicer/LocalProfilesView.svelte';
  const authLoading = $derived(auth.loading);
  const canUseBambuCloud = $derived(hasPermission('cloud:auth'));
  let selectedTab = $state<ProfileTab>('cloud');
  const searchParams = $derived($url.searchParams);
  function setSearchParams(params: URLSearchParams, options?: { replace?: boolean }) {
    const target = new URL(location.href);
    target.search = params.toString();
    if (options?.replace) history.replaceState(history.state, '', target);
    else history.pushState(null, '', target);
  }
  // Calibration links to ?tab=catalog when a filament profile waits for review.
  const activeTab = $derived(
    searchParams.get('calibration') === 'guided'
      ? 'calibration'
      : searchParams.get('tab') === 'catalog'
        ? 'catalog'
        : selectedTab,
  );
  const setActiveTab = (tab: ProfileTab) => {
    selectedTab = tab;
    if (searchParams.has('calibration') || searchParams.has('tab')) {
      const next = new URLSearchParams(searchParams);
      next.delete('calibration');
      next.delete('variant');
      next.delete('tab');
      setSearchParams(next, { replace: true });
    }
  };
  let lastSyncTime = $state<Date>();
  const statusQuery = createQuery(() => ({
    queryKey: ['cloudStatus'],
    queryFn: api.getCloudStatus,
    enabled: !authLoading && canUseBambuCloud,
  }));
  const { data: status, isLoading: statusLoading } = $derived(statusQuery.current);
  const printersQuery = createQuery(() => ({
    queryKey: ['printers'],
    queryFn: api.getPrinters,
  }));
  const { data: printers = [] } = $derived(printersQuery.current);
  const settingsQuery = createQuery(() => ({
    queryKey: ['cloudSettings'],
    queryFn: () => api.getCloudSettings(),
    enabled: !!status?.is_authenticated,
    retry: false,
    staleTime: 1000 * 60 * 5,
  }));
  const {
    data: settings,
    isLoading: settingsLoading,
    refetch: refetchSettings,
    dataUpdatedAt,
  } = $derived(settingsQuery.current);
  $effect(() => {
    if (dataUpdatedAt) {
      lastSyncTime = new Date(dataUpdatedAt);
    }
  });
  const logoutMutation = createMutation({
    mutationFn: api.cloudLogout,
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['cloudStatus'] });
      queryClient.removeQueries({ queryKey: ['cloudSettings'] });
      showToast($t('profiles.toast.loggedOut'));
    },
  });
  const handleLoginSuccess = () => {
    queryClient.invalidateQueries({ queryKey: ['cloudStatus'] });
  };
</script>

{#if authLoading || statusLoading}
  <div class="p-4 md:p-8 flex items-center justify-center min-h-[400px]">
    <Loader2 class="w-8 h-8 text-bambu-green animate-spin" />
  </div>
{:else}
  <div class="p-4 md:p-8">
    <div class="mb-6">
      <h1 class="text-2xl font-bold text-white flex items-center gap-3">
        <Cloud class="w-7 h-7 text-bambu-green" />
        {$t('profiles.title')}
      </h1>
      <p class="text-bambu-gray mt-1">{$t('profiles.subtitle')}</p>
    </div>
    <div class="flex flex-wrap border-b border-bambu-dark-tertiary mb-6">
      <button
        onclick={() => setActiveTab('cloud')}
        class={`flex items-center gap-2 px-4 py-3 text-sm font-medium transition-colors border-b-2 -mb-px ${
          activeTab === 'cloud'
            ? 'text-bambu-green border-bambu-green'
            : 'text-bambu-gray hover:text-white border-transparent'
        }`}
      >
        <Cloud class="w-4 h-4" />
        {$t('profiles.tabs.bambuCloud')}
      </button>
      <button
        onclick={() => setActiveTab('orca_cloud')}
        class={`flex items-center gap-2 px-4 py-3 text-sm font-medium transition-colors border-b-2 -mb-px ${
          activeTab === 'orca_cloud'
            ? 'text-bambu-green border-bambu-green'
            : 'text-bambu-gray hover:text-white border-transparent'
        }`}
      >
        <Cloud class="w-4 h-4" />
        {$t('profiles.tabs.orcaCloud')}
      </button>
      <button
        onclick={() => setActiveTab('local')}
        class={`flex items-center gap-2 px-4 py-3 text-sm font-medium transition-colors border-b-2 -mb-px ${
          activeTab === 'local'
            ? 'text-bambu-green border-bambu-green'
            : 'text-bambu-gray hover:text-white border-transparent'
        }`}
      >
        <HardDrive class="w-4 h-4" />
        {$t('profiles.tabs.local')}
      </button>
      <button
        onclick={() => setActiveTab('kprofiles')}
        class={`flex items-center gap-2 px-4 py-3 text-sm font-medium transition-colors border-b-2 -mb-px ${
          activeTab === 'kprofiles'
            ? 'text-bambu-green border-bambu-green'
            : 'text-bambu-gray hover:text-white border-transparent'
        }`}
      >
        <Gauge class="w-4 h-4" />
        {$t('profiles.tabs.kprofiles')}
      </button>
      <button
        onclick={() => setActiveTab('catalog')}
        class={`flex items-center gap-2 px-4 py-3 text-sm font-medium transition-colors border-b-2 -mb-px ${
          activeTab === 'catalog'
            ? 'text-bambu-green border-bambu-green'
            : 'text-bambu-gray hover:text-white border-transparent'
        }`}
      >
        <Layers class="w-4 h-4" /> Shared catalog
      </button>
      {#if hasPermission('settings:update')}
        <button
          onclick={() => {
            const next = new URLSearchParams(searchParams);
            next.set('calibration', 'guided');
            setSearchParams(next);
          }}
          class={`flex items-center gap-2 px-4 py-3 text-sm font-medium border-b-2 -mb-px ${activeTab === 'calibration' ? 'text-bambu-green border-bambu-green' : 'text-bambu-gray hover:text-white border-transparent'}`}
        >
          <SlidersHorizontal class="w-4 h-4" /> Calibration
        </button>
      {/if}
    </div>
    {#if activeTab === 'calibration'}
      <GuidedCalibration {printers} />
    {/if}
    {#if activeTab === 'cloud' && !canUseBambuCloud}
      <div class="text-center py-16">
        <AlertTriangle class="w-10 h-10 text-bambu-gray-dark mx-auto mb-3" />
        <p class="text-bambu-gray">{$t('groups.noPermission')}</p>
      </div>
    {/if}
    {#if activeTab === 'cloud' && canUseBambuCloud}
      {#if status?.is_authenticated}
        <div
          class="flex items-center justify-between p-3 mb-6 bg-bambu-dark rounded-lg border border-bambu-dark-tertiary"
        >
          <div class="flex items-center gap-3">
            <div class="w-2 h-2 rounded-full bg-bambu-green animate-pulse"></div>
            <span class="text-sm text-bambu-gray">
              {$t('profiles.connectedAs')} <span class="text-white">{status.email}</span>
              {#if status.region}
                <span class="ml-2 px-2 py-0.5 text-xs rounded bg-bambu-dark-tertiary text-bambu-gray">
                  {status.region === 'china'
                    ? $t('profiles.login.regionChina')
                    : $t('profiles.login.regionGlobal')}
                </span>
              {/if}
            </span>
          </div>
          <Button
            variant="secondary"
            size="sm"
            onclick={() => logoutMutation.mutate()}
            disabled={logoutMutation.isPending || !hasPermission('cloud:auth')}
            title={!hasPermission('cloud:auth') ? $t('profiles.noLogoutPermission') : undefined}
          >
            <LogOut class="w-4 h-4" />
            {$t('profiles.logout')}
          </Button>
        </div>
      {/if}
      {#if !status?.is_authenticated}
        <LoginForm onSuccess={handleLoginSuccess} t={$t} />
      {:else}
        {#if settingsLoading}
          <div class="flex items-center justify-center py-16">
            <Loader2 class="w-8 h-8 text-bambu-green animate-spin" />
          </div>
        {:else}
          {#if settings}
            <CloudProfilesView
              {settings}
              {lastSyncTime}
              onRefresh={() => refetchSettings()}
              isRefreshing={settingsLoading}
              {printers}
              {hasPermission}
              t={$t}
            />
          {:else}
            <div class="text-center py-16">
              <p class="text-bambu-gray mb-4">{$t('profiles.failedToLoad')}</p>
              <Button onclick={() => refetchSettings()}>{$t('profiles.retry')}</Button>
            </div>
          {/if}
        {/if}
      {/if}
    {/if}
    {#if activeTab === 'orca_cloud'}
      <OrcaCloudView />
    {/if}
    {#if activeTab === 'local'}
      <LocalProfilesView />
    {/if}
    {#if activeTab === 'kprofiles'}
      <KProfilesView />
    {/if}
    {#if activeTab === 'catalog'}
      <SlicerCatalogAdmin />
    {/if}
    <ScrollToTop />
  </div>
{/if}
