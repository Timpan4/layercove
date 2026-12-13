<script lang="ts">
  import { onMount, type Component } from 'svelte';
  import { api, getAuthSessionGeneration, subscribeAuthSession } from '../api/client';
  import { setColorCatalog } from '../utils/colors';
  import { preferences } from '../utils/browserStorage';
  import { notificationsAvailable } from './pages/settings/navigation';
  import { createQuery } from './pages/fleet/queries.svelte';
  import { auth, startAuth, refreshAuth, hasAnyPermission, hasPermission } from './auth.svelte';
  import { internalPath, matchRoute, navigate, redirects, routeAllowed, routePath, startRouter, url } from './router';
  import { syncTheme, theme } from './theme.svelte';
  import { t } from './i18n';
  import { connectFleet, syncMediaTokens } from './pages/fleet/live.svelte';
  import SliceJobAlerts from './pages/dispatch/SliceJobAlerts.svelte';
  import Layout from './Layout.svelte';
  import Button from './Button.svelte';
  import LoginPage from './LoginPage.svelte';
  import SetupPage from './SetupPage.svelte';
  import Toasts from './Toasts.svelte';

  const pages = import.meta.glob<Component>('./pages/*.svelte', { import: 'default' });
  if (import.meta.env.DEV) {
    pages['./pages/PrintersPagePrototype.svelte'] = () =>
      import('./pages/fleet/PrintersPrototypeDemo.svelte').then((module) => module.default);
  }
  let session = $state(getAuthSessionGeneration());
  let path = $derived(routePath($url.pathname));
  let route = $derived(matchRoute(path));
  let standalone = $derived(route?.layout === 'standalone');
  let kiosk = $derived(route?.layout === 'kiosk');
  let protectedLayout = $derived(auth.ready && !standalone && (auth.authEnabled || !auth.requiresSetup));
  const loadCatalog = $derived(auth.ready && path !== '/login');
  let defaultViewChecked = $state(false);
  const savedView = internalPath(preferences.getItem('defaultView'));
  const savedRoute = savedView && routePath(new URL(savedView, location.origin).pathname);
  const wantsNotifications = $derived(path === '/notifications' ||
    (path === '/' && !defaultViewChecked && savedRoute === '/notifications'));
  const advanced = createQuery(() => ({
    queryKey: ['advancedAuthStatus'],
    queryFn: api.getAdvancedAuthStatus,
    enabled: protectedLayout && wantsNotifications && auth.authEnabled && hasPermission('notifications:user_email'),
    staleTime: 300000,
  }));
  const checkingNotifications = $derived(wantsNotifications && auth.authEnabled &&
    hasPermission('notifications:user_email') && (!theme.settingsReady || advanced.current.isLoading));
  const canNotify = $derived(notificationsAvailable(auth.authEnabled, advanced.current.data?.advanced_auth_enabled,
    theme.settings?.user_notifications_enabled, hasPermission('notifications:user_email')));

  onMount(startRouter);
  onMount(startAuth);
  onMount(() =>
    subscribeAuthSession(() => {
      session = getAuthSessionGeneration();
    }),
  );
  syncTheme(() => session);
  syncMediaTokens();

  $effect(() => {
    if (!protectedLayout) return;
    void session;
    return connectFleet();
  });

  $effect(() => {
    if (!loadCatalog) return;
    const generation = session;
    void api
      .getColorNameMap()
      .then((result) => {
        if (result?.colors && generation === getAuthSessionGeneration()) setColorCatalog(result.colors);
      })
      .catch(() => {
        // The color utilities fall back to local color names for offline use.
      });
  });

  // Standalone embeds and login must work even when auth/status is delayed.
  // Never mount a protected page while resolving a redirect or checking access.
  let redirect = $derived.by(() => {
    if (auth.loading || auth.authUnavailable) return;
    if (path === '/setup') return auth.authEnabled ? '/login' : undefined;
    if (standalone && path !== '/login') return;
    if (!auth.authEnabled && auth.requiresSetup) return '/setup';
    if (path === '/login') return;
    if (!auth.ready) return '/login';
    if (route && !routeAllowed(path, hasAnyPermission)) return '/';
    if (path === '/notifications' && !checkingNotifications && !canNotify) return '/';
    return redirects.get(path);
  });

  $effect(() => {
    if (redirect) {
      const from =
        redirect === '/login' && path !== '/setup' ? { from: path + $url.search + $url.hash } : null;
      navigate(redirect, true, from);
    } else if (protectedLayout && !kiosk && !defaultViewChecked && !checkingNotifications) {
      defaultViewChecked = true;
      if (path === '/' && savedRoute && savedView && savedRoute !== '/' &&
          routeAllowed(savedRoute, hasAnyPermission) && (savedRoute !== '/notifications' || canNotify)) {
        navigate(savedView, true);
      }
    }
  });

  let loader = $derived(route && pages['./pages/' + route.page + '.svelte']);
  let loaded = $derived(loader?.());
</script>

{#snippet page()}
  {#key path}
    {#if loaded}
      {#await loaded}
        <div class="p-6" role="status">{$t('common.loading')}</div>
      {:then Page}
        <Page />
      {:catch error}
        <div class="p-6 space-y-3" role="alert">
          <p>{$t('common.errorLoading')}</p>
          <p class="text-sm break-words">{error instanceof Error ? error.message : String(error)}</p>
          <Button onclick={() => (loaded = loader?.())}>{$t('common.retry')}</Button>
        </div>
      {/await}
    {:else}
      <div class="p-6 space-y-3" role="alert">
        <p>{$t('common.errorLoading')}</p>
        <a href={'/'} class="text-bambu-green underline">{$t('nav.printers')}</a>
      </div>
    {/if}
  {/key}
{/snippet}

<svelte:boundary>
  {#if path === '/login'}
    <LoginPage />
  {:else if standalone && path !== '/setup'}
    {@render page()}
  {:else if auth.loading || redirect || (auth.ready && checkingNotifications)}
    <div role="status" class="min-h-screen flex items-center justify-center">{$t('common.loading')}</div>
  {:else if auth.authUnavailable}
    <div role="alert" class="min-h-screen flex flex-col items-center justify-center gap-4 p-4">
      <p>{$t('common.errorLoading')}</p>
      <Button onclick={refreshAuth}>{$t('common.retry')}</Button>
    </div>
  {:else if path === '/setup'}
    <SetupPage />
  {:else if protectedLayout}
    {#key session}
      {#if kiosk}
        {#await import('./KioskLayout.svelte')}
          <div class="p-6" role="status">{$t('common.loading')}</div>
        {:then { default: KioskLayout }}
          <KioskLayout>{@render page()}</KioskLayout>
        {:catch}
          <div role="alert" class="p-6 space-y-3">
            <p>{$t('common.errorLoading')}</p>
            <Button onclick={() => location.reload()}>{$t('common.retry')}</Button>
          </div>
        {/await}
      {:else}
        <Layout>{@render page()}</Layout>
      {/if}
      <SliceJobAlerts />
    {/key}
  {/if}
  <Toasts suppressed={kiosk && protectedLayout} />
  {#snippet failed(error, reset)}
    <div role="alert" class="p-6 min-h-screen bg-zinc-900 text-red-500 font-mono">
      <h1 class="text-xl mb-3">UI Crash</h1>
      <pre class="whitespace-pre-wrap">{error instanceof Error ? error.message : String(error)}</pre>
      <Button onclick={reset}>{$t('common.retry')}</Button>
    </div>
  {/snippet}
</svelte:boundary>
