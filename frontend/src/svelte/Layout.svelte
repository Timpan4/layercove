<script lang="ts">
  import { onMount, untrack, type Snippet } from 'svelte';
  import { MediaQuery } from 'svelte/reactivity';
  import {
    Sun,
    Monitor,
    Moon,
    Menu,
    X,
    Info,
    LogOut,
    Keyboard,
    ChevronLeft,
    ChevronRight,
    Key,
    ArrowUpCircle,
    ShieldAlert,
    Bug,
    Download,
    TriangleAlert,
  } from '@lucide/svelte';
  import { api, pendingUploadsApi, supportApi } from '../api/client';
  import { queryKeys } from '../api/queryKeys';
  import { parseUTCDate } from '../utils/date';
  import {
    getSidebarOrder,
    getHiddenSidebarSystemItemIds,
    SIDEBAR_LAYOUT_CHANGED_EVENT,
  } from '../utils/sidebarLayout';
  import { preferences, tabStorage } from '../utils/browserStorage';
  import { containFocus } from './focus';
  import { defaultNavItems, notificationsAvailable } from './pages/settings/navigation';
  import { getIconByName } from './pages/settings/icons';
  import { createQueries, createQuery } from './pages/fleet/queries.svelte';
  import { applyDefaults, defaultOrder, navPermissions } from './sidebar';
  import { auth, hasPermission, hasAnyPermission, logout } from './auth.svelte';
  import { theme, toggleMode, setTheme } from './theme.svelte';
  import { showToast } from './toast.svelte';
  import { checkSponsorPrompt } from './sponsor';
  import { t } from './i18n';
  import { navigate, routePath, validExternalLink, url } from './router';
  import Shortcuts from './Shortcuts.svelte';
  import ChangePassword from './ChangePassword.svelte';
  import BugReport from './BugReport.svelte';
  import Modal from './Modal.svelte';
  import Switchbar from './Switchbar.svelte';
  import UnknownSpool from './UnknownSpool.svelte';

  let { children }: { children: Snippet } = $props();
  const phone = new MediaQuery('(max-width: 1143px)');
  const button =
    'p-2 rounded-lg hover:bg-bambu-dark-tertiary transition-colors text-bambu-gray-light hover:text-white';
  let path = $derived(routePath($url.pathname));
  let workbench = $derived(path === '/slicer/workbench');
  let preference = $state(preferences.getItem('sidebarExpanded') !== 'false');
  let workbenchExpanded = $state(false);
  let expanded = $derived(phone.current || (workbench ? workbenchExpanded : preference));
  let drawer = $state(false);
  let sidebar = $state<HTMLElement>();
  let opener = $state<HTMLButtonElement>();
  let shortcuts = $state(false);
  let changePassword = $state(false);
  let plate = $state<string | null>(null);
  let order = $state(getSidebarOrder(defaultOrder));
  let hidden = $state(getHiddenSidebarSystemItemIds());
  let dismissed = $state(tabStorage.getItem('dismissedUpdateVersion'));
  let ThemeIcon = $derived({ dark: Sun, light: Monitor, system: Moon }[theme.mode]);
  let themeTitle = $derived(
    $t({ dark: 'nav.switchToLight', light: 'nav.switchToSystem', system: 'nav.switchToDark' }[theme.mode]),
  );

  const version = createQuery(() => ({
    queryKey: ['version'],
    queryFn: api.getVersion,
    staleTime: Infinity,
  }));
  const defaults = createQuery(() => ({
    queryKey: ['default-sidebar-order'],
    queryFn: api.getDefaultSidebarOrder,
    staleTime: 300000,
  }));
  const advanced = createQuery(() => ({
    queryKey: ['advancedAuthStatus'],
    queryFn: api.getAdvancedAuthStatus,
    enabled: auth.authEnabled,
    staleTime: 300000,
  }));
  const links = createQuery(() => ({ queryKey: ['external-links'], queryFn: api.getExternalLinks }));
  const switches = createQuery(() => ({
    queryKey: ['smart-plugs'],
    queryFn: api.getSmartPlugs,
    staleTime: 30000,
  }));
  const plugs = $derived(switches.current.data?.filter((p) => p.show_in_switchbar) ?? []);
  const updates = createQuery(() => ({
    queryKey: ['updateCheck'],
    queryFn: api.checkForUpdates,
    enabled: !!theme.settings && theme.settings.check_updates !== false,
    staleTime: 3600000,
    refetchInterval: 3600000,
  }));
  const debug = createQuery(() => ({
    queryKey: ['debugLogging'],
    queryFn: supportApi.getDebugLoggingState,
    refetchInterval: 60000,
  }));
  const warnings = createQuery(() => ({
    queryKey: ['developer-mode-warnings'],
    queryFn: api.getDeveloperModeWarnings,
    refetchInterval: 30000,
  }));
  const debugLoggingState = $derived(debug.current.data);
  const devModeWarnings = $derived(warnings.current.data);
  const updateCheck = $derived(updates.current.data);
  const showUpdateBanner = $derived(
    updateCheck?.update_available &&
      updateCheck.latest_version &&
      !updateCheck.is_ha_addon &&
      updateCheck.latest_version !== dismissed,
  );
  let debugDuration = $state<number | null>(null);
  $effect(() => {
    const start =
      debugLoggingState?.enabled &&
      debugLoggingState.enabled_at &&
      parseUTCDate(debugLoggingState.enabled_at);
    if (!start) {
      debugDuration = null;
      return;
    }
    function update(started: Date) {
      debugDuration = Math.floor((Date.now() - started.getTime()) / 1000);
    }
    update(start);
    const timer = setInterval(update, 1000, start);
    return () => clearInterval(timer);
  });

  function dismissUpdateBanner() {
    if (!updateCheck?.latest_version) return;
    dismissed = updateCheck.latest_version;
    tabStorage.setItem('dismissedUpdateVersion', dismissed);
  }

  const queue = createQuery(() => ({
    queryKey: ['queue', 'pending'],
    queryFn: () => api.getQueue(undefined, 'pending'),
    refetchInterval: 5000,
    staleTime: 5000,
    enabled: !auth.authEnabled || hasAnyPermission('queue:read', 'queue:read_own', 'queue:read_all'),
  }));
  const pending = createQuery(() => ({
    queryKey: ['pending-uploads', 'count'],
    queryFn: pendingUploadsApi.getCount,
    refetchInterval: 5000,
    staleTime: 5000,
    enabled: !auth.authEnabled || hasAnyPermission('archives:read', 'archives:read_own', 'archives:read_all'),
  }));
  const statuses = createQueries(() => {
    const ids = new Set((queue.data ?? []).flatMap((item) => (item.printer_id ? [item.printer_id] : [])));
    return Array.from(ids, (id) => ({
      queryKey: queryKeys.printerStatus(id),
      queryFn: () => api.getPrinterStatus(id),
      staleTime: 30000,
    }));
  });
  const needsClearPlate = $derived(statuses.current.some((result) => result.data?.awaiting_plate_clear));

  function readOrder() {
    order = getSidebarOrder(defaultOrder);
    hidden = getHiddenSidebarSystemItemIds();
  }

  $effect(() => {
    const raw = defaults.current.data?.default_sidebar_order;
    if (raw) applyDefaults(raw, auth.user?.id);
  });
  $effect(() => {
    if (theme.settings) void checkSponsorPrompt(theme.settings.currency ?? 'EUR');
  });

  const items = $derived.by(() => {
    const internal = defaultNavItems
      .filter((item) => {
        if (hidden.includes(item.id)) return false;
        const permissions = navPermissions.get(item.id);
        const permitted = !permissions || hasAnyPermission(...permissions);
        if (item.id !== 'notifications') return permitted;
        return notificationsAvailable(auth.authEnabled, advanced.current.data?.advanced_auth_enabled,
          theme.settings?.user_notifications_enabled, permitted);
      })
      .map((item) => ({
        id: item.id,
        href: item.to,
        icon: item.icon,
        label: $t(item.labelKey),
        external: false,
        newTab: false,
        image: null,
      }));
    const external = (links.current.data ?? []).filter((link) => validExternalLink(link.url)).map((link) => ({
      id: 'ext-' + link.id,
      label: link.name,
      icon: getIconByName(link.icon),
      href: link.open_in_new_tab ? link.url : '/external/' + link.id,
      external: true,
      newTab: link.open_in_new_tab,
      image: link.custom_icon ? api.getExternalLinkIconUrl(link.id) : null,
    }));
    const all = new Map([...internal, ...external].map((item) => [item.id, item]));
    return Array.from(new Set([...order, ...all.keys()])).flatMap((id) => {
      const item = all.get(id);
      return item ? [item] : [];
    });
  });

  function closeDrawer() {
    drawer = false;
    queueMicrotask(() => opener?.focus());
  }

  $effect(() => {
    if (!workbench) workbenchExpanded = false;
  });

  $effect.pre(() => {
    if (phone.current) {
      // Check before inert is applied. A resize must not steal focus from the page.
      void path;
      untrack(() => {
        if (drawer || sidebar?.contains(document.activeElement)) closeDrawer();
      });
    } else drawer = false;
  });

  $effect(() => {
    if (phone.current && drawer && sidebar) return containFocus(sidebar, closeDrawer, opener, sidebar);
  });

  function toggleExpanded() {
    if (workbench) workbenchExpanded = !workbenchExpanded;
    else {
      preference = !preference;
      preferences.setItem('sidebarExpanded', String(preference));
    }
  }

  function keydown(event: KeyboardEvent) {
    if (event.defaultPrevented || document.querySelector('[aria-modal="true"],dialog[open]')) return;
    if (drawer && event.key === 'Escape') return;
    const target = event.target;
    if (
      target instanceof HTMLElement &&
      (target.matches('input,textarea,select') || target.isContentEditable)
    )
      return;
    if (event.altKey || event.metaKey || event.ctrlKey) return;
    if (event.key === '?') {
      event.preventDefault();
      shortcuts = true;
    } else if (/^[1-9]$/.test(event.key)) {
      const item = items[Number(event.key) - 1];
      if (!item) return;
      event.preventDefault();
      if (item.newTab) window.open(item.href, '_blank', 'noopener,noreferrer');
      else navigate(item.href);
    }
  }

  interface InstallPrompt extends Event {
    prompt(): Promise<void>;
    userChoice: Promise<{ outcome: string }>;
  }
  let install = $state.raw<InstallPrompt>();
  async function installApp() {
    if (!install) return;
    const prompt = install;
    install = undefined;
    try {
      await prompt.prompt();
      if ((await prompt.userChoice).outcome === 'accepted') showToast($t('nav.installAppSuccess'));
    } catch (error) {
      showToast(error instanceof Error ? error.message : $t('common.errorLoading'), 'error');
    }
  }

  onMount(() => {
    const controller = new AbortController();
    const options = { signal: controller.signal };
    window.addEventListener(SIDEBAR_LAYOUT_CHANGED_EVENT, readOrder, options);
    window.addEventListener('storage', readOrder, options);
    window.addEventListener(
      'layercove:queue-updated',
      () => {
        if (queue.current.isEnabled) void queue.current.refetch();
      },
      options,
    );
    window.addEventListener(
      'plate-not-empty',
      (event) => {
        if (event instanceof CustomEvent && hasPermission('printers:control'))
          plate = event.detail.printer_name ?? '';
      },
      options,
    );
    window.addEventListener(
      'beforeinstallprompt',
      (event) => {
        event.preventDefault();
        // This Chromium event is not included in the standard DOM typings.
        install = event as InstallPrompt;
      },
      options,
    );
    window.addEventListener(
      'appinstalled',
      () => {
        install = undefined;
      },
      options,
    );
    return () => controller.abort();
  });
</script>

<svelte:document onkeydown={keydown} />

<div class="flex min-h-screen">
  {#if phone.current}
    <header inert={drawer}
      class="fixed top-0 left-0 right-0 z-40 h-14 bg-bambu-dark-secondary border-b border-bambu-dark-tertiary flex items-center px-4"
    >
      <button
        bind:this={opener}
        onclick={() => (drawer = true)}
        class="p-2 -ml-2 rounded-lg hover:bg-bambu-dark-tertiary transition-colors"
        aria-label="Open menu"
        aria-expanded={drawer}
        aria-controls="sidebar-navigation"
      >
        <Menu class="w-6 h-6 text-white" />
      </button>
      <img src={theme.wordmark} alt="LayerCove" class="h-8 ml-3" />
      {#if path === '/' && !drawer}
        <button onclick={toggleMode} class="ml-auto p-3 rounded-lg hover:bg-bambu-dark-tertiary" title={themeTitle}>
          <ThemeIcon class="w-5 h-5" />
        </button>
      {/if}
    </header>
    {#if drawer}
      <button
        type="button"
        aria-label={$t('common.close')}
        tabindex="-1"
        class="fixed inset-0 bg-black/60 z-40 transition-opacity"
        onmousedown={(event) => event.preventDefault()}
        onclick={closeDrawer}
      ></button>
    {/if}
  {/if}
  <aside
    bind:this={sidebar}
    id="sidebar-navigation"
    tabindex="-1"
    inert={phone.current && !drawer}
    class={[
      'fixed inset-y-0 left-0 bg-bambu-dark-secondary border-r border-bambu-dark-tertiary flex flex-col transition-all duration-300',
      phone.current
        ? ['z-50 w-72 transform', drawer ? 'translate-x-0' : '-translate-x-full']
        : ['z-30', expanded ? 'w-64' : 'w-16'],
    ]}
  >
    <div
      class={[
        'border-b border-bambu-dark-tertiary flex items-center justify-center',
        expanded ? 'p-4' : 'p-2',
      ]}
    >
      <img
        src={expanded
          ? theme.wordmark
          : theme.resolvedMode === 'dark'
            ? '/img/layercove-mark-light.svg'
            : '/img/layercove-mark-dark.svg'}
        alt="LayerCove"
        class={expanded ? 'h-16 w-auto' : 'h-8 w-8'}
      />
    </div>
    <nav class="flex-1 p-2 overflow-y-auto">
      <ul class="space-y-2">
        {#each items as item (item.id)}
          {@const active = path === item.href || (item.href !== '/' && path.startsWith(item.href + '/'))}
          {@const badge =
            item.id === 'queue' ? queue.data?.length : item.id === 'archives' ? pending.data?.count : 0}
          <li>
            <a
              href={item.href}
              target={item.newTab ? '_blank' : undefined}
              rel={item.newTab ? 'noopener noreferrer' : undefined}
              aria-current={active ? 'page' : undefined}
              title={expanded ? undefined : item.label}
              onclick={() => {
                if (phone.current) closeDrawer();
              }}
              class={[
                'flex items-center py-3 rounded-lg transition-colors group',
                expanded ? 'gap-3 px-4' : 'justify-center px-2',
                active
                  ? 'bg-bambu-green text-white'
                  : 'text-bambu-gray-light hover:bg-bambu-dark-tertiary hover:text-white',
              ]}
            >
              <div class="relative" aria-hidden="true">
                {#if item.image}<img src={item.image} alt="" class="w-5 h-5 flex-shrink-0" />
                {:else}<item.icon class="w-5 h-5 flex-shrink-0" />{/if}
                {#if item.id === 'printers' && needsClearPlate}
                  <span
                    class="absolute -top-0.5 -right-0.5 w-2.5 h-2.5 bg-yellow-500 rounded-full border-2 border-bambu-dark-secondary"
                  ></span>
                {/if}
                {#if badge}
                  <span
                    class={[
                      'absolute -top-1.5 -right-1.5 min-w-[18px] h-[18px] px-1 flex items-center justify-center text-[10px] font-bold rounded-full',
                      item.id === 'archives' ? 'bg-blue-500 text-white' : 'bg-yellow-500 text-black',
                    ]}
                  >
                    {badge > 99 ? '99+' : badge}
                  </span>
                {/if}
              </div>
              <span class:sr-only={!expanded}>{item.label}</span>
            </a>
          </li>
        {/each}
      </ul>
    </nav>
    {#if !phone.current}
      <button
        onclick={toggleExpanded}
        title={$t(expanded ? 'nav.collapseSidebar' : 'nav.expandSidebar')}
        class={[button, 'mx-2 mb-2 flex items-center justify-center']}
      >
        {#if expanded}<ChevronLeft class="w-5 h-5" />{:else}<ChevronRight class="w-5 h-5" />{/if}
      </button>
    {/if}
    <div class="flex-shrink-0 p-2 border-t border-bambu-dark-tertiary">
      <div
        class={expanded
          ? 'flex flex-col gap-2 px-2'
          : 'flex flex-col items-center gap-1 overflow-y-auto max-h-[50vh]'}
      >
        {#if !expanded && updateCheck?.update_available}
          <a
            class={[button, 'text-bambu-green']}
            href={'/settings'}
            title={$t('nav.updateAvailable', { version: updateCheck.latest_version })}
          >
            <ArrowUpCircle class="w-5 h-5" />
          </a>
        {/if}
        <div class={expanded ? 'flex items-center justify-center gap-1 flex-wrap' : 'contents'}>
          {#if plugs.length}<Switchbar {plugs} />{/if}
          {#if hasPermission('system:read')}
            <a
              href={'/system'}
              class={[button, path === '/system' && 'text-bambu-green']}
              title={$t('nav.system')}
            >
              <Info class="w-5 h-5" />
            </a>
          {:else}
            <span
              class="p-2 rounded-lg text-bambu-gray/50 cursor-not-allowed"
              title="You do not have permission to view system information"
            >
              <Info class="w-5 h-5" />
            </span>
          {/if}
          {#if install}
            <button onclick={installApp} class={button} title={$t('nav.installApp')}>
              <Download class="w-5 h-5" />
            </button>
          {/if}
          <a
            href="https://github.com/Timpan4/layercove"
            target="_blank"
            rel="noopener noreferrer"
            class={button}
            title={$t('nav.viewOnGithub')}
          >
            <!-- GitHub icon from Lucide 0.555 (ISC), removed from newer icon sets. -->
            <svg
              class="w-5 h-5"
              aria-hidden="true"
              viewBox="0 0 24 24"
              fill="none"
              stroke="currentColor"
              stroke-width="2"
              stroke-linecap="round"
              stroke-linejoin="round"
            >
              <path
                d="M15 22v-4a4.8 4.8 0 0 0-1-3.5c3 0 6-2 6-5.5.08-1.25-.27-2.48-1-3.5.28-1.15.28-2.35 0-3.5 0 0-1 0-3 1.5-2.64-.5-5.36-.5-8 0C6 2 5 2 5 2c-.3 1.15-.3 2.35 0 3.5A5.403 5.403 0 0 0 4 9c0 3.5 3 5.5 6 5.5-.39.49-.68 1.05-.85 1.65-.17.6-.22 1.23-.15 1.85v4"
              />
              <path d="M9 18c-4.51 2-5-2-7-2" />
            </svg>
          </a>
          <button onclick={() => (shortcuts = true)} class={button} title={$t('nav.keyboardShortcuts')}>
            <Keyboard class="w-5 h-5" />
          </button>
          {#if path !== '/' || !expanded}
            <button onclick={toggleMode} class={button} title={themeTitle}>
              <ThemeIcon class="w-5 h-5" />
            </button>
          {/if}
          {#if auth.authEnabled && auth.user}
            <button onclick={() => (changePassword = true)} class={button} title={$t('changePassword.title')}>
              <Key class="w-5 h-5" />
            </button>
            <button onclick={logout} class={button} title={$t('nav.logout', 'Logout')}>
              <LogOut class="w-5 h-5" />
            </button>
          {/if}
        </div>
        {#if expanded}
          {#if path === '/'}
            <div class="flex rounded-xl bg-bambu-dark-tertiary p-1">
              {#each (['light', 'dark', 'system'] as const) as value}
                {@const Icon = { light: Sun, dark: Moon, system: Monitor }[value]}
                <button aria-pressed={theme.mode === value} onclick={() => setTheme(value)}
                  title={$t({ light: 'nav.switchToLight', dark: 'nav.switchToDark', system: 'nav.switchToSystem' }[value])}
                  class={`flex-1 rounded-lg grid place-items-center py-2.5 ${theme.mode === value
                    ? 'bg-bambu-dark-secondary text-white shadow-sm' : 'text-bambu-gray-light hover:text-white'}`}>
                  <Icon class="w-5 h-5" />
                </button>
              {/each}
            </div>
          {/if}
          <div class="flex items-center justify-center gap-2">
            <span class="text-sm text-bambu-gray">v{version.current.data?.version || '...'}</span>
            {#if updateCheck?.update_available}
              <a
                href={'/settings'}
                class="flex items-center gap-1 text-xs text-bambu-green hover:text-bambu-green/80 transition-colors"
                title={$t('nav.updateAvailable', { version: updateCheck.latest_version })}
              >
                <ArrowUpCircle class="w-4 h-4" /> <span>{$t('nav.update')}</span>
              </a>
            {/if}
          </div>
        {/if}
      </div>
    </div>
  </aside>

  <main inert={phone.current && drawer}
    class={[
      'flex-1 bg-bambu-dark overflow-auto transition-all duration-300',
      phone.current ? 'mt-14' : expanded ? 'ml-64' : 'ml-16',
    ]}
  >
    {#if debugLoggingState?.enabled}
      <div
        class="bg-amber-100 dark:bg-amber-500/20 border-b border-amber-300 dark:border-amber-500/30 px-4 py-2 flex items-center justify-between"
      >
        <div class="flex items-center gap-2 text-sm">
          <Bug class="w-4 h-4 text-amber-500 animate-pulse" />
          <span class="text-amber-800 dark:text-amber-200">
            {$t('support.debugLoggingActive', { defaultValue: 'Debug logging is active' })}
            {#if debugDuration !== null}
              <span class="text-amber-700/80 dark:text-amber-300/70 ml-2">
                ({Math.floor(debugDuration / 60)}m {debugDuration % 60}s)
              </span>
            {/if}
          </span>
          <button
            onclick={() => navigate('/system')}
            class="text-amber-700 dark:text-amber-400 hover:text-amber-900 dark:hover:text-amber-300 font-medium underline ml-2"
          >
            {$t('support.manageLogs', { defaultValue: 'Manage' })}
          </button>
        </div>
      </div>
    {/if}
    {#if devModeWarnings && devModeWarnings.length > 0}
      <div
        class="bg-orange-100 dark:bg-orange-500/20 border-b border-orange-300 dark:border-orange-500/30 px-4 py-2 flex items-center justify-between"
      >
        <div class="flex items-center gap-2 text-sm">
          <ShieldAlert class="w-4 h-4 text-orange-500" />
          <span class="text-orange-800 dark:text-orange-200">
            {$t('printers.developerModeWarning', {
              names: devModeWarnings.map((w) => w.name).join(', '),
              defaultValue: `Developer LAN mode is not enabled on: ${devModeWarnings.map((w) => w.name).join(', ')}. Some features may not work.`,
            })}
          </span>
          <a
            href="https://wiki.bambulab.com/en/knowledge-sharing/enable-developer-mode"
            target="_blank"
            rel="noopener noreferrer"
            class="text-orange-700 dark:text-orange-400 hover:text-orange-900 dark:hover:text-orange-300 font-medium underline ml-2"
          >
            {$t('printers.howToEnable', { defaultValue: 'How to enable' })}
          </a>
        </div>
      </div>
    {/if}

    {#if showUpdateBanner}
      <div
        class="bg-bambu-green/20 border-b border-bambu-green/30 px-4 py-2 flex items-center justify-between"
      >
        <div class="flex items-center gap-2 text-sm">
          <ArrowUpCircle class="w-4 h-4 text-bambu-green" />
          <span>
            {$t('nav.updateAvailableBanner', {
              version: updateCheck?.latest_version,
              defaultValue: `Version ${updateCheck?.latest_version} is available!`,
            })}
          </span>
          <button
            onclick={() => navigate('/settings')}
            class="text-bambu-green hover:text-bambu-green/80 font-medium underline"
          >
            {$t('nav.viewUpdate', { defaultValue: 'View update' })}
          </button>
        </div>
        <button
          onclick={dismissUpdateBanner}
          class="p-1 hover:bg-bambu-dark-tertiary rounded transition-colors"
          title={$t('common.dismiss', { defaultValue: 'Dismiss' })}
        >
          <X class="w-4 h-4" />
        </button>
      </div>
    {/if}
    {@render children()}
  </main>

  {#if shortcuts}<Shortcuts {items} close={() => (shortcuts = false)} />{/if}
  {#if changePassword}<ChangePassword close={() => (changePassword = false)} />{/if}
  {#if plate !== null}
    <Modal label={$t('plateAlert.title')} close={() => (plate = null)} class="border-2 border-yellow-500">
      <div class="p-6 text-center">
        <div class="w-16 h-16 mx-auto mb-4 rounded-full bg-yellow-500/20 flex items-center justify-center">
          <TriangleAlert class="w-10 h-10 text-yellow-500" />
        </div>
        <h2 class="text-xl font-bold text-yellow-700 dark:text-yellow-400 mb-2">{$t('plateAlert.title')}</h2>
        <p class="text-lg text-white mb-2">{plate}</p>
        <p class="text-bambu-gray mb-6">{$t('plateAlert.message')}</p>
        <button
          onclick={() => (plate = null)}
          class="w-full py-3 px-6 bg-yellow-500 hover:bg-yellow-600 text-black font-semibold rounded-lg transition-colors"
        >
          {$t('plateAlert.understand')}
        </button>
      </div>
    </Modal>
  {/if}
  <UnknownSpool />
  <BugReport inHeader={workbench && phone.current && !drawer} />
</div>
