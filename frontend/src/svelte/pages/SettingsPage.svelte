<script lang="ts">
  import { queryKeys } from '../../api/queryKeys';
  import {
    Loader2,
    Plus,
    Plug,
    AlertTriangle,
    RotateCcw,
    Bell,
    RefreshCw,
    ExternalLink,
    Globe,
    Droplets,
    Thermometer,
    FileText,
    Edit2,
    Send,
    CheckCircle,
    XCircle,
    History,
    Trash2,
    Zap,
    TrendingUp,
    Calendar,
    DollarSign,
    Power,
    PowerOff,
    Key,
    Copy,
    Database,
    X,
    Shield,
    Printer,
    Cylinder,
    Wifi,
    Home,
    Video,
    Users,
    Lock,
    Unlock,
    ChevronDown,
    Save,
    Mail,
    Flame,
    Layers,
    ListOrdered,
    Code,
    Search,
    Scale,
    Settings as SettingsIcon,
    ScanEye,
    Cog,
    QrCode,
    Workflow,
  } from '@lucide/svelte';
  import { api } from '../../api/client';
  import { formatDateOnly } from '../../utils/date';
  import { getCurrencySymbol, SUPPORTED_CURRENCIES } from '../../utils/currency';
  import { checkPasswordComplexity } from '../../utils/password';
  import { PRESET_CATEGORIES, parsePresetTriple } from '../../utils/temperatureFanPresets';
  import {
    type APIKey,
    type AppSettings,
    type SmartPlug,
    type SmartPlugStatus,
    type NotificationProvider,
    type NotificationTemplate,
    type GitHubBackupStatus,
    type CloudAuthStatus,
    type UserCreate,
    type UserUpdate,
    type UserResponse,
    type StorageUsageResponse,
  } from '../../api/client';
  import {
    normalizeSettingsDraft,
    settingsDraftPersistence,
    hasSettingsDraftChanges,
    updateSettingsDraft,
  } from '../../domain/settingsDraft';
  import { virtualPrinterApi, spoolbuddyApi } from '../../api/client';
  import { defaultNavItems, getDefaultView, setDefaultView } from './settings/navigation';
  import i18n, { availableLanguages } from '../../i18n';
  import { Palette } from '@lucide/svelte';
  import { getSettingsSearchEntries } from '../../lib/settingsSearch';
  import { type UsersSubTab } from '../../lib/settingsSearch';
  import './settings/search';
  import PreheatFilamentTargetsEditor from './settings/PreheatFilamentTargetsEditor.svelte';
  import Card from './settings/Card.svelte';
  import CardContent from './settings/CardContent.svelte';
  import CardHeader from './settings/CardHeader.svelte';
  import SlicerBundlesPanel from './settings/SlicerBundlesPanel.svelte';
  import SlicerPipelinesPanel from './settings/SlicerPipelinesPanel.svelte';
  import CameraTokensSection from './settings/CameraTokensSection.svelte';
  import Collapsible from './settings/Collapsible.svelte';
  import Button from '../Button.svelte';
  import SmartPlugCard from './settings/SmartPlugCard.svelte';
  import AddSmartPlugModal from './settings/AddSmartPlugModal.svelte';
  import NotificationProviderCard from './settings/NotificationProviderCard.svelte';
  import AddNotificationModal from './settings/AddNotificationModal.svelte';
  import NotificationTemplateEditor from './settings/NotificationTemplateEditor.svelte';
  import NotificationLogViewer from './settings/NotificationLogViewer.svelte';
  import ConfirmModal from './settings/ConfirmModal.svelte';
  import ApiKeyQRCodeModal from './settings/ApiKeyQRCodeModal.svelte';
  import CreateUserAdvancedAuthModal from './settings/CreateUserAdvancedAuthModal.svelte';
  import LdapUserPicker from './settings/LdapUserPicker.svelte';
  import SpoolmanSettings from './settings/SpoolmanSettings.svelte';
  import SpoolCatalogSettings from './inventory/SpoolCatalogSettings.svelte';
  import ColorCatalogSettings from './inventory/ColorCatalogSettings.svelte';
  import ExternalLinksSettings from './settings/ExternalLinksSettings.svelte';
  import VirtualPrinterList from './settings/VirtualPrinterList.svelte';
  import SpoolBuddySettings from './settings/SpoolBuddySettings.svelte';
  import GitHubBackupSettings from './settings/GitHubBackupSettings.svelte';
  import FailureDetectionSettings from './settings/FailureDetectionSettings.svelte';
  import EmailSettings from './settings/EmailSettings.svelte';
  import LDAPSettings from './settings/LDAPSettings.svelte';
  import TwoFactorSettings from './settings/TwoFactorSettings.svelte';
  import OIDCProviderSettings from './settings/OIDCProviderSettings.svelte';
  import SecurityStatusCard from './settings/SecurityStatusCard.svelte';
  import NetworkSitesPanel from './settings/NetworkSitesPanel.svelte';
  import MoonrakerCameraSettings from './settings/MoonrakerCameraSettings.svelte';
  import APIBrowser from './settings/APIBrowser.svelte';
  import { tick, onDestroy, setContext } from 'svelte';
  import { t } from '../i18n';
  import { showToast } from '../toast.svelte';
  import { navigate, url } from '../router';
  import { auth, hasPermission, refreshAuth } from '../auth.svelte';
  import {
    theme,
    setTheme,
    refreshSettings,
    type ThemeStyle,
    type ThemeAccent,
    type LightBackground,
    type DarkBackground,
  } from '../theme.svelte';
  import { queryClient, createQuery, createMutation as mutation } from './inventory/query.svelte';

  const validTabs = [
    'general',
    'plugs',
    'notifications',
    'queue',
    'filament',
    'network',
    'apikeys',
    'virtual-printer',
    'spoolbuddy',
    'failure-detection',
    'users',
    'backup',
  ] as const;

  type TabType = (typeof validTabs)[number];

  const STORAGE_CATEGORY_COLORS: Record<string, string> = {
    database: 'bg-blue-600',
    library_files: 'bg-green-500',
    library_thumbnails: 'bg-teal-500',
    library_other: 'bg-emerald-700',
    archive_timelapses: 'bg-red-500',
    archive_thumbnails: 'bg-amber-500',
    archive_files: 'bg-sky-500',
    virtual_printer_uploads: 'bg-purple-500',
    virtual_printer_upload_cache: 'bg-fuchsia-500',
    virtual_printer_certs: 'bg-violet-500',
    virtual_printer_other: 'bg-purple-700',
    downloads: 'bg-cyan-500',
    plate_calibration: 'bg-lime-500',
    logs: 'bg-orange-500',
    other_data: 'bg-yellow-500',
  };

  const STORAGE_FALLBACK_COLORS = [
    'bg-blue-500',
    'bg-green-500',
    'bg-yellow-500',
    'bg-red-500',
    'bg-orange-500',
    'bg-teal-500',
    'bg-cyan-500',
    'bg-purple-500',
  ];

  const getStorageColor = (key: string, index: number) =>
    STORAGE_CATEGORY_COLORS[key] || STORAGE_FALLBACK_COLORS[index % STORAGE_FALLBACK_COLORS.length];

  setContext('settings-dense', true);

  const authEnabled = $derived(auth.authEnabled);
  const user = $derived(auth.user);
  const isAdmin = $derived(auth.isAdmin);

  const {
    mode,
    resolvedMode,
    darkStyle,
    darkBackground,
    darkAccent,
    lightStyle,
    lightBackground,
    lightAccent,
  } = $derived(theme);

  let localSettings = $state.raw<AppSettings | null>(null);

  // Transient typed strings for the per-filament humidity threshold inputs
  // (#1605). Committed back to localSettings.ams_humidity_thresholds on blur
  // so intermediate values ("", "3", "5") are not eaten by the [5, 95] clamp
  // while the user is mid-typing.
  let humidityDrafts = $state.raw<Record<string, string>>({});

  let showPlugModal = $state(false);

  let editingPlug = $state.raw<SmartPlug | null>(null);

  let showNotificationModal = $state(false);

  let editingProvider = $state.raw<NotificationProvider | null>(null);

  let editingTemplate = $state.raw<NotificationTemplate | null>(null);

  let templateFilter = $state('');

  let settingsSearch = $state('');

  let showLogViewer = $state(false);

  let defaultView = $state<string>(getDefaultView());

  // Legacy email links open Authentication directly.
  const tabParam = $derived($url.searchParams.get('tab'));
  const activeTab = $derived(
    tabParam === 'email' ? 'users' : (validTabs.find((tab) => tab === tabParam) ?? 'general'),
  );
  let usersSubTab = $derived<UsersSubTab>(tabParam === 'email' ? 'email' : 'users');
  const queueSubTab = $derived(
    activeTab === 'queue' && $url.searchParams.get('sub') === 'pipelines' ? 'pipelines' : 'dispatch',
  );

  function handleTabChange(tab: TabType, sub?: 'dispatch' | 'pipelines') {
    const params = new URLSearchParams($url.search);
    if (tab === 'general') params.delete('tab');
    else params.set('tab', tab);
    if (sub === 'pipelines') params.set('sub', sub);
    else params.delete('sub');
    navigate(params.size ? '/settings?' + params : '/settings', true);
    if (tab === 'users') usersSubTab = 'users';
  }

  let showCreateAPIKey = $state(false);

  let newAPIKeyName = $state('');

  let newAPIKeyPermissions = $state.raw({
    can_queue: true,
    can_control_printer: false,
    can_read_status: true,
    can_manage_library: true,
    can_manage_inventory: true,
    can_manage_maintenance: true,
    can_manage_archives: true,
    can_manage_projects: true,
    can_access_cloud: false,
    can_update_energy_cost: false,
  });

  let createdAPIKey = $state.raw<string | null>(null);

  let showApiKeyQR = $state(false);

  let showDeleteAPIKeyConfirm = $state.raw<number | null>(null);

  let testApiKey = $state('');

  // Confirm modal states
  let showClearLogsConfirm = $state(false);

  let showClearStorageConfirm = $state(false);

  let showBulkPlugConfirm = $state.raw<'on' | 'off' | null>(null);

  let showReleaseNotes = $state(false);

  let showDisableAuthConfirm = $state(false);

  let showChangePasswordModal = $state(false);

  let changePasswordData = $state.raw({ currentPassword: '', newPassword: '', confirmPassword: '' });

  let changePasswordLoading = $state(false);

  let storageUsageRefreshing = $state(false);

  // User management state
  let showCreateUserModal = $state(false);

  // Local / LDAP tab inside the create-user modal (#1298).
  let createUserTab = $state.raw<'local' | 'ldap'>('local');

  let showEditUserModal = $state(false);

  let editingUserId = $state.raw<number | null>(null);

  let deleteUserId = $state.raw<number | null>(null);

  let deleteUserItemCounts = $state.raw<{
    archives: number;
    queue_items: number;
    library_files: number;
  } | null>(null);

  let deleteUserLoading = $state(false);

  let userFormData = $state.raw<{
    username: string;
    password?: string;
    email?: string;
    confirmPassword: string;
    role: string;
    group_ids: number[];
  }>({
    username: '',
    password: '',
    email: '',
    confirmPassword: '',
    role: 'user',
    group_ids: [],
  });

  // Group management state
  let deleteGroupId = $state.raw<number | null>(null);

  // Home Assistant test connection state
  let haTestResult = $state.raw<{ success: boolean; message: string | null; error: string | null } | null>(
    null,
  );

  let haTestLoading = $state(false);

  // External camera test state
  let extCameraTestResults = $state.raw<
    Record<number, { success: boolean; error?: string; resolution?: string } | null>
  >({});

  let extCameraTestLoading = $state.raw<Record<number, boolean>>({});

  const handleDefaultViewChange = (path: string) => {
    defaultView = path;
    setDefaultView(path);
    showToast($t('settings.toast.settingsSaved'), 'success');
  };

  const settingsRequest = createQuery(() => ({
    queryKey: ['settings'],
    queryFn: api.getSettings,
  }));
  const { data: settings, isLoading, isError, refetch } = $derived(settingsRequest.current);

  const storageUsageRequest = createQuery<StorageUsageResponse>(() => ({
    queryKey: ['storage-usage'],
    queryFn: () => api.getStorageUsage(),
    enabled: activeTab === 'general',
    staleTime: Infinity,
    refetchInterval: false,
    refetchOnWindowFocus: false,
    refetchOnReconnect: false,
  }));
  const {
    data: storageUsage,
    isLoading: storageUsageLoading,
    isFetching: storageUsageFetching,
  } = $derived(storageUsageRequest.current);

  const handleStorageUsageRefresh = async () => {
    storageUsageRefreshing = true;
    try {
      const data = await api.getStorageUsage({ refresh: true });
      queryClient.setQueryData(['storage-usage'], data);
    } catch (error) {
      const message = error instanceof Error ? error.message : 'Failed to refresh storage usage';
      showToast(message, 'error');
    } finally {
      storageUsageRefreshing = false;
    }
  };

  const smartPlugsRequest = createQuery(() => ({
    queryKey: ['smart-plugs'],
    queryFn: api.getSmartPlugs,
  }));
  const { data: smartPlugs, isLoading: plugsLoading } = $derived(smartPlugsRequest.current);

  // Fetch energy data for all smart plugs when on the plugs tab
  const plugEnergySummaryRequest = createQuery(() => ({
    queryKey: ['smart-plugs-energy', smartPlugs?.map((p) => p.id)],
    queryFn: async () => {
      if (!smartPlugs || smartPlugs.length === 0) return null;
      const statuses = await Promise.all(
        smartPlugs
          .filter((p) => p.enabled)
          .map(async (plug) => {
            try {
              const status = await api.getSmartPlugStatus(plug.id);
              return { plug, status };
            } catch {
              return { plug, status: null as SmartPlugStatus | null };
            }
          }),
      );

      // Aggregate energy data
      let totalPower = 0;
      let totalToday = 0;
      let totalYesterday = 0;
      let totalLifetime = 0;
      let reachableCount = 0;

      for (const { plug, status } of statuses) {
        // For MQTT plugs, consider reachable if we have power data
        const hasMqttData = plug.plug_type === 'mqtt' && status?.energy?.power != null;
        const isReachable = (status?.reachable || hasMqttData) && status?.energy;

        if (isReachable) {
          reachableCount++;
          if (status.energy?.power != null) totalPower += status.energy.power;
          if (status.energy?.today != null) totalToday += status.energy.today;
          if (status.energy?.yesterday != null) totalYesterday += status.energy.yesterday;
          if (status.energy?.total != null) totalLifetime += status.energy.total;
        }
      }

      return {
        totalPower,
        totalToday,
        totalYesterday,
        totalLifetime,
        reachableCount,
        totalPlugs: smartPlugs.filter((p) => p.enabled).length,
      };
    },
    enabled: activeTab === 'plugs' && !!smartPlugs && smartPlugs.length > 0,
    refetchInterval: activeTab === 'plugs' ? 10000 : false, // Refresh every 10s when on plugs tab
  }));
  const { data: plugEnergySummary, isLoading: energyLoading } = $derived(plugEnergySummaryRequest.current);

  const notificationProvidersRequest = createQuery(() => ({
    queryKey: ['notification-providers'],
    queryFn: api.getNotificationProviders,
  }));
  const { data: notificationProviders, isLoading: providersLoading } = $derived(
    notificationProvidersRequest.current,
  );

  const apiKeysRequest = createQuery(() => ({
    queryKey: ['api-keys'],
    queryFn: api.getAPIKeys,
    enabled: hasPermission('api_keys:read'),
  }));
  const { data: apiKeys, isLoading: apiKeysLoading } = $derived(apiKeysRequest.current);

  const createAPIKeyMutation = mutation({
    mutationFn: (data: {
      name: string;
      can_queue: boolean;
      can_control_printer: boolean;
      can_read_status: boolean;
      can_manage_library: boolean;
      can_manage_inventory: boolean;
      can_manage_maintenance: boolean;
      can_manage_archives: boolean;
      can_manage_projects: boolean;
      can_access_cloud: boolean;
    }) => api.createAPIKey(data),
    onSuccess: (data) => {
      createdAPIKey = data.key || null;
      showCreateAPIKey = false;
      newAPIKeyName = '';
      queryClient.invalidateQueries({ queryKey: ['api-keys'] });
      showToast($t('settings.toast.apiKeyCreated'));
    },
    onError: (error: Error) => {
      showToast(`Failed to create API key: ${error.message}`, 'error');
    },
  });

  const deleteAPIKeyMutation = mutation({
    mutationFn: (id: number) => api.deleteAPIKey(id),
    onSuccess: (_data, deletedId) => {
      queryClient.setQueryData<APIKey[]>(['api-keys'], (old) =>
        (old ?? []).filter((key) => key.id !== deletedId),
      );
      showToast($t('settings.toast.apiKeyDeleted'));
    },
    onError: (error: Error) => {
      showToast(`Failed to delete API key: ${error.message}`, 'error');
    },
  });

  const printersRequest = createQuery(() => ({
    queryKey: ['printers'],
    queryFn: api.getPrinters,
  }));
  const { data: printers } = $derived(printersRequest.current);

  const notificationTemplatesRequest = createQuery(() => ({
    queryKey: ['notification-templates'],
    queryFn: api.getNotificationTemplates,
  }));
  const { data: notificationTemplates, isLoading: templatesLoading } = $derived(
    notificationTemplatesRequest.current,
  );

  // Virtual printer status for tab indicator
  const virtualPrinterSettingsRequest = createQuery(() => ({
    queryKey: ['virtual-printer-settings'],
    queryFn: virtualPrinterApi.getSettings,
    refetchInterval: 10000,
  }));
  const { data: virtualPrinterSettings } = $derived(virtualPrinterSettingsRequest.current);

  const virtualPrinterRunning = $derived(virtualPrinterSettings?.status?.running ?? false);

  // SpoolBuddy devices for tab indicator
  const spoolbuddyDevicesRequest = createQuery(() => ({
    queryKey: ['spoolbuddy-devices'],
    queryFn: () => spoolbuddyApi.getDevices(),
    refetchInterval: 15000,
  }));
  const { data: spoolbuddyDevices } = $derived(spoolbuddyDevicesRequest.current);

  const spoolbuddyDeviceCount = $derived(spoolbuddyDevices?.length ?? 0);

  const spoolbuddyAnyOnline = $derived(spoolbuddyDevices?.some((d) => d.online) ?? false);

  // Obico failure-detection service status for tab indicator
  const obicoStatusRequest = createQuery(() => ({
    queryKey: ['obico-status'],
    queryFn: api.getObicoStatus,
    refetchInterval: 15000,
  }));
  const { data: obicoStatus } = $derived(obicoStatusRequest.current);

  const obicoActive = $derived(!!(obicoStatus?.is_running && obicoStatus?.enabled));

  const ffmpegStatusRequest = createQuery(() => ({
    queryKey: ['ffmpeg-status'],
    queryFn: api.checkFfmpeg,
  }));
  const { data: ffmpegStatus } = $derived(ffmpegStatusRequest.current);

  const versionInfoRequest = createQuery(() => ({
    queryKey: ['version'],
    queryFn: api.getVersion,
  }));
  const { data: versionInfo } = $derived(versionInfoRequest.current);

  // Library trash settings (#1008). Separate endpoint from the generic
  // /settings — persists retention window + auto-purge config. Admin-only.
  const canPurge = $derived(!authEnabled || hasPermission('library:purge'));

  const trashSettingsRequest = createQuery(() => ({
    queryKey: ['library-trash-settings'],
    queryFn: () => api.getLibraryTrashSettings(),
    enabled: canPurge,
  }));
  const { data: trashSettings } = $derived(trashSettingsRequest.current);

  const updateTrashSettingsMutation = mutation({
    mutationFn: (body: {
      retention_days: number;
      auto_purge_enabled: boolean;
      auto_purge_days: number;
      auto_purge_include_never_printed: boolean;
    }) => api.updateLibraryTrashSettings(body),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['library-trash-settings'] });
      showToast($t('settings.toast.settingsSaved'), 'success');
    },
    onError: (e: Error) => showToast(e.message || $t('libraryAutoPurge.saveFailed'), 'error'),
  });

  const saveTrashSettings = (
    patch: Partial<{
      retention_days: number;
      auto_purge_enabled: boolean;
      auto_purge_days: number;
      auto_purge_include_never_printed: boolean;
    }>,
  ) => {
    if (!trashSettings) return;
    updateTrashSettingsMutation.mutate({
      retention_days: trashSettings.retention_days,
      auto_purge_enabled: trashSettings.auto_purge_enabled,
      auto_purge_days: trashSettings.auto_purge_days,
      auto_purge_include_never_printed: trashSettings.auto_purge_include_never_printed,
      ...patch,
    });
  };

  // Archive auto-purge (#1008 follow-up). Gated on the dedicated archives:purge
  // permission so admins can delegate bulk-delete to a role without granting
  // per-archive delete on other users' rows.
  const canPurgeArchives = $derived(!authEnabled || hasPermission('archives:purge'));

  const archivePurgeSettingsRequest = createQuery(() => ({
    queryKey: ['archive-purge-settings'],
    queryFn: () => api.getArchivePurgeSettings(),
    enabled: canPurgeArchives,
  }));
  const { data: archivePurgeSettings } = $derived(archivePurgeSettingsRequest.current);

  const updateArchivePurgeSettingsMutation = mutation({
    mutationFn: (body: { enabled: boolean; days: number; purge_stats: boolean }) =>
      api.updateArchivePurgeSettings(body),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['archive-purge-settings'] });
      showToast($t('settings.toast.settingsSaved'), 'success');
    },
    onError: (e: Error) => showToast(e.message || $t('archiveAutoPurge.saveFailed'), 'error'),
  });

  const saveArchivePurgeSettings = (
    patch: Partial<{ enabled: boolean; days: number; purge_stats: boolean }>,
  ) => {
    if (!archivePurgeSettings) return;
    updateArchivePurgeSettingsMutation.mutate({
      enabled: archivePurgeSettings.enabled,
      days: archivePurgeSettings.days,
      purge_stats: archivePurgeSettings.purge_stats,
      ...patch,
    });
  };

  const updateCheckRequest = createQuery(() => ({
    queryKey: ['updateCheck'],
    queryFn: api.checkForUpdates,
    enabled: settings?.check_updates !== false,
    staleTime: 5 * 60 * 1000,
  }));
  const {
    data: updateCheck,
    refetch: refetchUpdateCheck,
    isRefetching: isCheckingUpdate,
  } = $derived(updateCheckRequest.current);

  // MQTT status for Network tab
  const mqttStatusRequest = createQuery(() => ({
    queryKey: ['mqtt-status'],
    queryFn: api.getMQTTStatus,
    refetchInterval: activeTab === 'network' ? 5000 : false, // Poll every 5s when on Network tab
  }));
  const { data: mqttStatus } = $derived(mqttStatusRequest.current);

  // GitHub backup status for Backup tab indicator
  const githubBackupStatusRequest = createQuery<GitHubBackupStatus>(() => ({
    queryKey: ['github-backup-status'],
    queryFn: api.getGitHubBackupStatus,
  }));
  const { data: githubBackupStatus } = $derived(githubBackupStatusRequest.current);

  // Cloud auth status for Backup tab indicator
  const cloudAuthStatusRequest = createQuery<CloudAuthStatus>(() => ({
    queryKey: ['cloud-status'],
    queryFn: api.getCloudStatus,
  }));
  const { data: cloudAuthStatus } = $derived(cloudAuthStatusRequest.current);

  // Advanced auth status for user creation
  const advancedAuthStatusRequest = createQuery(() => ({
    queryKey: ['advancedAuthStatus'],
    queryFn: () => api.getAdvancedAuthStatus(),
  }));
  const {
    data: advancedAuthStatus = {
      advanced_auth_enabled: false,
      smtp_configured: false,
      local_login_enabled: true,
      autologin_provider_id: null,
    },
  } = $derived(advancedAuthStatusRequest.current);

  const ldapStatusRequest = createQuery(() => ({
    queryKey: ['ldapStatus'],
    queryFn: () => api.getLDAPStatus(),
  }));
  const { data: ldapStatus } = $derived(ldapStatusRequest.current);

  // Tab-indicator queries: green bullet when 2FA is enabled for the current
  // user, or when at least one OIDC provider is configured and enabled.
  const twoFAStatusRequest = createQuery(() => ({
    queryKey: ['2fa-status', user?.id],
    queryFn: () => api.get2FAStatus(),
    enabled: authEnabled && !!user?.id,
  }));
  const { data: twoFAStatus } = $derived(twoFAStatusRequest.current);

  const oidcProvidersAllRequest = createQuery(() => ({
    queryKey: ['oidcProvidersAll'],
    queryFn: () => api.getOIDCProvidersAll(),
    enabled: isAdmin,
  }));
  const { data: oidcProvidersAll = [] } = $derived(oidcProvidersAllRequest.current);

  // User management queries and mutations
  const usersDataRequest = createQuery(() => ({
    queryKey: ['users'],
    queryFn: () => api.getUsers(),
    enabled: authEnabled && hasPermission('users:read'),
  }));
  const { data: usersData = [], isLoading: usersLoading } = $derived(usersDataRequest.current);

  const groupsDataRequest = createQuery(() => ({
    queryKey: ['groups'],
    queryFn: () => api.getGroups(),
    enabled: authEnabled && hasPermission('groups:read'),
  }));
  const { data: groupsData = [], isLoading: groupsLoading } = $derived(groupsDataRequest.current);

  const createUserMutation = mutation({
    mutationFn: (data: UserCreate) => api.createUser(data),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['users'] });
      queryClient.invalidateQueries({ queryKey: ['groups'] });
      showCreateUserModal = false;
      userFormData = {
        username: '',
        password: '',
        email: '',
        confirmPassword: '',
        role: 'user',
        group_ids: [],
      };
      showToast($t('settings.toast.userCreated'));
    },
    onError: (error: Error) => {
      showToast(error.message, 'error');
    },
  });

  const updateUserMutation = mutation({
    mutationFn: ({ id, data }: { id: number; data: UserUpdate }) => api.updateUser(id, data),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['users'] });
      queryClient.invalidateQueries({ queryKey: ['groups'] });
      showEditUserModal = false;
      editingUserId = null;
      userFormData = {
        username: '',
        password: '',
        email: '',
        confirmPassword: '',
        role: 'user',
        group_ids: [],
      };
      showToast($t('settings.toast.userUpdated'));
    },
    onError: (error: Error) => {
      showToast(error.message, 'error');
    },
  });

  const deleteUserMutation = mutation({
    mutationFn: ({ id, deleteItems }: { id: number; deleteItems: boolean }) =>
      api.deleteUser(id, deleteItems),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['users'] });
      showToast($t('settings.toast.userDeleted'));
      deleteUserId = null;
      deleteUserItemCounts = null;
    },
    onError: (error: Error) => {
      showToast(error.message, 'error');
    },
  });

  const resetPasswordMutation = mutation({
    mutationFn: (userId: number) => api.resetUserPassword({ user_id: userId }),
    onSuccess: (response) => {
      showToast(response.message, 'success');
    },
    onError: (error: Error) => {
      showToast(error.message, 'error');
    },
  });

  // Function to initiate user deletion with item count check
  const handleDeleteUserClick = async (userId: number) => {
    deleteUserId = userId;
    deleteUserLoading = true;
    try {
      const counts = await api.getUserItemsCount(userId);
      deleteUserItemCounts = counts;
    } catch {
      // If we can't get counts, just proceed without showing item options
      deleteUserItemCounts = { archives: 0, queue_items: 0, library_files: 0 };
    } finally {
      deleteUserLoading = false;
    }
  };

  const deleteGroupMutation = mutation({
    mutationFn: (id: number) => api.deleteGroup(id),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['groups'] });
      showToast($t('settings.toast.groupDeleted'));
    },
    onError: (error: Error) => {
      showToast(error.message, 'error');
    },
  });

  // User management handlers
  const handleCreateUser = () => {
    // Use the status from the query hook
    const advancedAuthEnabled = advancedAuthStatus?.advanced_auth_enabled || false;

    if (!userFormData.username) {
      showToast($t('settings.toast.fillRequiredFields'), 'error');
      return;
    }

    // Email is required when advanced auth is enabled
    if (advancedAuthEnabled && !userFormData.email) {
      showToast('Email is required when advanced authentication is enabled', 'error');
      return;
    }

    // Password validation only when advanced auth is disabled
    if (!advancedAuthEnabled) {
      if (!userFormData.password) {
        showToast($t('settings.toast.fillRequiredFields'), 'error');
        return;
      }
      if (userFormData.password !== userFormData.confirmPassword) {
        showToast($t('settings.toast.passwordsDoNotMatch'), 'error');
        return;
      }
      const complexityIssue = checkPasswordComplexity(userFormData.password);
      if (complexityIssue) {
        const issueToKey = {
          tooShort: 'settings.toast.passwordTooShort',
          needsUppercase: 'settings.toast.passwordNeedsUppercase',
          needsLowercase: 'settings.toast.passwordNeedsLowercase',
          needsDigit: 'settings.toast.passwordNeedsDigit',
          needsSpecial: 'settings.toast.passwordNeedsSpecial',
        } as const;
        showToast($t(issueToKey[complexityIssue]), 'error');
        return;
      }
    }

    createUserMutation.mutate({
      username: userFormData.username,
      password: advancedAuthEnabled ? undefined : userFormData.password,
      email: userFormData.email || undefined,
      role: userFormData.role,
      group_ids: userFormData.group_ids.length > 0 ? userFormData.group_ids : undefined,
    });
  };

  const handleUpdateUser = (id: number) => {
    if (userFormData.password) {
      if (userFormData.password !== userFormData.confirmPassword) {
        showToast($t('settings.toast.passwordsDoNotMatch'), 'error');
        return;
      }
      const complexityIssue = checkPasswordComplexity(userFormData.password);
      if (complexityIssue) {
        const issueToKey = {
          tooShort: 'settings.toast.passwordTooShort',
          needsUppercase: 'settings.toast.passwordNeedsUppercase',
          needsLowercase: 'settings.toast.passwordNeedsLowercase',
          needsDigit: 'settings.toast.passwordNeedsDigit',
          needsSpecial: 'settings.toast.passwordNeedsSpecial',
        } as const;
        showToast($t(issueToKey[complexityIssue]), 'error');
        return;
      }
    }
    const updateData: UserUpdate = {
      username: userFormData.username || undefined,
      password: userFormData.password || undefined,
      email: userFormData.email || undefined,
      role: userFormData.role,
      group_ids: userFormData.group_ids,
    };
    if (!updateData.password) {
      delete updateData.password;
    }
    updateUserMutation.mutate({ id, data: updateData });
  };

  const startEditUser = (userToEdit: UserResponse) => {
    editingUserId = userToEdit.id;
    userFormData = {
      username: userToEdit.username,
      password: '',
      email: userToEdit.email || '',
      confirmPassword: '',
      role: userToEdit.role,
      group_ids: userToEdit.groups?.map((g) => g.id) || [],
    };
    showEditUserModal = true;
  };

  const toggleUserGroup = (groupId: number) => {
    userFormData = {
      ...userFormData,
      group_ids: userFormData.group_ids.includes(groupId)
        ? userFormData.group_ids.filter((id) => id !== groupId)
        : [...userFormData.group_ids, groupId],
    };
  };

  // Test all notification providers
  let testAllResult = $state.raw<{
    tested: number;
    success: number;
    failed: number;
    results: Array<{
      provider_id: number;
      provider_name: string;
      provider_type: string;
      success: boolean;
      message: string;
    }>;
  } | null>(null);

  const testAllMutation = mutation({
    mutationFn: api.testAllNotificationProviders,
    onSuccess: (data) => {
      testAllResult = data;
      queryClient.invalidateQueries({ queryKey: ['notification-providers'] });
      if (data.failed === 0) {
        showToast(`All ${data.tested} providers tested successfully!`, 'success');
      } else {
        showToast(
          `${data.success}/${data.tested} providers succeeded`,
          data.failed > 0 ? 'error' : 'success',
        );
      }
    },
    onError: (error: Error) => {
      showToast(`Failed to test providers: ${error.message}`, 'error');
    },
  });

  // Bulk action for smart plugs
  const bulkPlugActionMutation = mutation({
    mutationFn: async (action: 'on' | 'off') => {
      if (!smartPlugs) return { success: 0, failed: 0 };
      const enabledPlugs = smartPlugs.filter((p) => p.enabled);
      const results = await Promise.all(
        enabledPlugs.map(async (plug) => {
          try {
            await api.controlSmartPlug(plug.id, action);
            return { success: true };
          } catch {
            return { success: false };
          }
        }),
      );
      return {
        success: results.filter((r) => r.success).length,
        failed: results.filter((r) => !r.success).length,
      };
    },
    onSuccess: (data, action) => {
      queryClient.invalidateQueries({ queryKey: ['smart-plugs'] });
      queryClient.invalidateQueries({ queryKey: ['smart-plugs-energy'] });
      if (data.failed === 0) {
        showToast(`All ${data.success} plugs turned ${action}`, 'success');
      } else {
        showToast(`${data.success} plugs turned ${action}, ${data.failed} failed`, 'error');
      }
    },
    onError: (error: Error) => {
      showToast(`Failed: ${error.message}`, 'error');
    },
  });

  let pendingGcodeSnippets: string | null = null;
  const canUpdate = $derived(!authEnabled || hasPermission('settings:update'));

  // Sync local state when settings load
  $effect(() => {
    if (settings && !localSettings) {
      localSettings = normalizeSettingsDraft(settings, window.location.origin);
    }
  });

  const updateMutation = mutation({
    mutationFn: api.updateSettings,
    onSuccess: (data) => {
      queryClient.setQueryData(['settings'], data);
      void refreshSettings();
      queryClient.invalidateQueries({ queryKey: queryKeys.archiveStats() });
      showToast($t('settings.toast.settingsSaved'), 'success');
    },
    onError: (error: Error) => {
      showToast(`Failed to save: ${error.message}`, 'error');
    },
  });

  const updatePrinterMutation = mutation({
    mutationFn: ({
      id,
      data,
    }: {
      id: number;
      data: Partial<{
        external_camera_url: string | null;
        external_camera_type: string | null;
        external_camera_enabled: boolean;
        external_camera_snapshot_url: string | null;
        camera_rotation: number;
      }>;
    }) => api.updatePrinter(id, data),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['printers'] });
      showToast($t('settings.toast.cameraSettingsSaved'), 'success');
    },
    onError: (error: Error) => {
      showToast(`Failed to update printer: ${error.message}`, 'error');
    },
  });

  // Keep the in-flight snapshot separate from the editable draft. A response
  // updates the server baseline, leaving any subsequent keystrokes intact.
  let savingDraft = $state(false);
  let failedDraft: AppSettings | null = null;
  $effect(() => {
    const draft = localSettings;
    if (!draft || !settings || !canUpdate || savingDraft || draft === failedDraft) return;
    const saved = normalizeSettingsDraft(settings, window.location.origin);
    const copiesChanged = draft.pipeline_max_copies !== saved.pipeline_max_copies;
    if (!copiesChanged && !hasSettingsDraftChanges(saved, draft)) return;
    const timer = setTimeout(async () => {
      savingDraft = true;
      try {
        // The shared settings draft excludes the workflow copy limit.
        const fields = settingsDraftPersistence(draft);
        if (copiesChanged) fields.pipeline_max_copies = draft.pipeline_max_copies;
        await updateMutation.mutateAsync(fields);
        failedDraft = null;
      } catch {
        // The mutation displays the error. Retry only after another edit.
        failedDraft = draft;
      } finally {
        savingDraft = false;
      }
    }, 500);
    return () => clearTimeout(timer);
  });

  function updateSetting<K extends keyof AppSettings>(
    key: K,
    value: AppSettings[K],
    control?: HTMLInputElement | HTMLSelectElement,
  ) {
    if (!localSettings) return;
    if (!canUpdate) {
      if (control instanceof HTMLInputElement && control.type === 'checkbox') {
        control.checked = !control.checked;
      } else if (control) {
        control.value = String(localSettings[key] ?? '');
      }
      showToast($t('settings.toast.noPermissionUpdate'), 'error');
      return;
    }
    localSettings = updateSettingsDraft(localSettings, key, value);
  }

  const handleTestExternalCamera = async (printerId: number, url: string, cameraType: string) => {
    if (!url) {
      showToast($t('settings.toast.enterCameraUrl'), 'error');
      return;
    }
    extCameraTestLoading = { ...extCameraTestLoading, [printerId]: true };
    extCameraTestResults = { ...extCameraTestResults, [printerId]: null };
    try {
      const result = await api.testExternalCamera(printerId, url, cameraType);
      extCameraTestResults = { ...extCameraTestResults, [printerId]: result };
      if (result.success) {
        showToast($t('settings.toast.cameraConnected', { resolution: result.resolution || '' }), 'success');
      } else {
        showToast(result.error || $t('settings.toast.connectionFailed'), 'error');
      }
    } catch (error) {
      const message = error instanceof Error ? error.message : $t('settings.toast.testFailed');
      extCameraTestResults = { ...extCameraTestResults, [printerId]: { success: false, error: message } };
      showToast(message, 'error');
    } finally {
      extCameraTestLoading = { ...extCameraTestLoading, [printerId]: false };
    }
  };

  // Local state for camera URL inputs (to avoid saving on every keystroke)
  let localCameraUrls = $state.raw<Record<number, string>>({});

  const cameraUrlTimers: Record<number, ReturnType<typeof setTimeout>> = {};

  const initializedPrinterUrls: Set<number> = new Set();

  let localSnapshotUrls = $state.raw<Record<number, string>>({});

  const snapshotUrlTimers: Record<number, ReturnType<typeof setTimeout>> = {};

  const initializedPrinterSnapshotUrls: Set<number> = new Set();

  // Initialize local camera URLs from printer data
  $effect(() => {
    if (printers) {
      const urls: Record<number, string> = {};
      const snapUrls: Record<number, string> = {};
      printers.forEach((p) => {
        if (p.external_camera_url && !initializedPrinterUrls.has(p.id)) {
          urls[p.id] = p.external_camera_url;
          initializedPrinterUrls.add(p.id);
        }
        if (p.external_camera_snapshot_url && !initializedPrinterSnapshotUrls.has(p.id)) {
          snapUrls[p.id] = p.external_camera_snapshot_url;
          initializedPrinterSnapshotUrls.add(p.id);
        }
      });
      if (Object.keys(urls).length > 0) {
        localCameraUrls = { ...localCameraUrls, ...urls };
      }
      if (Object.keys(snapUrls).length > 0) {
        localSnapshotUrls = { ...localSnapshotUrls, ...snapUrls };
      }
    }
  });

  onDestroy(() => {
    Object.values(cameraUrlTimers).forEach(clearTimeout);
    Object.values(snapshotUrlTimers).forEach(clearTimeout);
  });

  const handleCameraUrlChange = (printerId: number, url: string) => {
    // Update local state immediately for responsive UI
    localCameraUrls = { ...localCameraUrls, [printerId]: url };

    // Clear existing timeout for this printer
    if (cameraUrlTimers[printerId]) {
      clearTimeout(cameraUrlTimers[printerId]);
    }

    // Debounce the save (800ms delay)
    cameraUrlTimers[printerId] = setTimeout(() => {
      updatePrinterMutation.mutate({
        id: printerId,
        data: { external_camera_url: url || null },
      });
    }, 800);
  };

  const handleSnapshotUrlChange = (printerId: number, url: string) => {
    localSnapshotUrls = { ...localSnapshotUrls, [printerId]: url };

    if (snapshotUrlTimers[printerId]) {
      clearTimeout(snapshotUrlTimers[printerId]);
    }

    snapshotUrlTimers[printerId] = setTimeout(() => {
      updatePrinterMutation.mutate({
        id: printerId,
        data: { external_camera_snapshot_url: url || null },
      });
    }, 800);
  };

  const handleUpdatePrinterCamera = (
    printerId: number,
    updates: { type?: string; enabled?: boolean; rotation?: number },
  ) => {
    const data: Partial<{
      external_camera_type: string | null;
      external_camera_enabled: boolean;
      camera_rotation: number;
    }> = {};
    if (updates.type !== undefined) data.external_camera_type = updates.type || null;
    if (updates.enabled !== undefined) data.external_camera_enabled = updates.enabled;
    if (updates.rotation !== undefined) data.camera_rotation = updates.rotation;
    updatePrinterMutation.mutate({ id: printerId, data });
  };

  // Cross-tab search is powered by the module-level registry in lib/settingsSearch.
  // Resolve i18n labels here so language changes take effect without re-registering.
  const searchIndex = $derived(
    getSettingsSearchEntries().map((e) => ({
      ...e,
      label: $t(e.labelKey, e.labelFallback ?? e.labelKey),
    })),
  );

  const searchQuery = $derived(settingsSearch.trim().toLowerCase());

  const searchResults = $derived(
    searchQuery
      ? searchIndex
          .filter(
            (e) =>
              (isAdmin || (e.subTab !== 'security' && e.subTab !== 'oidc')) &&
              (e.label.toLowerCase().includes(searchQuery) || e.keywords.toLowerCase().includes(searchQuery)),
          )
          .slice(0, 8)
      : [],
  );

  const jumpToSetting = async (entry: (typeof searchIndex)[number]) => {
    handleTabChange(entry.tab as TabType);
    if (entry.subTab) {
      usersSubTab = entry.subTab as UsersSubTab;
    }
    settingsSearch = '';
    await tick();
    const card = document.getElementById(entry.anchor);
    if (!card) return;
    card.scrollIntoView({ behavior: 'smooth', block: 'start' });
    card.classList.add('ring-2', 'ring-bambu-green');
    setTimeout(() => card.classList.remove('ring-2', 'ring-bambu-green'), 1500);
  };
</script>

{#if isError && !localSettings}
  <div role="alert" class="p-4 md:p-8 space-y-3">
    <p>{$t('common.errorLoading')}</p>
    <Button onclick={() => refetch()}>{$t('common.retry')}</Button>
  </div>
{:else if isLoading || !localSettings}
  <div class="p-4 md:p-8 flex justify-center">
    <Loader2 class="w-8 h-8 text-bambu-green animate-spin" />
  </div>
{:else}
  {@const draft = localSettings}

  <div class="p-4 md:p-8">
    <div class="mb-4 flex flex-col sm:flex-row sm:items-center sm:justify-between gap-3">
      <div>
        <h1 class="text-2xl font-bold text-white flex items-center gap-3">
          <SettingsIcon class="w-7 h-7 text-bambu-green" />
          {$t('settings.title')}
        </h1>
        <p class="text-bambu-gray mt-1">{$t('settings.configureBambuddy')}</p>
      </div>
      <!-- Cross-tab search -->
      <div class="relative sm:w-72">
        <Search
          class="w-4 h-4 text-bambu-gray absolute left-3 top-1/2 -translate-y-1/2 pointer-events-none"
        />
        <input
          type="text"
          value={settingsSearch}
          oninput={(e) => (settingsSearch = e.currentTarget.value)}
          placeholder={$t('settings.searchPlaceholder', 'Search settings…')}
          aria-label={$t('settings.searchLabel', 'Search settings')}
          class="w-full pl-9 pr-8 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white text-sm focus:outline-none focus:border-bambu-green"
        />
        {#if settingsSearch}<button
            onclick={() => (settingsSearch = '')}
            class="absolute right-2 top-1/2 -translate-y-1/2 p-1 text-bambu-gray hover:text-white"
            aria-label="Clear"
          >
            <X class="w-3.5 h-3.5" />
          </button>{/if}
        {#if searchResults.length > 0}<div
            class="absolute top-full left-0 right-0 mt-1 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg shadow-xl z-30 overflow-hidden"
          >
            {#each searchResults as entry (entry.anchor)}
              <button
                onclick={() => jumpToSetting(entry)}
                class="w-full px-3 py-2 text-left hover:bg-bambu-dark-tertiary transition-colors border-b border-bambu-dark-tertiary last:border-b-0"
              >
                <p class="text-sm text-white">{entry.label}</p>
                <p class="text-xs text-bambu-gray">
                  {$t(
                    `settings.tabs.${entry.tab === 'virtual-printer' ? 'virtualPrinter' : entry.tab === 'failure-detection' ? 'failureDetection' : entry.tab}`,
                  )}
                  {entry.subTab ? ` › ${$t(`settings.tabs.${entry.subTab}`, entry.subTab)}` : ''}
                </p>
              </button>
            {/each}
          </div>{/if}
        {#if searchQuery && searchResults.length === 0}<div
            class="absolute top-full left-0 right-0 mt-1 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg shadow-xl z-30 p-3"
          >
            <p class="text-xs text-bambu-gray italic">
              {$t('settings.noSearchResults', 'No matching settings.')}
            </p>
          </div>{/if}
      </div>
    </div>

    <!-- Tab Navigation + content: horizontal tabs on mobile, vertical rail on lg+ -->
    <div class="flex flex-col lg:flex-row gap-4 lg:gap-6">
      <nav
        class="flex flex-wrap gap-1 border-b border-bambu-dark-tertiary lg:flex-col lg:flex-nowrap lg:gap-0 lg:border-b-0 lg:border-r lg:w-48 lg:flex-shrink-0 lg:self-start lg:sticky lg:top-4"
      >
        <button
          onclick={() => handleTabChange('general')}
          class={`px-4 py-2 text-sm font-medium transition-colors border-b-2 -mb-px lg:border-b-0 lg:border-l-2 lg:-ml-px lg:mb-0 lg:justify-start flex items-center gap-2 ${
            activeTab === 'general'
              ? 'text-bambu-green border-bambu-green'
              : 'text-bambu-gray hover:text-gray-900 dark:hover:text-white border-transparent'
          }`}
        >
          <SettingsIcon class="w-4 h-4" />
          {$t('settings.tabs.general')}
        </button>
        <button
          onclick={() => handleTabChange('plugs')}
          class={`px-4 py-2 text-sm font-medium transition-colors border-b-2 -mb-px lg:border-b-0 lg:border-l-2 lg:-ml-px lg:mb-0 lg:justify-start flex items-center gap-2 ${
            activeTab === 'plugs'
              ? 'text-bambu-green border-bambu-green'
              : 'text-bambu-gray hover:text-gray-900 dark:hover:text-white border-transparent'
          }`}
        >
          <Plug class="w-4 h-4" />
          {$t('settings.tabs.smartPlugs')}
          {#if smartPlugs && smartPlugs.length > 0}<span
              class="text-xs bg-bambu-dark-tertiary px-1.5 py-0.5 rounded-full"
            >
              {smartPlugs.length}
            </span>{/if}
        </button>
        <button
          onclick={() => handleTabChange('notifications')}
          class={`px-4 py-2 text-sm font-medium transition-colors border-b-2 -mb-px lg:border-b-0 lg:border-l-2 lg:-ml-px lg:mb-0 lg:justify-start flex items-center gap-2 ${
            activeTab === 'notifications'
              ? 'text-bambu-green border-bambu-green'
              : 'text-bambu-gray hover:text-gray-900 dark:hover:text-white border-transparent'
          }`}
        >
          <Bell class="w-4 h-4" />
          {$t('settings.tabs.notifications')}
          {#if notificationProviders && notificationProviders.length > 0}<span
              class="text-xs bg-bambu-dark-tertiary px-1.5 py-0.5 rounded-full"
            >
              {notificationProviders.length}
            </span>{/if}
        </button>
        <button
          onclick={() => handleTabChange('queue')}
          class={`px-4 py-2 text-sm font-medium transition-colors border-b-2 -mb-px lg:border-b-0 lg:border-l-2 lg:-ml-px lg:mb-0 lg:justify-start flex items-center gap-2 ${
            activeTab === 'queue'
              ? 'text-bambu-green border-bambu-green'
              : 'text-bambu-gray hover:text-gray-900 dark:hover:text-white border-transparent'
          }`}
        >
          <ListOrdered class="w-4 h-4" />
          {$t('settings.tabs.queue', 'Workflow')}
        </button>
        <button
          onclick={() => handleTabChange('filament')}
          class={`px-4 py-2 text-sm font-medium transition-colors border-b-2 -mb-px lg:border-b-0 lg:border-l-2 lg:-ml-px lg:mb-0 lg:justify-start flex items-center gap-2 ${
            activeTab === 'filament'
              ? 'text-bambu-green border-bambu-green'
              : 'text-bambu-gray hover:text-gray-900 dark:hover:text-white border-transparent'
          }`}
        >
          <Cylinder class="w-4 h-4" />
          {$t('settings.tabs.filament')}
        </button>
        <button
          onclick={() => handleTabChange('network')}
          class={`px-4 py-2 text-sm font-medium transition-colors border-b-2 -mb-px lg:border-b-0 lg:border-l-2 lg:-ml-px lg:mb-0 lg:justify-start flex items-center gap-2 ${
            activeTab === 'network'
              ? 'text-bambu-green border-bambu-green'
              : 'text-bambu-gray hover:text-gray-900 dark:hover:text-white border-transparent'
          }`}
        >
          <Wifi class="w-4 h-4" />
          {$t('settings.tabs.network')}
          <span class={`w-2 h-2 rounded-full ${mqttStatus?.enabled ? 'bg-green-400' : 'bg-gray-500'}`}></span>
        </button>
        <button
          onclick={() => handleTabChange('apikeys')}
          class={`px-4 py-2 text-sm font-medium transition-colors border-b-2 -mb-px lg:border-b-0 lg:border-l-2 lg:-ml-px lg:mb-0 lg:justify-start flex items-center gap-2 ${
            activeTab === 'apikeys'
              ? 'text-bambu-green border-bambu-green'
              : 'text-bambu-gray hover:text-gray-900 dark:hover:text-white border-transparent'
          }`}
        >
          <Key class="w-4 h-4" />
          {$t('settings.tabs.apiKeys')}
          {#if apiKeys && apiKeys.length > 0}<span
              class="text-xs bg-bambu-dark-tertiary px-1.5 py-0.5 rounded-full"
            >
              {apiKeys.length}
            </span>{/if}
        </button>
        <button
          onclick={() => handleTabChange('virtual-printer')}
          class={`px-4 py-2 text-sm font-medium transition-colors border-b-2 -mb-px lg:border-b-0 lg:border-l-2 lg:-ml-px lg:mb-0 lg:justify-start flex items-center gap-2 ${
            activeTab === 'virtual-printer'
              ? 'text-bambu-green border-bambu-green'
              : 'text-bambu-gray hover:text-gray-900 dark:hover:text-white border-transparent'
          }`}
        >
          <Printer class="w-4 h-4" />
          {$t('settings.tabs.virtualPrinter')}
          <span class={`w-2 h-2 rounded-full ${virtualPrinterRunning ? 'bg-green-400' : 'bg-gray-500'}`}
          ></span>
        </button>
        <button
          onclick={() => handleTabChange('spoolbuddy')}
          class={`px-4 py-2 text-sm font-medium transition-colors border-b-2 -mb-px lg:border-b-0 lg:border-l-2 lg:-ml-px lg:mb-0 lg:justify-start flex items-center gap-2 ${
            activeTab === 'spoolbuddy'
              ? 'text-bambu-green border-bambu-green'
              : 'text-bambu-gray hover:text-gray-900 dark:hover:text-white border-transparent'
          }`}
        >
          <Scale class="w-4 h-4" />
          {$t('settings.tabs.spoolbuddy')}
          {#if spoolbuddyDeviceCount > 0}<span
              class="text-xs bg-bambu-dark-tertiary px-1.5 py-0.5 rounded-full"
            >
              {spoolbuddyDeviceCount}
            </span>{/if}
          <span class={`w-2 h-2 rounded-full ${spoolbuddyAnyOnline ? 'bg-green-400' : 'bg-gray-500'}`}></span>
        </button>
        <button
          onclick={() => handleTabChange('failure-detection')}
          class={`px-4 py-2 text-sm font-medium transition-colors border-b-2 -mb-px lg:border-b-0 lg:border-l-2 lg:-ml-px lg:mb-0 lg:justify-start flex items-center gap-2 ${
            activeTab === 'failure-detection'
              ? 'text-bambu-green border-bambu-green'
              : 'text-bambu-gray hover:text-gray-900 dark:hover:text-white border-transparent'
          }`}
        >
          <ScanEye class="w-4 h-4" />
          {$t('settings.tabs.failureDetection')}
          <span class={`w-2 h-2 rounded-full ${obicoActive ? 'bg-green-400' : 'bg-gray-500'}`}></span>
        </button>
        <button
          onclick={() => handleTabChange('users')}
          class={`px-4 py-2 text-sm font-medium transition-colors border-b-2 -mb-px lg:border-b-0 lg:border-l-2 lg:-ml-px lg:mb-0 lg:justify-start flex items-center gap-2 ${
            activeTab === 'users'
              ? 'text-bambu-green border-bambu-green'
              : 'text-bambu-gray hover:text-gray-900 dark:hover:text-white border-transparent'
          }`}
        >
          <Users class="w-4 h-4" />
          {$t('settings.tabs.users')}
          {#if authEnabled}<span class="w-2 h-2 rounded-full bg-green-400"></span>{/if}
        </button>
        <button
          onclick={() => handleTabChange('backup')}
          class={`px-4 py-2 text-sm font-medium transition-colors border-b-2 -mb-px lg:border-b-0 lg:border-l-2 lg:-ml-px lg:mb-0 lg:justify-start flex items-center gap-2 ${
            activeTab === 'backup'
              ? 'text-bambu-green border-bambu-green'
              : 'text-bambu-gray hover:text-gray-900 dark:hover:text-white border-transparent'
          }`}
        >
          <Database class="w-4 h-4" />
          {$t('settings.tabs.backup')}
          <span
            class={`w-2 h-2 rounded-full ${(cloudAuthStatus?.is_authenticated && githubBackupStatus?.configured && githubBackupStatus?.enabled) || settings?.local_backup_enabled ? 'bg-green-400' : 'bg-gray-500'}`}
          ></span>
        </button>
      </nav>
      <div class="flex-1 min-w-0">
        {#if activeTab === 'general'}
          <div class="flex flex-col lg:flex-row gap-4 lg:gap-6">
            <!-- Left Column - General Settings -->
            <div class="space-y-3 flex-1 lg:max-w-xl">
              <Card id="card-general">
                <CardHeader>
                  <h2 class="text-lg font-semibold text-white">{$t('settings.general')}</h2>
                </CardHeader>
                <CardContent className="space-y-3">
                  <div>
                    <label for="settings-language" class="block text-sm text-bambu-gray mb-1">
                      <Globe class="w-4 h-4 inline mr-1" />
                      {$t('settings.language')}
                    </label>
                    <div class="relative">
                      <select
                        id="settings-language"
                        value={i18n.language}
                        onchange={(e) => {
                          const newLang = e.currentTarget.value;
                          // Block server persist if the user lacks settings:update —
                          // without this guard the fire-and-forget api.updateSettings
                          // call below would 403 silently while a success toast flashed.
                          if (!canUpdate) {
                            e.currentTarget.value = i18n.language;
                            showToast($t('settings.toast.noPermissionUpdate'), 'error');
                            return;
                          }
                          void i18n.changeLanguage(newLang);
                          updateMutation.mutate({ language: newLang });
                        }}
                        class="w-full px-3 py-2 pr-10 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none appearance-none cursor-pointer"
                      >
                        {#each availableLanguages as lang (lang.code)}
                          <option value={lang.code}>
                            {lang.nativeName} ({lang.name})
                          </option>
                        {/each}
                      </select>
                      <ChevronDown
                        class="absolute right-3 top-1/2 -translate-y-1/2 w-4 h-4 text-bambu-gray pointer-events-none"
                      />
                    </div>
                    <p class="text-xs text-bambu-gray mt-1">
                      {$t('settings.languageDescription')}
                    </p>
                  </div>
                  <div>
                    <label for="settings-default-view" class="block text-sm text-bambu-gray mb-1">
                      {$t('settings.defaultView')}
                    </label>
                    <div class="relative">
                      <select
                        id="settings-default-view"
                        value={defaultView}
                        onchange={(e) => handleDefaultViewChange(e.currentTarget.value)}
                        class="w-full px-3 py-2 pr-10 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none appearance-none cursor-pointer"
                      >
                        {#each defaultNavItems as item (item.id)}
                          <option value={item.to}>
                            {$t(item.labelKey)}
                          </option>
                        {/each}
                      </select>
                      <ChevronDown
                        class="absolute right-3 top-1/2 -translate-y-1/2 w-4 h-4 text-bambu-gray pointer-events-none"
                      />
                    </div>
                    <p class="text-xs text-bambu-gray mt-1">
                      {$t('settings.defaultViewDescription')}
                    </p>
                  </div>
                  <div class="grid grid-cols-2 gap-3">
                    <div>
                      <label for="settings-date-format" class="block text-sm text-bambu-gray mb-1">
                        {$t('settings.dateFormat')}
                      </label>
                      <div class="relative">
                        <select
                          id="settings-date-format"
                          value={draft.date_format || 'system'}
                          onchange={(e) =>
                            updateSetting(
                              'date_format',
                              e.currentTarget.value as 'system' | 'us' | 'eu' | 'iso',
                              e.currentTarget,
                            )}
                          class="w-full px-3 py-2 pr-10 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none appearance-none cursor-pointer"
                        >
                          <option value="system">{$t('settings.systemDefault')}</option>
                          <option value="us">{$t('settings.dateFormatUs')}</option>
                          <option value="eu">{$t('settings.dateFormatEu')}</option>
                          <option value="iso">{$t('settings.dateFormatIso')}</option>
                        </select>
                        <ChevronDown
                          class="absolute right-3 top-1/2 -translate-y-1/2 w-4 h-4 text-bambu-gray pointer-events-none"
                        />
                      </div>
                    </div>
                    <div>
                      <label for="settings-time-format" class="block text-sm text-bambu-gray mb-1">
                        {$t('settings.timeFormat')}
                      </label>
                      <div class="relative">
                        <select
                          id="settings-time-format"
                          value={draft.time_format || 'system'}
                          onchange={(e) =>
                            updateSetting(
                              'time_format',
                              e.currentTarget.value as 'system' | '12h' | '24h',
                              e.currentTarget,
                            )}
                          class="w-full px-3 py-2 pr-10 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none appearance-none cursor-pointer"
                        >
                          <option value="system">{$t('settings.systemDefault')}</option>
                          <option value="12h">{$t('settings.timeFormat12')}</option>
                          <option value="24h">{$t('settings.timeFormat24')}</option>
                        </select>
                        <ChevronDown
                          class="absolute right-3 top-1/2 -translate-y-1/2 w-4 h-4 text-bambu-gray pointer-events-none"
                        />
                      </div>
                    </div>
                  </div>
                  <div>
                    <label for="settings-default-printer" class="block text-sm text-bambu-gray mb-1">
                      {$t('settings.defaultPrinter')}
                    </label>
                    <div class="relative">
                      <select
                        id="settings-default-printer"
                        value={draft.default_printer_id ?? ''}
                        onchange={(e) =>
                          updateSetting(
                            'default_printer_id',
                            e.currentTarget.value ? Number(e.currentTarget.value) : null,
                            e.currentTarget,
                          )}
                        class="w-full px-3 py-2 pr-10 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none appearance-none cursor-pointer"
                      >
                        <option value="">{$t('settings.noDefaultPrinter')}</option>
                        {#each printers ?? [] as printer (printer.id)}
                          <option value={printer.id}>
                            {printer.name}
                          </option>
                        {/each}
                      </select>
                      <ChevronDown
                        class="absolute right-3 top-1/2 -translate-y-1/2 w-4 h-4 text-bambu-gray pointer-events-none"
                      />
                    </div>
                    <p class="text-xs text-bambu-gray mt-1">
                      {$t('settings.defaultPrinterDescription')}
                    </p>
                  </div>
                </CardContent>
              </Card>

              <Card id="card-appearance">
                <CardHeader>
                  <h2 class="text-lg font-semibold text-white flex items-center gap-2">
                    <Palette class="w-5 h-5" />
                    {$t('settings.appearance')}
                  </h2>
                </CardHeader>
                <CardContent className="space-y-3">
                  <!-- Theme Mode Selector -->
                  <div class="flex items-center gap-2 mb-2">
                    <span class="text-sm text-bambu-gray">{$t('settings.theme')}:</span>
                    <div class="flex gap-1">
                      {#each [{ id: 'dark', label: $t('settings.themeDark') }, { id: 'light', label: $t('settings.themeLight') }, { id: 'system', label: $t('settings.themeSystem') }] as const as { id, label } (id)}
                        <button
                          onclick={() => {
                            setTheme(id);
                            showToast($t('settings.toast.settingsSaved'), 'success');
                          }}
                          class={`px-3 py-1 text-xs rounded-lg border transition-colors ${mode === id ? 'border-bambu-green bg-bambu-green/10 text-bambu-green' : 'border-gray-300 dark:border-bambu-dark-tertiary text-gray-500 dark:text-bambu-gray hover:text-gray-900 dark:hover:text-white cursor-pointer'}`}
                        >
                          {label}
                        </button>
                      {/each}
                    </div>
                  </div>

                  <!-- Dark Mode Settings -->
                  <div
                    class={`space-y-3 p-4 rounded-lg border ${resolvedMode === 'dark' ? 'border-bambu-green bg-bambu-green/5' : 'border-bambu-dark-tertiary'}`}
                  >
                    <h3
                      id="settings-dark-mode-heading"
                      class="text-sm font-medium text-white flex items-center gap-2"
                    >
                      {$t('settings.darkMode')}
                      {#if resolvedMode === 'dark'}<span aria-hidden="true" class="text-xs text-bambu-green">
                          {$t('settings.active')}
                        </span>{/if}
                    </h3>
                    <div class="grid grid-cols-3 gap-3">
                      <div>
                        <label
                          id="settings-dark-background-label"
                          for="settings-dark-background"
                          class="block text-xs text-bambu-gray mb-1"
                        >
                          {$t('settings.background')}
                        </label>
                        <select
                          id="settings-dark-background"
                          disabled={!canUpdate}
                          aria-labelledby="settings-dark-mode-heading settings-dark-background-label"
                          value={darkBackground}
                          onchange={(e) => {
                            updateMutation.mutate({
                              dark_background: e.currentTarget.value as DarkBackground,
                            });
                          }}
                          class="w-full px-2 py-1.5 text-sm bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none"
                        >
                          <option value="neutral">{$t('settings.bgNeutral')}</option>
                          <option value="warm">{$t('settings.bgWarm')}</option>
                          <option value="cool">{$t('settings.bgCool')}</option>
                          <option value="oled">{$t('settings.bgOled')}</option>
                          <option value="slate">{$t('settings.bgSlate')}</option>
                          <option value="forest">{$t('settings.bgForest')}</option>
                        </select>
                      </div>
                      <div>
                        <label
                          id="settings-dark-accent-label"
                          for="settings-dark-accent"
                          class="block text-xs text-bambu-gray mb-1"
                        >
                          {$t('settings.accent')}
                        </label>
                        <select
                          id="settings-dark-accent"
                          disabled={!canUpdate}
                          aria-labelledby="settings-dark-mode-heading settings-dark-accent-label"
                          value={darkAccent}
                          onchange={(e) => {
                            updateMutation.mutate({ dark_accent: e.currentTarget.value as ThemeAccent });
                          }}
                          class="w-full px-2 py-1.5 text-sm bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none"
                        >
                          <option value="green">{$t('settings.accentGreen')}</option>
                          <option value="teal">{$t('settings.accentTeal')}</option>
                          <option value="blue">{$t('settings.accentBlue')}</option>
                          <option value="orange">{$t('settings.accentOrange')}</option>
                          <option value="purple">{$t('settings.accentPurple')}</option>
                          <option value="red">{$t('settings.accentRed')}</option>
                        </select>
                      </div>
                      <div>
                        <label
                          id="settings-dark-style-label"
                          for="settings-dark-style"
                          class="block text-xs text-bambu-gray mb-1"
                        >
                          {$t('settings.style')}
                        </label>
                        <select
                          id="settings-dark-style"
                          disabled={!canUpdate}
                          aria-labelledby="settings-dark-mode-heading settings-dark-style-label"
                          value={darkStyle}
                          onchange={(e) => {
                            updateMutation.mutate({ dark_style: e.currentTarget.value as ThemeStyle });
                          }}
                          class="w-full px-2 py-1.5 text-sm bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none"
                        >
                          <option value="classic">{$t('settings.styleClassic')}</option>
                          <option value="glow">{$t('settings.styleGlow')}</option>
                          <option value="vibrant">{$t('settings.styleVibrant')}</option>
                        </select>
                      </div>
                    </div>
                  </div>

                  <!-- Light Mode Settings -->
                  <div
                    class={`space-y-3 p-4 rounded-lg border ${resolvedMode === 'light' ? 'border-bambu-green bg-bambu-green/5' : 'border-bambu-dark-tertiary'}`}
                  >
                    <h3
                      id="settings-light-mode-heading"
                      class="text-sm font-medium text-white flex items-center gap-2"
                    >
                      {$t('settings.lightMode')}
                      {#if resolvedMode === 'light'}<span aria-hidden="true" class="text-xs text-bambu-green">
                          {$t('settings.active')}
                        </span>{/if}
                    </h3>
                    <div class="grid grid-cols-3 gap-3">
                      <div>
                        <label
                          id="settings-light-background-label"
                          for="settings-light-background"
                          class="block text-xs text-bambu-gray mb-1"
                        >
                          {$t('settings.background')}
                        </label>
                        <select
                          id="settings-light-background"
                          disabled={!canUpdate}
                          aria-labelledby="settings-light-mode-heading settings-light-background-label"
                          value={lightBackground}
                          onchange={(e) => {
                            updateMutation.mutate({
                              light_background: e.currentTarget.value as LightBackground,
                            });
                          }}
                          class="w-full px-2 py-1.5 text-sm bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none"
                        >
                          <option value="neutral">{$t('settings.bgNeutral')}</option>
                          <option value="warm">{$t('settings.bgWarm')}</option>
                          <option value="cool">{$t('settings.bgCool')}</option>
                        </select>
                      </div>
                      <div>
                        <label
                          id="settings-light-accent-label"
                          for="settings-light-accent"
                          class="block text-xs text-bambu-gray mb-1"
                        >
                          {$t('settings.accent')}
                        </label>
                        <select
                          id="settings-light-accent"
                          disabled={!canUpdate}
                          aria-labelledby="settings-light-mode-heading settings-light-accent-label"
                          value={lightAccent}
                          onchange={(e) => {
                            updateMutation.mutate({ light_accent: e.currentTarget.value as ThemeAccent });
                          }}
                          class="w-full px-2 py-1.5 text-sm bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none"
                        >
                          <option value="green">{$t('settings.accentGreen')}</option>
                          <option value="teal">{$t('settings.accentTeal')}</option>
                          <option value="blue">{$t('settings.accentBlue')}</option>
                          <option value="orange">{$t('settings.accentOrange')}</option>
                          <option value="purple">{$t('settings.accentPurple')}</option>
                          <option value="red">{$t('settings.accentRed')}</option>
                        </select>
                      </div>
                      <div>
                        <label
                          id="settings-light-style-label"
                          for="settings-light-style"
                          class="block text-xs text-bambu-gray mb-1"
                        >
                          {$t('settings.style')}
                        </label>
                        <select
                          id="settings-light-style"
                          disabled={!canUpdate}
                          aria-labelledby="settings-light-mode-heading settings-light-style-label"
                          value={lightStyle}
                          onchange={(e) => {
                            updateMutation.mutate({ light_style: e.currentTarget.value as ThemeStyle });
                          }}
                          class="w-full px-2 py-1.5 text-sm bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none"
                        >
                          <option value="classic">{$t('settings.styleClassic')}</option>
                          <option value="glow">{$t('settings.styleGlow')}</option>
                          <option value="vibrant">{$t('settings.styleVibrant')}</option>
                        </select>
                      </div>
                    </div>
                  </div>

                  <p class="text-xs text-bambu-gray">
                    {$t('settings.themeToggleHint')}
                  </p>
                </CardContent>
              </Card>

              <Card id="card-archive">
                <CardHeader>
                  <h2 class="text-lg font-semibold text-white">{$t('settings.archiveSettings')}</h2>
                </CardHeader>
                <CardContent className="space-y-3">
                  <div class="flex items-center justify-between">
                    <div>
                      <label for="settings-auto-archive" class="text-white">
                        {$t('settings.autoArchivePrints')}
                      </label>
                      <p class="text-sm text-bambu-gray">
                        {$t('settings.autoArchiveDescription')}
                      </p>
                    </div>
                    <label class="relative inline-flex items-center cursor-pointer">
                      <input
                        id="settings-auto-archive"
                        type="checkbox"
                        checked={draft.auto_archive}
                        onchange={(e) =>
                          updateSetting('auto_archive', e.currentTarget.checked, e.currentTarget)}
                        class="sr-only peer"
                      />
                      <div
                        class="w-11 h-6 bg-bambu-dark-tertiary peer-focus:outline-none rounded-full peer peer-checked:after:translate-x-full peer-checked:after:border-white after:content-[''] after:absolute after:top-[2px] after:left-[2px] after:bg-white after:rounded-full after:h-5 after:w-5 after:transition-all peer-checked:bg-bambu-green"
                      ></div>
                    </label>
                  </div>
                  <div class="flex items-center justify-between">
                    <div>
                      <label for="settings-save-thumbnails" class="text-white">
                        {$t('settings.saveThumbnails')}
                      </label>
                      <p class="text-sm text-bambu-gray">
                        {$t('settings.saveThumbnailsDescription')}
                      </p>
                    </div>
                    <label class="relative inline-flex items-center cursor-pointer">
                      <input
                        id="settings-save-thumbnails"
                        type="checkbox"
                        checked={draft.save_thumbnails}
                        onchange={(e) =>
                          updateSetting('save_thumbnails', e.currentTarget.checked, e.currentTarget)}
                        class="sr-only peer"
                      />
                      <div
                        class="w-11 h-6 bg-bambu-dark-tertiary peer-focus:outline-none rounded-full peer peer-checked:after:translate-x-full peer-checked:after:border-white after:content-[''] after:absolute after:top-[2px] after:left-[2px] after:bg-white after:rounded-full after:h-5 after:w-5 after:transition-all peer-checked:bg-bambu-green"
                      ></div>
                    </label>
                  </div>
                  <div class="flex items-center justify-between">
                    <div>
                      <label for="settings-capture-finish-photo" class="text-white">
                        {$t('settings.captureFinishPhoto')}
                      </label>
                      <p class="text-sm text-bambu-gray">
                        {$t('settings.captureFinishPhotoDescription')}
                      </p>
                    </div>
                    <label class="relative inline-flex items-center cursor-pointer">
                      <input
                        id="settings-capture-finish-photo"
                        type="checkbox"
                        checked={draft.capture_finish_photo}
                        onchange={(e) =>
                          updateSetting('capture_finish_photo', e.currentTarget.checked, e.currentTarget)}
                        class="sr-only peer"
                      />
                      <div
                        class="w-11 h-6 bg-bambu-dark-tertiary peer-focus:outline-none rounded-full peer peer-checked:after:translate-x-full peer-checked:after:border-white after:content-[''] after:absolute after:top-[2px] after:left-[2px] after:bg-white after:rounded-full after:h-5 after:w-5 after:transition-all peer-checked:bg-bambu-green"
                      ></div>
                    </label>
                  </div>
                  {#if draft.capture_finish_photo && ffmpegStatus && !ffmpegStatus.installed}<div
                      class="flex items-start gap-2 p-3 bg-yellow-500/10 border border-yellow-500/30 rounded-lg"
                    >
                      <AlertTriangle class="w-5 h-5 text-yellow-500 flex-shrink-0 mt-0.5" />
                      <div class="text-sm">
                        <p class="text-yellow-500 font-medium">{$t('settings.ffmpegNotInstalled')}</p>
                        <p class="text-bambu-gray mt-1">
                          {$t('settings.ffmpegRequired')}
                        </p>
                      </div>
                    </div>{/if}

                  <!-- Archive auto-purge (#1008 follow-up). Admin-only — gated on
                  archives:delete_all. Hard-deletes archives older than the
                  configured age threshold once per 24h. -->
                  {#if canPurgeArchives && archivePurgeSettings}<div
                      class="border-t border-bambu-dark-tertiary pt-3 mt-3 space-y-3"
                    >
                      <div class="flex items-center justify-between">
                        <div>
                          <label for="settings-archive-auto-purge" class="text-white">
                            {$t('archiveAutoPurge.enableLabel')}
                          </label>
                          <p class="text-sm text-bambu-gray">{$t('archiveAutoPurge.enableDescription')}</p>
                        </div>
                        <label class="relative inline-flex items-center cursor-pointer">
                          <input
                            id="settings-archive-auto-purge"
                            type="checkbox"
                            checked={archivePurgeSettings.enabled}
                            onchange={(e) => saveArchivePurgeSettings({ enabled: e.currentTarget.checked })}
                            class="sr-only peer"
                          />
                          <div
                            class="w-11 h-6 bg-bambu-dark-tertiary peer-focus:outline-none rounded-full peer peer-checked:after:translate-x-full peer-checked:after:border-white after:content-[''] after:absolute after:top-[2px] after:left-[2px] after:bg-white after:rounded-full after:h-5 after:w-5 after:transition-all peer-checked:bg-bambu-green"
                          ></div>
                        </label>
                      </div>

                      <div>
                        <label
                          for="settings-archive-auto-purge-days"
                          class="block text-sm text-bambu-gray mb-1"
                        >
                          {$t('archiveAutoPurge.ageLabel')}
                        </label>
                        <div class="flex items-center gap-2">
                          <input
                            id="settings-archive-auto-purge-days"
                            type="number"
                            min={7}
                            max={3650}
                            disabled={!archivePurgeSettings.enabled}
                            value={archivePurgeSettings.days}
                            oninput={(e) =>
                              saveArchivePurgeSettings({
                                days: Math.max(
                                  7,
                                  Math.min(3650, parseInt(e.currentTarget.value || '0', 10) || 0),
                                ),
                              })}
                            class="w-24 px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none disabled:opacity-50"
                          />
                          <span class="text-bambu-gray">{$t('archiveAutoPurge.days')}</span>
                        </div>
                        <p class="text-xs text-bambu-gray mt-1">
                          {$t('archiveAutoPurge.ageDescription')}
                        </p>
                      </div>

                      <label class="flex items-start gap-2 cursor-pointer">
                        <input
                          type="checkbox"
                          disabled={!archivePurgeSettings.enabled}
                          checked={archivePurgeSettings.purge_stats}
                          onchange={(e) => saveArchivePurgeSettings({ purge_stats: e.currentTarget.checked })}
                          class="mt-0.5 shrink-0 disabled:opacity-50"
                        />
                        <span class="text-sm">
                          <span class="text-white block">{$t('archiveAutoPurge.purgeStatsLabel')}</span>
                          <span class="text-xs text-bambu-gray block mt-0.5">
                            {$t('archiveAutoPurge.purgeStatsDescription')}
                          </span>
                        </span>
                      </label>
                    </div>{/if}
                </CardContent>
              </Card>
            </div>

            <!-- Second Column - Camera, Cost, AMS & Spoolman -->
            <div class="space-y-3 flex-1 lg:max-w-md">
              <!-- Camera Settings -->
              <Card id="card-camera">
                <CardHeader>
                  <h2 class="text-lg font-semibold text-white flex items-center gap-2">
                    <Video class="w-5 h-5 text-bambu-green" />
                    {$t('settings.camera')}
                  </h2>
                </CardHeader>
                <CardContent className="space-y-3">
                  <div>
                    <label for="settings-camera-view-mode" class="block text-sm text-bambu-gray mb-1">
                      {$t('settings.cameraViewMode')}
                    </label>
                    <select
                      id="settings-camera-view-mode"
                      value={draft.camera_view_mode ?? 'window'}
                      onchange={(e) =>
                        updateSetting(
                          'camera_view_mode',
                          e.currentTarget.value as 'window' | 'embedded',
                          e.currentTarget,
                        )}
                      class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none"
                    >
                      <option value="window">{$t('settings.newWindow')}</option>
                      <option value="embedded">{$t('settings.embeddedOverlay')}</option>
                    </select>
                    <p class="text-xs text-bambu-gray mt-1">
                      {draft.camera_view_mode === 'embedded'
                        ? $t('settings.cameraOverlayDescription')
                        : $t('settings.cameraWindowDescription')}
                    </p>
                  </div>

                  <!-- External Cameras Section -->
                  <div class="border-t border-bambu-dark-tertiary pt-4 mt-4">
                    <h3 class="text-sm font-medium text-white mb-2">{$t('settings.externalCameras')}</h3>
                    <p class="text-xs text-bambu-gray mb-3">
                      {$t('settings.externalCamerasDescription')}
                    </p>

                    {#if printers && printers.length > 0}<div class="space-y-3">
                        {#each printers.filter((printer) => printer.provider === 'moonraker') as printer (printer.id)}
                          <MoonrakerCameraSettings {printer} />
                        {/each}
                        {#each printers.filter((printer) => printer.provider !== 'moonraker') as printer (printer.id)}
                          <div class="p-3 bg-bambu-dark rounded-lg">
                            <div class="flex items-center justify-between mb-2">
                              <span class="text-white font-medium text-sm">{printer.name}</span>
                              <label class="relative inline-flex items-center cursor-pointer">
                                <input
                                  type="checkbox"
                                  checked={printer.external_camera_enabled}
                                  onchange={(e) =>
                                    handleUpdatePrinterCamera(printer.id, {
                                      enabled: e.currentTarget.checked,
                                    })}
                                  class="sr-only peer"
                                />
                                <div
                                  class="w-9 h-5 bg-bambu-dark-tertiary peer-focus:outline-none rounded-full peer peer-checked:after:translate-x-full peer-checked:after:border-white after:content-[''] after:absolute after:top-[2px] after:left-[2px] after:bg-white after:border-gray-300 after:border after:rounded-full after:h-4 after:w-4 after:transition-all peer-checked:bg-bambu-green"
                                ></div>
                              </label>
                            </div>

                            {#if printer.external_camera_enabled}<div class="space-y-2 mt-2">
                                <input
                                  type="text"
                                  placeholder={printer.external_camera_type === 'usb'
                                    ? $t('settings.cameraPlaceholderUsb')
                                    : $t('settings.cameraPlaceholderUrl')}
                                  value={localCameraUrls[printer.id] ?? printer.external_camera_url ?? ''}
                                  oninput={(e) => handleCameraUrlChange(printer.id, e.currentTarget.value)}
                                  class="w-full px-3 py-2 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded text-white text-sm focus:border-bambu-green focus:outline-none"
                                />
                                <div class="flex gap-2">
                                  <select
                                    value={printer.external_camera_type || 'mjpeg'}
                                    onchange={(e) =>
                                      handleUpdatePrinterCamera(printer.id, { type: e.currentTarget.value })}
                                    class="flex-1 px-3 py-2 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded text-white text-sm focus:border-bambu-green focus:outline-none"
                                  >
                                    <option value="mjpeg">{$t('settings.cameraTypeMjpeg')}</option>
                                    <option value="rtsp">{$t('settings.cameraTypeRtsp')}</option>
                                    <option value="snapshot">{$t('settings.cameraTypeSnapshot')}</option>
                                    <option value="usb">{$t('settings.cameraTypeUsb')}</option>
                                  </select>
                                  <Button
                                    size="sm"
                                    variant="secondary"
                                    onclick={() =>
                                      handleTestExternalCamera(
                                        printer.id,
                                        localCameraUrls[printer.id] ?? printer.external_camera_url ?? '',
                                        printer.external_camera_type || 'mjpeg',
                                      )}
                                    disabled={extCameraTestLoading[printer.id] ||
                                      !(localCameraUrls[printer.id] ?? printer.external_camera_url)}
                                  >
                                    {#if extCameraTestLoading[printer.id]}<Loader2
                                        class="w-4 h-4 animate-spin"
                                      />{:else}{$t('settings.test')}{/if}
                                  </Button>
                                </div>
                                {#if extCameraTestResults[printer.id]}<div
                                    class={`text-xs flex items-center gap-1 ${extCameraTestResults[printer.id]?.success ? 'text-green-500' : 'text-red-500'}`}
                                  >
                                    {#if extCameraTestResults[printer.id]?.success}
                                      <CheckCircle class="w-3 h-3" />
                                      {$t(
                                        'settings.connected',
                                      )}{#if extCameraTestResults[printer.id]?.resolution}{` (${extCameraTestResults[printer.id]?.resolution})`}{/if}
                                    {:else}
                                      <XCircle class="w-3 h-3" />
                                      {extCameraTestResults[printer.id]?.error ||
                                        $t('settings.toast.connectionFailed')}
                                    {/if}
                                  </div>{/if}
                                {#if printer.external_camera_type === 'mjpeg' || printer.external_camera_type === 'rtsp' || printer.external_camera_type === 'usb'}<div
                                    class="space-y-1"
                                  >
                                    <label
                                      for={`settings-camera-snapshot-url-${printer.id}`}
                                      class="text-xs text-bambu-gray"
                                    >
                                      {$t('settings.cameraSnapshotUrl', 'Snapshot URL (optional)')}
                                    </label>
                                    <div class="flex gap-2">
                                      <input
                                        id={`settings-camera-snapshot-url-${printer.id}`}
                                        type="text"
                                        placeholder={$t(
                                          'settings.cameraSnapshotUrlPlaceholder',
                                          'http://192.168.1.61:1984/api/frame.jpeg?src=printer',
                                        )}
                                        value={localSnapshotUrls[printer.id] ??
                                          printer.external_camera_snapshot_url ??
                                          ''}
                                        oninput={(e) =>
                                          handleSnapshotUrlChange(printer.id, e.currentTarget.value)}
                                        class="flex-1 px-3 py-2 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded text-white text-sm focus:border-bambu-green focus:outline-none"
                                      />
                                      <Button
                                        size="sm"
                                        variant="secondary"
                                        onclick={() =>
                                          handleTestExternalCamera(
                                            printer.id,
                                            localSnapshotUrls[printer.id] ??
                                              printer.external_camera_snapshot_url ??
                                              '',
                                            'snapshot',
                                          )}
                                        disabled={extCameraTestLoading[printer.id] ||
                                          !(
                                            localSnapshotUrls[printer.id] ??
                                            printer.external_camera_snapshot_url
                                          )}
                                      >
                                        {#if extCameraTestLoading[printer.id]}<Loader2
                                            class="w-4 h-4 animate-spin"
                                          />{:else}{$t('settings.test')}{/if}
                                      </Button>
                                    </div>
                                    <p class="text-xs text-bambu-gray opacity-75">
                                      {$t(
                                        'settings.cameraSnapshotUrlHelp',
                                        'Single-frame URL used for notification thumbnails, finish photos, timelapse and plate detection. Leave blank to capture from the live stream above. Useful for go2rtc (/api/frame.jpeg) and IP cameras with a dedicated snapshot endpoint.',
                                      )}
                                    </p>
                                  </div>{/if}
                                <div class="flex items-center gap-2">
                                  <label
                                    for={`settings-camera-rotation-${printer.id}`}
                                    class="text-xs text-bambu-gray"
                                  >
                                    {$t('settings.cameraRotation')}
                                  </label>
                                  <select
                                    id={`settings-camera-rotation-${printer.id}`}
                                    value={printer.camera_rotation || 0}
                                    onchange={(e) =>
                                      handleUpdatePrinterCamera(printer.id, {
                                        rotation: parseInt(e.currentTarget.value),
                                      })}
                                    class="px-2 py-1 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded text-white text-xs focus:border-bambu-green focus:outline-none"
                                  >
                                    <option value={0}>0°</option>
                                    <option value={90}>90°</option>
                                    <option value={180}>180°</option>
                                    <option value={270}>270°</option>
                                  </select>
                                </div>
                              </div>{/if}
                          </div>
                        {/each}
                      </div>{:else}<p class="text-xs text-bambu-gray italic">
                        {$t('settings.noPrintersConfigured')}
                      </p>{/if}
                  </div>
                </CardContent>
              </Card>

              <Card id="card-cost">
                <CardHeader>
                  <h2 class="text-lg font-semibold text-white">{$t('settings.costTracking')}</h2>
                </CardHeader>
                <CardContent className="space-y-3">
                  <div>
                    <label for="settings-currency" class="block text-sm text-bambu-gray mb-1">
                      {$t('settings.currency')}
                    </label>
                    <select
                      id="settings-currency"
                      value={draft.currency}
                      onchange={(e) => updateSetting('currency', e.currentTarget.value, e.currentTarget)}
                      class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none"
                    >
                      {#each SUPPORTED_CURRENCIES as c (c.code)}
                        <option value={c.code}>{c.label}</option>
                      {/each}
                    </select>
                  </div>
                  <div>
                    <label for="settings-default-filament-cost" class="block text-sm text-bambu-gray mb-1">
                      {$t('settings.defaultFilamentCost')}
                    </label>
                    <div class="relative">
                      <span
                        class="absolute left-3 top-1/2 -translate-y-1/2 text-bambu-gray text-sm pointer-events-none"
                      >
                        {getCurrencySymbol(draft.currency)}
                      </span>
                      <input
                        id="settings-default-filament-cost"
                        type="number"
                        step="0.01"
                        min="0"
                        value={draft.default_filament_cost}
                        oninput={(e) =>
                          updateSetting('default_filament_cost', parseFloat(e.currentTarget.value) || 0)}
                        style:padding-left={`${Math.max(2, getCurrencySymbol(draft.currency).length * 0.6 + 1)}rem`}
                        class="w-full pr-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none"
                      />
                    </div>
                  </div>
                  <div>
                    <label for="settings-electricity-cost" class="block text-sm text-bambu-gray mb-1">
                      {$t('settings.electricityCost')}
                    </label>
                    <div class="relative">
                      <span
                        class="absolute left-3 top-1/2 -translate-y-1/2 text-bambu-gray text-sm pointer-events-none"
                      >
                        {getCurrencySymbol(draft.currency)}
                      </span>
                      <input
                        id="settings-electricity-cost"
                        type="number"
                        step="0.001"
                        min="0"
                        value={draft.energy_cost_per_kwh}
                        oninput={(e) =>
                          updateSetting('energy_cost_per_kwh', parseFloat(e.currentTarget.value) || 0)}
                        style:padding-left={`${Math.max(2, getCurrencySymbol(draft.currency).length * 0.6 + 1)}rem`}
                        class="w-full pr-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none"
                      />
                    </div>
                  </div>
                  <div>
                    <label for="settings-energy-display-mode" class="block text-sm text-bambu-gray mb-1">
                      {$t('settings.energyDisplayMode')}
                    </label>
                    <select
                      id="settings-energy-display-mode"
                      value={draft.energy_tracking_mode || 'total'}
                      onchange={(e) =>
                        updateSetting(
                          'energy_tracking_mode',
                          e.currentTarget.value as 'print' | 'total',
                          e.currentTarget,
                        )}
                      class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none"
                    >
                      <option value="print">{$t('settings.printsOnly')}</option>
                      <option value="total">{$t('settings.totalConsumption')}</option>
                    </select>
                    <p class="text-xs text-bambu-gray mt-1">
                      {draft.energy_tracking_mode === 'print'
                        ? $t('settings.energyModePrintDescription')
                        : $t('settings.energyModeTotalDescription')}
                    </p>
                  </div>
                </CardContent>
              </Card>

              <!-- File Manager Settings -->
              <Card id="card-filemanager">
                <CardHeader>
                  <h2 class="text-lg font-semibold text-white flex items-center gap-2">
                    <FileText class="w-5 h-5 text-bambu-green" />
                    {$t('settings.fileManager')}
                  </h2>
                </CardHeader>
                <CardContent className="space-y-3">
                  <!-- Archive Mode -->
                  <div>
                    <label for="settings-create-archive-entry" class="block text-sm text-bambu-gray mb-1">
                      {$t('settings.createArchiveEntry')}
                    </label>
                    <select
                      id="settings-create-archive-entry"
                      value={draft.library_archive_mode ?? 'ask'}
                      onchange={(e) =>
                        updateSetting(
                          'library_archive_mode',
                          e.currentTarget.value as 'always' | 'never' | 'ask',
                          e.currentTarget,
                        )}
                      class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none"
                    >
                      <option value="always">{$t('settings.archiveMode.always')}</option>
                      <option value="never">{$t('settings.archiveMode.never')}</option>
                      <option value="ask">{$t('settings.archiveMode.ask')}</option>
                    </select>
                    <p class="text-xs text-bambu-gray mt-1">
                      {$t('settings.createArchiveEntryDescription')}
                    </p>
                  </div>

                  <!-- Disk Space Warning Threshold -->
                  <div>
                    <label for="settings-low-disk-space-warning" class="block text-sm text-bambu-gray mb-1">
                      {$t('settings.lowDiskSpaceWarning')}
                    </label>
                    <div class="flex items-center gap-2">
                      <input
                        id="settings-low-disk-space-warning"
                        type="number"
                        min="0.5"
                        max="100"
                        step="0.5"
                        value={draft.library_disk_warning_gb ?? 5}
                        oninput={(e) =>
                          updateSetting(
                            'library_disk_warning_gb',
                            parseFloat(e.currentTarget.value) || 5,
                            e.currentTarget,
                          )}
                        class="w-24 px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none"
                      />
                      <span class="text-bambu-gray">GB</span>
                    </div>
                    <p class="text-xs text-bambu-gray mt-1">
                      {$t('settings.lowDiskSpaceDescription')}
                    </p>
                  </div>

                  <!-- Auto-purge (#1008). Admin-only — users without library:purge
                  don't see this section since they can't trigger a bulk purge
                  even manually. -->
                  {#if canPurge && trashSettings}<div
                      class="border-t border-bambu-dark-tertiary pt-3 mt-3 space-y-3"
                    >
                      <div class="flex items-center justify-between">
                        <div>
                          <label for="settings-library-auto-purge" class="text-white">
                            {$t('libraryAutoPurge.enableLabel')}
                          </label>
                          <p class="text-sm text-bambu-gray">{$t('libraryAutoPurge.enableDescription')}</p>
                        </div>
                        <label class="relative inline-flex items-center cursor-pointer">
                          <input
                            id="settings-library-auto-purge"
                            type="checkbox"
                            checked={trashSettings.auto_purge_enabled}
                            onchange={(e) =>
                              saveTrashSettings({ auto_purge_enabled: e.currentTarget.checked })}
                            class="sr-only peer"
                          />
                          <div
                            class="w-11 h-6 bg-bambu-dark-tertiary peer-focus:outline-none rounded-full peer peer-checked:after:translate-x-full peer-checked:after:border-white after:content-[''] after:absolute after:top-[2px] after:left-[2px] after:bg-white after:rounded-full after:h-5 after:w-5 after:transition-all peer-checked:bg-bambu-green"
                          ></div>
                        </label>
                      </div>

                      <div>
                        <label
                          for="settings-library-auto-purge-days"
                          class="block text-sm text-bambu-gray mb-1"
                        >
                          {$t('libraryAutoPurge.ageLabel')}
                        </label>
                        <div class="flex items-center gap-2">
                          <input
                            id="settings-library-auto-purge-days"
                            type="number"
                            min={7}
                            max={3650}
                            disabled={!trashSettings.auto_purge_enabled}
                            value={trashSettings.auto_purge_days}
                            oninput={(e) =>
                              saveTrashSettings({
                                auto_purge_days: Math.max(
                                  7,
                                  Math.min(3650, parseInt(e.currentTarget.value || '0', 10) || 0),
                                ),
                              })}
                            class="w-24 px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none disabled:opacity-50"
                          />
                          <span class="text-bambu-gray">{$t('libraryAutoPurge.days')}</span>
                        </div>
                        <p class="text-xs text-bambu-gray mt-1">
                          {$t('libraryAutoPurge.ageDescription')}
                        </p>
                      </div>

                      <label class="flex items-center gap-2 text-sm text-white cursor-pointer">
                        <input
                          type="checkbox"
                          disabled={!trashSettings.auto_purge_enabled}
                          checked={trashSettings.auto_purge_include_never_printed}
                          onchange={(e) =>
                            saveTrashSettings({ auto_purge_include_never_printed: e.currentTarget.checked })}
                          class="rounded border-gray-300 disabled:opacity-50"
                        />
                        {$t('libraryAutoPurge.includeNeverPrinted')}
                      </label>
                    </div>{/if}
                </CardContent>
              </Card>

              <!-- Data Management -->
              <Card id="card-data">
                <CardHeader>
                  <h2 class="text-lg font-semibold text-white">{$t('settings.dataManagement')}</h2>
                </CardHeader>
                <CardContent className="space-y-3">
                  <div class="flex items-center justify-between">
                    <div>
                      <p class="text-white">{$t('settings.clearNotificationLogs')}</p>
                      <p class="text-sm text-bambu-gray">
                        {$t('settings.clearNotificationLogsDescription')}
                      </p>
                    </div>
                    <Button variant="secondary" size="sm" onclick={() => (showClearLogsConfirm = true)}>
                      <Trash2 class="w-4 h-4" />
                      {$t('common.clear')}
                    </Button>
                  </div>
                  <div class="flex items-center justify-between">
                    <div>
                      <p class="text-white">{$t('settings.resetUiPreferences')}</p>
                      <p class="text-sm text-bambu-gray">
                        {$t('settings.resetUiPreferencesDescription')}
                      </p>
                    </div>
                    <Button variant="secondary" size="sm" onclick={() => (showClearStorageConfirm = true)}>
                      <Trash2 class="w-4 h-4" />
                      {$t('settings.reset')}
                    </Button>
                  </div>
                  <div class="pt-4 border-t border-bambu-dark-tertiary">
                    <div class="flex items-center justify-between">
                      <div>
                        <p class="text-white">{$t('settings.storageUsage', 'Storage Usage')}</p>
                        <p class="text-sm text-bambu-gray">
                          {$t('settings.storageUsageDescription', 'Breakdown of data usage by category')}
                        </p>
                      </div>
                      <Button
                        variant="secondary"
                        size="sm"
                        onclick={handleStorageUsageRefresh}
                        disabled={storageUsageFetching || storageUsageRefreshing}
                      >
                        <RefreshCw
                          class={`w-4 h-4 ${storageUsageFetching || storageUsageRefreshing ? 'animate-spin' : ''}`}
                        />
                        {$t('common.refresh', 'Refresh')}
                      </Button>
                    </div>
                    <div class="mt-3">
                      {#if storageUsageLoading}<div class="flex items-center gap-2 text-sm text-bambu-gray">
                          <Loader2 class="w-4 h-4 animate-spin" />
                          {$t('common.loading', 'Loading')}
                        </div>{:else}{#if storageUsage}
                          <div class="w-full h-3 bg-bambu-dark rounded-full overflow-hidden flex">
                            {#each storageUsage.categories.filter((category) => category.bytes > 0) as category, index (category.key)}
                              <div
                                class={`${getStorageColor(category.key, index)} h-full`}
                                style:width={`${category.percent_of_total}%`}
                                title={`${category.label}: ${category.formatted}`}
                              ></div>
                            {/each}
                          </div>
                          <div class="mt-3 flex flex-wrap gap-3">
                            {#each storageUsage.categories.filter((category) => category.bytes > 0) as category, index (category.key)}
                              <div class="flex items-center gap-2 text-xs">
                                <span class={`w-3 h-3 rounded-full ${getStorageColor(category.key, index)}`}
                                ></span>
                                <span class="text-bambu-gray">{category.label}</span>
                                <span class="text-white">{category.formatted}</span>
                                <span class="text-bambu-gray">({category.percent_of_total.toFixed(1)}%)</span>
                              </div>
                            {/each}
                          </div>
                          <div class="mt-2 text-xs text-bambu-gray">
                            {$t('settings.storageUsageTotal', 'Total')}:
                            <span class="text-white">{storageUsage.total_formatted}</span>
                            {#if storageUsage.scan_errors > 0}<span
                                class="ml-2 text-amber-700 dark:text-amber-400"
                              >
                                {$t('settings.storageUsageErrors', 'Scan errors')}: {storageUsage.scan_errors}
                              </span>{/if}
                          </div>
                          {#if storageUsage.other_breakdown?.length > 0}<div class="mt-4">
                              <p class="text-xs text-bambu-gray mb-2">
                                {$t('settings.storageUsageOtherBreakdown', 'Other breakdown')}
                              </p>
                              <div class="space-y-2">
                                {#each storageUsage.other_breakdown as item (`${item.bucket}-${item.kind}`)}
                                  <div class="flex items-center justify-between text-xs">
                                    <div class="flex items-center gap-2">
                                      <span class="text-white">{item.label}</span>
                                      <span
                                        class={`px-2 py-0.5 rounded-full border ${
                                          item.kind === 'system'
                                            ? 'border-slate-500 text-slate-300'
                                            : 'border-bambu-green text-bambu-green'
                                        }`}
                                      >
                                        {item.kind === 'system'
                                          ? $t('settings.storageUsageSystem', 'System')
                                          : $t('settings.storageUsageData', 'Data')}
                                      </span>
                                    </div>
                                    <div class="flex items-center gap-2 text-bambu-gray">
                                      <span class="text-white">{item.formatted}</span>
                                      <span>({item.percent_of_total.toFixed(1)}%)</span>
                                    </div>
                                  </div>
                                {/each}
                              </div>
                            </div>{/if}
                        {:else}<p class="text-sm text-bambu-gray">
                            {$t('settings.storageUsageUnavailable', 'Storage usage data is unavailable')}
                          </p>{/if}{/if}
                    </div>
                  </div>
                  <div class="flex items-center justify-between pt-4 border-t border-bambu-dark-tertiary">
                    <div>
                      <p class="text-white">{$t('settings.backupRestore')}</p>
                      <p class="text-sm text-bambu-gray">
                        {$t('settings.backupRestoreDescription')}
                      </p>
                    </div>
                    <Button variant="secondary" size="sm" onclick={() => handleTabChange('backup')}>
                      <Database class="w-4 h-4" />
                      {$t('settings.goToBackup')}
                    </Button>
                  </div>
                </CardContent>
              </Card>
            </div>

            <!-- Third Column - Updates & Sidebar Links -->
            <div class="space-y-3 flex-1 lg:max-w-sm">
              <Card id="card-updates">
                <CardHeader>
                  <h2 class="text-lg font-semibold text-white">{$t('settings.updates')}</h2>
                </CardHeader>
                <CardContent className="space-y-3">
                  <p class="text-xs font-medium text-bambu-gray uppercase tracking-wider">
                    {$t('settings.printerFirmware')}
                  </p>
                  <div class="flex items-center justify-between">
                    <div>
                      <label for="settings-check-printer-firmware" class="text-white">
                        {$t('settings.checkPrinterFirmware')}
                      </label>
                      <p class="text-sm text-bambu-gray">
                        {$t('settings.checkFirmwareDescription')}
                      </p>
                    </div>
                    <label class="relative inline-flex items-center cursor-pointer">
                      <input
                        id="settings-check-printer-firmware"
                        type="checkbox"
                        checked={draft.check_printer_firmware ?? true}
                        onchange={(e) =>
                          updateSetting('check_printer_firmware', e.currentTarget.checked, e.currentTarget)}
                        class="sr-only peer"
                      />
                      <div
                        class="w-11 h-6 bg-bambu-dark-tertiary peer-focus:outline-none rounded-full peer peer-checked:after:translate-x-full peer-checked:after:border-white after:content-[''] after:absolute after:top-[2px] after:left-[2px] after:bg-white after:rounded-full after:h-5 after:w-5 after:transition-all peer-checked:bg-bambu-green"
                      ></div>
                    </label>
                  </div>
                  <div class="border-t border-bambu-dark-tertiary pt-4">
                    <p class="text-xs font-medium text-bambu-gray uppercase tracking-wider mb-4">
                      {$t('settings.bambuddySoftware')}
                    </p>
                  </div>
                  <div class="flex items-center justify-between">
                    <div>
                      <label for="settings-check-for-updates" class="text-white">
                        {$t('settings.checkForUpdatesLabel')}
                      </label>
                      <p class="text-sm text-bambu-gray">
                        {$t('settings.autoCheckDescription')}
                      </p>
                    </div>
                    <label class="relative inline-flex items-center cursor-pointer">
                      <input
                        id="settings-check-for-updates"
                        type="checkbox"
                        checked={draft.check_updates}
                        onchange={(e) =>
                          updateSetting('check_updates', e.currentTarget.checked, e.currentTarget)}
                        class="sr-only peer"
                      />
                      <div
                        class="w-11 h-6 bg-bambu-dark-tertiary peer-focus:outline-none rounded-full peer peer-checked:after:translate-x-full peer-checked:after:border-white after:content-[''] after:absolute after:top-[2px] after:left-[2px] after:bg-white after:rounded-full after:h-5 after:w-5 after:transition-all peer-checked:bg-bambu-green"
                      ></div>
                    </label>
                  </div>
                  <div
                    class={`flex items-center justify-between ${!draft.check_updates ? 'opacity-50' : ''}`}
                  >
                    <div>
                      <label for="settings-include-beta-updates" class="text-white">
                        {$t('settings.includeBetaUpdates')}
                      </label>
                      <p class="text-sm text-bambu-gray">
                        {$t('settings.includeBetaUpdatesDesc')}
                      </p>
                    </div>
                    <label class="relative inline-flex items-center cursor-pointer">
                      <input
                        id="settings-include-beta-updates"
                        type="checkbox"
                        checked={draft.include_beta_updates ?? false}
                        onchange={(e) =>
                          updateSetting('include_beta_updates', e.currentTarget.checked, e.currentTarget)}
                        disabled={!draft.check_updates}
                        class="sr-only peer"
                      />
                      <div
                        class="w-11 h-6 bg-bambu-dark-tertiary peer-focus:outline-none rounded-full peer peer-checked:after:translate-x-full peer-checked:after:border-white after:content-[''] after:absolute after:top-[2px] after:left-[2px] after:bg-white after:rounded-full after:h-5 after:w-5 after:transition-all peer-checked:bg-bambu-green"
                      ></div>
                    </label>
                  </div>
                  <div>
                    <div class="flex items-center justify-between mb-2">
                      <div>
                        <p class="text-white">{$t('settings.currentVersion')}</p>
                        <p class="text-sm text-bambu-gray">v{versionInfo?.version || '...'}</p>
                      </div>
                      <Button
                        variant="secondary"
                        size="sm"
                        onclick={() => refetchUpdateCheck()}
                        disabled={isCheckingUpdate}
                      >
                        {#if isCheckingUpdate}<Loader2 class="w-4 h-4 animate-spin" />{:else}<RefreshCw
                            class="w-4 h-4"
                          />{/if}
                        {$t('settings.checkNow')}
                      </Button>
                    </div>

                    {#if updateCheck?.update_available}<div
                        class="mt-4 p-3 bg-bambu-green/10 border border-bambu-green/30 rounded-lg"
                      >
                        <div class="flex items-start justify-between">
                          <div>
                            <p class="text-bambu-green font-medium">
                              Update available: v{updateCheck.latest_version}
                            </p>
                            {#if updateCheck.release_name && updateCheck.release_name !== updateCheck.latest_version}<p
                                class="text-sm text-bambu-gray mt-1"
                              >
                                {updateCheck.release_name}
                              </p>{/if}
                          </div>
                          <div class="flex items-center gap-2">
                            {#if updateCheck.release_notes}<button
                                onclick={() => (showReleaseNotes = true)}
                                class="text-bambu-gray hover:text-white transition-colors text-sm underline"
                              >
                                {$t('settings.releaseNotes')}
                              </button>{/if}
                            {#if updateCheck.release_url}<a
                                href={updateCheck.release_url}
                                target="_blank"
                                rel="noopener noreferrer"
                                class="text-bambu-gray hover:text-white transition-colors"
                                title={$t('settings.viewReleaseOnGitHub')}
                              >
                                <ExternalLink class="w-4 h-4" />
                              </a>{/if}
                          </div>
                        </div>

                        {#if updateCheck.is_ha_addon}<div class="mt-3 p-3 bg-bambu-dark-tertiary rounded-lg">
                            <p class="text-sm text-bambu-gray">
                              {$t('settings.updateViaHomeAssistant')}
                            </p>
                          </div>{:else}<div class="mt-3 p-3 bg-bambu-dark-tertiary rounded-lg">
                            <p class="text-sm text-bambu-gray mb-2">
                              {$t('settings.updateViaDocker')}
                            </p>
                            <code class="block text-xs bg-bambu-dark p-2 rounded text-bambu-green font-mono">
                              docker compose pull && docker compose up -d
                            </code>
                          </div>{/if}
                      </div>{:else}{#if updateCheck?.error}<div
                          class="mt-2 p-2 bg-red-50 dark:bg-red-500/10 border border-red-300 dark:border-red-500/30 rounded text-sm text-red-700 dark:text-red-400"
                        >
                          {$t('settings.failedToCheckUpdates', { error: updateCheck.error })}
                        </div>{:else}{#if updateCheck && !updateCheck.update_available}<p
                            class="mt-2 text-sm text-bambu-gray"
                          >
                            {$t('settings.latestVersionRunning')}
                          </p>{/if}{/if}{/if}
                  </div>
                </CardContent>
              </Card>

              <!-- Sidebar Links -->
              <ExternalLinksSettings />
            </div>
          </div>
        {/if}

        <!-- Network Tab -->
        {#if activeTab === 'network' && localSettings}<div class="flex flex-col lg:flex-row gap-6">
            <!-- Left Column - External URL & FTP Retry -->
            <div class="flex-1 lg:max-w-xl space-y-3">
              <NetworkSitesPanel />
              <!-- External URL -->
              <Card id="card-externalurl">
                <CardHeader>
                  <h2 class="text-lg font-semibold text-white flex items-center gap-2">
                    <Globe class="w-5 h-5 text-blue-600 dark:text-blue-400" />
                    {$t('settings.externalUrl')}
                  </h2>
                </CardHeader>
                <CardContent className="space-y-3">
                  <p class="text-sm text-bambu-gray">
                    {$t('settings.externalUrlDescription')}
                  </p>
                  <div>
                    <label for="settings-bambuddy-url" class="block text-sm text-bambu-gray mb-1">
                      {$t('settings.bambuddyUrl')}
                    </label>
                    <input
                      id="settings-bambuddy-url"
                      type="text"
                      value={draft.external_url ?? ''}
                      oninput={(e) => updateSetting('external_url', e.currentTarget.value, e.currentTarget)}
                      placeholder="http://192.168.1.100:8000"
                      class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none"
                    />
                    <p class="text-xs text-bambu-gray mt-1">
                      {$t('settings.externalUrlHint')}
                    </p>
                  </div>
                </CardContent>
              </Card>

              <Card id="card-ftpretry">
                <CardHeader>
                  <h2 class="text-lg font-semibold text-white flex items-center gap-2">
                    <RefreshCw class="w-5 h-5 text-blue-600 dark:text-blue-400" />
                    {$t('settings.ftpRetry')}
                  </h2>
                </CardHeader>
                <CardContent className="space-y-3">
                  <p class="text-sm text-bambu-gray">
                    {$t('settings.ftpRetryDescription')}
                  </p>

                  <div class="flex items-center justify-between">
                    <div>
                      <p class="text-white">{$t('settings.enableRetry')}</p>
                      <p class="text-sm text-bambu-gray">
                        {$t('settings.autoRetryDescription')}
                      </p>
                    </div>
                    <label class="relative inline-flex items-center cursor-pointer">
                      <input
                        type="checkbox"
                        checked={draft.ftp_retry_enabled ?? true}
                        onchange={(e) =>
                          updateSetting('ftp_retry_enabled', e.currentTarget.checked, e.currentTarget)}
                        class="sr-only peer"
                      />
                      <div
                        class="w-11 h-6 bg-bambu-dark-tertiary peer-focus:outline-none rounded-full peer peer-checked:after:translate-x-full peer-checked:after:border-white after:content-[''] after:absolute after:top-[2px] after:left-[2px] after:bg-white after:rounded-full after:h-5 after:w-5 after:transition-all peer-checked:bg-bambu-green"
                      ></div>
                    </label>
                  </div>

                  {#if draft.ftp_retry_enabled}<div
                      class="space-y-3 pt-2 border-t border-bambu-dark-tertiary"
                    >
                      <div>
                        <label for="settings-retry-attempts" class="block text-sm text-bambu-gray mb-1">
                          {$t('settings.retryAttempts')}
                        </label>
                        <div class="relative w-44">
                          <select
                            id="settings-retry-attempts"
                            value={draft.ftp_retry_count ?? 3}
                            onchange={(e) =>
                              updateSetting(
                                'ftp_retry_count',
                                parseInt(e.currentTarget.value),
                                e.currentTarget,
                              )}
                            class="w-full px-3 py-2 pr-10 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none appearance-none cursor-pointer"
                          >
                            {#each [1, 2, 3, 4, 5, 6, 7, 8, 9, 10] as n (n)}
                              <option value={n}>{$t('settings.time', { count: n })}</option>
                            {/each}
                          </select>
                          <ChevronDown
                            class="absolute right-3 top-1/2 -translate-y-1/2 w-4 h-4 text-bambu-gray pointer-events-none"
                          />
                        </div>
                      </div>

                      <div>
                        <label for="settings-retry-delay" class="block text-sm text-bambu-gray mb-1">
                          {$t('settings.retryDelay')}
                        </label>
                        <div class="relative w-44">
                          <select
                            id="settings-retry-delay"
                            value={draft.ftp_retry_delay ?? 2}
                            onchange={(e) =>
                              updateSetting(
                                'ftp_retry_delay',
                                parseInt(e.currentTarget.value),
                                e.currentTarget,
                              )}
                            class="w-full px-3 py-2 pr-10 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none appearance-none cursor-pointer"
                          >
                            {#each [1, 2, 3, 5, 10, 15, 20, 30] as n (n)}
                              <option value={n}>{$t('settings.second', { count: n })}</option>
                            {/each}
                          </select>
                          <ChevronDown
                            class="absolute right-3 top-1/2 -translate-y-1/2 w-4 h-4 text-bambu-gray pointer-events-none"
                          />
                        </div>
                      </div>
                      <div>
                        <label for="settings-connection-timeout" class="block text-sm text-bambu-gray mb-1">
                          {$t('settings.connectionTimeout')}
                        </label>
                        <div class="relative w-44">
                          <select
                            id="settings-connection-timeout"
                            value={draft.ftp_timeout ?? 30}
                            onchange={(e) =>
                              updateSetting('ftp_timeout', parseInt(e.currentTarget.value), e.currentTarget)}
                            class="w-full px-3 py-2 pr-10 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none appearance-none cursor-pointer"
                          >
                            {#each [10, 15, 20, 30, 45, 60, 90, 120, 180, 300] as n (n)}
                              <option value={n}>{$t('settings.nSeconds', { count: n })}</option>
                            {/each}
                          </select>
                          <ChevronDown
                            class="absolute right-3 top-1/2 -translate-y-1/2 w-4 h-4 text-bambu-gray pointer-events-none"
                          />
                        </div>
                        <p class="text-xs text-bambu-gray mt-1">
                          {$t('settings.increaseForWeakWifi')}
                        </p>
                      </div>
                    </div>{/if}
                </CardContent>
              </Card>
            </div>

            <!-- Right Column - Home Assistant & MQTT Publishing -->
            <div class="flex-1 lg:max-w-xl space-y-3">
              <!-- Home Assistant Integration -->
              <Card id="card-ha">
                <CardHeader>
                  <div class="flex items-center justify-between">
                    <h2 class="text-lg font-semibold text-white flex items-center gap-2">
                      <Home class="w-5 h-5 text-bambu-green" />
                      {$t('settings.homeAssistant')}
                    </h2>
                    {#if draft.ha_enabled && haTestResult}<div class="flex items-center gap-2">
                        <span
                          class={`w-2.5 h-2.5 rounded-full ${haTestResult.success ? 'bg-green-400' : 'bg-red-400'}`}
                        ></span>
                        <span
                          class={`text-sm ${haTestResult.success ? 'text-green-700 dark:text-green-400' : 'text-red-700 dark:text-red-400'}`}
                        >
                          {haTestResult.success ? $t('settings.connected') : $t('settings.disconnected')}
                        </span>
                      </div>{/if}
                  </div>
                </CardHeader>
                <CardContent className="space-y-3">
                  <p class="text-sm text-bambu-gray">
                    {$t('settings.homeAssistantFullDescription')}
                  </p>

                  <div class="flex items-center justify-between">
                    <div class="flex-1">
                      <p class="text-white">{$t('settings.enableHomeAssistant')}</p>
                      <p class="text-xs text-bambu-gray">{$t('settings.homeAssistantDescription')}</p>
                      {#if draft.ha_env_managed}<div class="flex items-center gap-1 mt-1">
                          <Lock class="w-3 h-3 text-bambu-green" />
                          <span class="text-xs text-bambu-green">
                            {$t('settings.autoEnabledViaEnv')}
                          </span>
                        </div>{/if}
                    </div>
                    <label class="relative inline-flex items-center cursor-pointer">
                      <input
                        type="checkbox"
                        checked={draft.ha_enabled ?? false}
                        onchange={(e) =>
                          updateSetting('ha_enabled', e.currentTarget.checked, e.currentTarget)}
                        disabled={draft.ha_env_managed}
                        class="sr-only peer"
                      />
                      <div
                        class={`w-11 h-6 bg-bambu-dark-tertiary peer-focus:outline-none rounded-full peer peer-checked:after:translate-x-full peer-checked:after:border-white after:content-[''] after:absolute after:top-[2px] after:left-[2px] after:bg-white after:rounded-full after:h-5 after:w-5 after:transition-all peer-checked:bg-bambu-green ${
                          draft.ha_env_managed ? 'opacity-60 cursor-not-allowed' : ''
                        }`}
                      ></div>
                    </label>
                  </div>

                  {#if draft.ha_enabled}
                    <div>
                      <label for="settings-home-assistant-url" class="block text-sm text-bambu-gray mb-1">
                        {$t('settings.homeAssistantUrl')}
                        {#if draft.ha_url_from_env}<span class="ml-2 text-xs text-bambu-green">
                            {$t('settings.environmentManagedLabel')}
                          </span>{/if}
                      </label>
                      <div class="relative">
                        <input
                          id="settings-home-assistant-url"
                          type="text"
                          value={draft.ha_url ?? ''}
                          oninput={(e) => updateSetting('ha_url', e.currentTarget.value, e.currentTarget)}
                          placeholder="http://192.168.1.100:8123"
                          disabled={draft.ha_url_from_env}
                          class={`w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none ${
                            draft.ha_url_from_env ? 'opacity-60 cursor-not-allowed' : ''
                          }`}
                        />
                        {#if draft.ha_url_from_env}<Lock
                            class="absolute right-3 top-2.5 w-4 h-4 text-bambu-gray"
                          />{/if}
                      </div>
                      {#if draft.ha_url_from_env}<p class="text-xs text-bambu-gray mt-1">
                          {$t('settings.urlFromEnvReadOnly')}
                        </p>{/if}
                    </div>

                    <div>
                      <label
                        for="settings-long-lived-access-token"
                        class="block text-sm text-bambu-gray mb-1"
                      >
                        {$t('settings.longLivedAccessToken')}
                        {#if draft.ha_token_from_env}<span class="ml-2 text-xs text-bambu-green">
                            {$t('settings.environmentManagedLabel')}
                          </span>{/if}
                      </label>
                      <div class="relative">
                        <input
                          id="settings-long-lived-access-token"
                          type="password"
                          value={draft.ha_token ?? ''}
                          oninput={(e) => updateSetting('ha_token', e.currentTarget.value, e.currentTarget)}
                          placeholder="eyJ0eXAiOiJKV1QiLC..."
                          disabled={draft.ha_token_from_env}
                          class={`w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none ${
                            draft.ha_token_from_env ? 'opacity-60 cursor-not-allowed' : ''
                          }`}
                        />
                        {#if draft.ha_token_from_env}<Lock
                            class="absolute right-3 top-2.5 w-4 h-4 text-bambu-gray"
                          />{/if}
                      </div>
                      {#if draft.ha_token_from_env}<p class="text-xs text-bambu-gray mt-1">
                          {$t('settings.tokenFromEnvReadOnly')}
                        </p>{:else}<p class="text-xs text-bambu-gray mt-1">
                          {$t('settings.haTokenHint')}
                        </p>{/if}
                    </div>

                    {#if draft.ha_url && draft.ha_token}<div class="pt-2 border-t border-bambu-dark-tertiary">
                        <Button
                          variant="secondary"
                          size="sm"
                          disabled={haTestLoading}
                          onclick={async () => {
                            haTestLoading = true;
                            haTestResult = null;
                            try {
                              const result = await api.testHAConnection(draft.ha_url!, draft.ha_token!);
                              haTestResult = result;
                            } catch (e) {
                              haTestResult = {
                                success: false,
                                message: null,
                                error: e instanceof Error ? e.message : $t('common.unknownError'),
                              };
                            } finally {
                              haTestLoading = false;
                            }
                          }}
                        >
                          {#if haTestLoading}<Loader2 class="w-4 h-4 animate-spin" />{:else}<Wifi
                              class="w-4 h-4"
                            />{/if}
                          {$t('settings.testConnection')}
                        </Button>
                      </div>{/if}
                  {/if}
                </CardContent>
              </Card>

              <!-- MQTT Publishing -->
              <Card id="card-mqtt">
                <CardHeader>
                  <div class="flex items-center justify-between">
                    <h2 class="text-lg font-semibold text-white flex items-center gap-2">
                      <Wifi class="w-5 h-5 text-blue-600 dark:text-blue-400" />
                      {$t('settings.mqttPublishing')}
                    </h2>
                    {#if mqttStatus?.enabled}<div class="flex items-center gap-2">
                        <span
                          class={`w-2.5 h-2.5 rounded-full ${mqttStatus.connected ? 'bg-green-400' : 'bg-red-400'}`}
                        ></span>
                        <span
                          class={`text-sm ${mqttStatus.connected ? 'text-green-700 dark:text-green-400' : 'text-red-700 dark:text-red-400'}`}
                        >
                          {mqttStatus.connected ? $t('settings.connected') : $t('settings.disconnected')}
                        </span>
                      </div>{/if}
                  </div>
                </CardHeader>
                <CardContent className="space-y-3">
                  <p class="text-sm text-bambu-gray">
                    {$t('settings.mqttDescription')}
                  </p>

                  <div class="flex items-center justify-between">
                    <div>
                      <p class="text-white">{$t('settings.enableMqtt')}</p>
                      <p class="text-sm text-bambu-gray">
                        {$t('settings.mqttEnableDescription')}
                      </p>
                    </div>
                    <label class="relative inline-flex items-center cursor-pointer">
                      <input
                        type="checkbox"
                        checked={draft.mqtt_enabled ?? false}
                        onchange={(e) =>
                          updateSetting('mqtt_enabled', e.currentTarget.checked, e.currentTarget)}
                        class="sr-only peer"
                      />
                      <div
                        class="w-11 h-6 bg-bambu-dark-tertiary peer-focus:outline-none rounded-full peer peer-checked:after:translate-x-full peer-checked:after:border-white after:content-[''] after:absolute after:top-[2px] after:left-[2px] after:bg-white after:rounded-full after:h-5 after:w-5 after:transition-all peer-checked:bg-bambu-green"
                      ></div>
                    </label>
                  </div>

                  {#if draft.mqtt_enabled}<div class="space-y-3 pt-2 border-t border-bambu-dark-tertiary">
                      <div>
                        <label for="settings-broker-hostname" class="block text-sm text-bambu-gray mb-1">
                          {$t('settings.brokerHostname')}
                        </label>
                        <input
                          id="settings-broker-hostname"
                          type="text"
                          value={draft.mqtt_broker ?? ''}
                          oninput={(e) =>
                            updateSetting('mqtt_broker', e.currentTarget.value, e.currentTarget)}
                          placeholder="mqtt.example.com or 192.168.1.100"
                          class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none"
                        />
                      </div>

                      <div class="flex items-end gap-4">
                        <div class="flex-1">
                          <label for="settings-port" class="block text-sm text-bambu-gray mb-1">
                            {$t('settings.port')}
                          </label>
                          <input
                            id="settings-port"
                            type="number"
                            min="1"
                            max="65535"
                            value={draft.mqtt_port ?? 1883}
                            oninput={(e) =>
                              updateSetting(
                                'mqtt_port',
                                Math.min(65535, Math.max(1, parseInt(e.currentTarget.value) || 1883)),
                                e.currentTarget,
                              )}
                            class="w-24 px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none"
                          />
                        </div>
                        <div class="flex items-center gap-3 pb-2">
                          <label class="relative inline-flex items-center cursor-pointer">
                            <input
                              type="checkbox"
                              checked={draft.mqtt_use_tls ?? false}
                              onchange={(e) => {
                                const useTls = e.currentTarget.checked;
                                updateSetting('mqtt_use_tls', useTls);
                                // Auto-populate port based on TLS selection
                                const currentPort = draft.mqtt_port ?? 1883;
                                if (useTls && currentPort === 1883) {
                                  updateSetting('mqtt_port', 8883);
                                } else if (!useTls && currentPort === 8883) {
                                  updateSetting('mqtt_port', 1883);
                                }
                              }}
                              class="sr-only peer"
                            />
                            <div
                              class="w-11 h-6 bg-bambu-dark-tertiary peer-focus:outline-none rounded-full peer peer-checked:after:translate-x-full peer-checked:after:border-white after:content-[''] after:absolute after:top-[2px] after:left-[2px] after:bg-white after:rounded-full after:h-5 after:w-5 after:transition-all peer-checked:bg-bambu-green"
                            ></div>
                          </label>
                          <span class="text-white text-sm">{$t('settings.useTls')}</span>
                        </div>
                      </div>

                      <div>
                        <label for="settings-username-optional" class="block text-sm text-bambu-gray mb-1">
                          {$t('settings.usernameOptional')}
                        </label>
                        <input
                          id="settings-username-optional"
                          type="text"
                          value={draft.mqtt_username ?? ''}
                          oninput={(e) =>
                            updateSetting('mqtt_username', e.currentTarget.value, e.currentTarget)}
                          placeholder={$t('settings.leaveEmptyForAnonymous')}
                          class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none"
                        />
                      </div>

                      <div>
                        <label for="settings-password-optional" class="block text-sm text-bambu-gray mb-1">
                          {$t('settings.passwordOptional')}
                        </label>
                        <input
                          id="settings-password-optional"
                          type="password"
                          value={draft.mqtt_password ?? ''}
                          oninput={(e) =>
                            updateSetting('mqtt_password', e.currentTarget.value, e.currentTarget)}
                          placeholder={$t('settings.leaveEmptyForAnonymous')}
                          class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none"
                        />
                      </div>

                      <div>
                        <label for="settings-topic-prefix" class="block text-sm text-bambu-gray mb-1">
                          {$t('settings.topicPrefix')}
                        </label>
                        <input
                          id="settings-topic-prefix"
                          type="text"
                          value={draft.mqtt_topic_prefix ?? 'bambuddy'}
                          oninput={(e) =>
                            updateSetting('mqtt_topic_prefix', e.currentTarget.value, e.currentTarget)}
                          placeholder="bambuddy"
                          class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none"
                        />
                        <p class="text-xs text-bambu-gray mt-1">
                          {$t('settings.topicPrefixHint', { prefix: draft.mqtt_topic_prefix || 'bambuddy' })}
                        </p>
                      </div>

                      <!-- Connection Info -->
                      {#if mqttStatus}<div class="pt-3 mt-3 border-t border-bambu-dark-tertiary">
                          <div class="flex items-center gap-2 text-sm">
                            <span
                              class={`w-2 h-2 rounded-full ${mqttStatus.connected ? 'bg-green-400' : 'bg-red-400'}`}
                            ></span>
                            <span class="text-bambu-gray">
                              {#if mqttStatus.connected}{$t('settings.mqttConnectedTo')}
                                <span class="text-white">
                                  {mqttStatus.broker}:{mqttStatus.port}
                                </span>{:else}{$t('settings.spoolmanDisconnected')}{/if}
                            </span>
                          </div>
                        </div>{/if}
                    </div>{/if}
                </CardContent>
              </Card>
            </div>

            <!-- Third Column - Prometheus Metrics -->
            <div class="flex-1 lg:max-w-md space-y-3">
              <Card id="card-prometheus">
                <CardHeader>
                  <h2 class="text-lg font-semibold text-white flex items-center gap-2">
                    <TrendingUp class="w-5 h-5 text-orange-600 dark:text-orange-400" />
                    {$t('settings.prometheusMetrics')}
                  </h2>
                </CardHeader>
                <CardContent className="space-y-3">
                  <p class="text-sm text-bambu-gray">
                    {$t('settings.prometheusEndpointDescription')}
                  </p>

                  <div class="flex items-center justify-between">
                    <div>
                      <p class="text-white">{$t('settings.enableMetricsEndpoint')}</p>
                      <p class="text-xs text-bambu-gray">{$t('settings.prometheusDescription')}</p>
                    </div>
                    <label class="relative inline-flex items-center cursor-pointer">
                      <input
                        type="checkbox"
                        checked={draft.prometheus_enabled ?? false}
                        onchange={(e) =>
                          updateSetting('prometheus_enabled', e.currentTarget.checked, e.currentTarget)}
                        class="sr-only peer"
                      />
                      <div
                        class="w-11 h-6 bg-bambu-dark-tertiary peer-focus:outline-none rounded-full peer peer-checked:after:translate-x-full peer-checked:after:border-white after:content-[''] after:absolute after:top-[2px] after:left-[2px] after:bg-white after:rounded-full after:h-5 after:w-5 after:transition-all peer-checked:bg-bambu-green"
                      ></div>
                    </label>
                  </div>

                  {#if draft.prometheus_enabled}<div
                      class="space-y-3 pt-2 border-t border-bambu-dark-tertiary"
                    >
                      <div>
                        <label
                          for="settings-bearer-token-optional"
                          class="block text-sm text-bambu-gray mb-1"
                        >
                          {$t('settings.bearerTokenOptional')}
                        </label>
                        <input
                          id="settings-bearer-token-optional"
                          type="password"
                          value={draft.prometheus_token ?? ''}
                          oninput={(e) =>
                            updateSetting('prometheus_token', e.currentTarget.value, e.currentTarget)}
                          placeholder={$t('settings.leaveEmptyForNoAuth')}
                          class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none"
                        />
                        <p class="text-xs text-bambu-gray mt-1">
                          {$t('settings.bearerTokenHint')}
                        </p>
                      </div>

                      <div class="pt-2 border-t border-bambu-dark-tertiary">
                        <p class="text-sm text-white mb-2">{$t('settings.availableMetrics')}</p>
                        <div class="text-xs text-bambu-gray space-y-1">
                          <p>
                            <code class="text-orange-700 dark:text-orange-400">
                              bambuddy_printer_connected
                            </code>
                            - {$t('settings.metricsConnectionStatus')}
                          </p>
                          <p>
                            <code class="text-orange-700 dark:text-orange-400">bambuddy_printer_state</code> - {$t(
                              'settings.metricsPrinterState',
                            )}
                          </p>
                          <p>
                            <code class="text-orange-700 dark:text-orange-400">bambuddy_print_progress</code>
                            - {$t('settings.metricsPrintProgress')}
                          </p>
                          <p>
                            <code class="text-orange-700 dark:text-orange-400">
                              bambuddy_bed_temp_celsius
                            </code>
                            - {$t('settings.metricsBedTemp')}
                          </p>
                          <p>
                            <code class="text-orange-700 dark:text-orange-400">
                              bambuddy_nozzle_temp_celsius
                            </code>
                            - {$t('settings.metricsNozzleTemp')}
                          </p>
                          <p>
                            <code class="text-orange-700 dark:text-orange-400">bambuddy_prints_total</code> - {$t(
                              'settings.metricsPrintsTotal',
                            )}
                          </p>
                          <p class="text-bambu-gray/70 italic">{$t('settings.metricsMore')}</p>
                        </div>
                      </div>
                    </div>{/if}
                </CardContent>
              </Card>
            </div>
          </div>{/if}

        <!-- Home Assistant Test Connection Modal -->
        {#if haTestResult}<div class="fixed inset-0 bg-black/50 flex items-center justify-center z-50">
            <div class="bg-bambu-dark-secondary rounded-lg p-6 max-w-md w-full mx-4">
              <div class="flex items-center gap-3 mb-4">
                {#if haTestResult.success}<CheckCircle
                    class="w-8 h-8 text-green-600 dark:text-green-400"
                  />{:else}<XCircle class="w-8 h-8 text-red-600 dark:text-red-400" />{/if}
                <h3 class="text-lg font-medium text-white">
                  {haTestResult.success
                    ? $t('settings.connectionSuccessful')
                    : $t('settings.connectionFailed')}
                </h3>
              </div>
              <p class="text-bambu-gray mb-6">
                {haTestResult.success
                  ? haTestResult.message || $t('settings.haConnectionSuccess')
                  : haTestResult.error || $t('settings.haConnectionFailed')}
              </p>
              <div class="flex justify-end">
                <Button variant="primary" onclick={() => (haTestResult = null)}>
                  {$t('settings.ok')}
                </Button>
              </div>
            </div>
          </div>{/if}

        <!-- Smart Plugs Tab -->
        {#if activeTab === 'plugs'}<div id="card-plugs">
            <div class="flex items-start justify-between mb-6">
              <div>
                <h2 class="text-lg font-semibold text-white flex items-center gap-2">
                  <Plug class="w-5 h-5 text-bambu-green" />
                  {$t('settings.smartPlugs')}
                </h2>
                <p class="text-sm text-bambu-gray mt-1">
                  {$t('settings.smartPlugsDescription')}
                </p>
              </div>
              <div class="flex items-center gap-2 pt-1 shrink-0">
                {#if smartPlugs && smartPlugs.filter((p) => p.enabled).length > 1}
                  <Button
                    variant="secondary"
                    size="sm"
                    class="whitespace-nowrap"
                    onclick={() => (showBulkPlugConfirm = 'on')}
                    disabled={bulkPlugActionMutation.isPending}
                    title={$t('settings.turnAllPlugsOn')}
                  >
                    {#if bulkPlugActionMutation.isPending}<Loader2
                        class="w-4 h-4 animate-spin"
                      />{:else}<Power class="w-4 h-4 text-bambu-green" />{/if}
                    {$t('settings.allOn')}
                  </Button>
                  <Button
                    variant="secondary"
                    size="sm"
                    class="whitespace-nowrap"
                    onclick={() => (showBulkPlugConfirm = 'off')}
                    disabled={bulkPlugActionMutation.isPending}
                    title={$t('settings.turnAllPlugsOff')}
                  >
                    {#if bulkPlugActionMutation.isPending}<Loader2
                        class="w-4 h-4 animate-spin"
                      />{:else}<PowerOff class="w-4 h-4 text-red-600 dark:text-red-400" />{/if}
                    {$t('settings.allOff')}
                  </Button>
                {/if}
                <Button
                  class="whitespace-nowrap"
                  onclick={() => {
                    editingPlug = null;
                    showPlugModal = true;
                  }}
                >
                  <Plus class="w-4 h-4" />
                  {$t('settings.addSmartPlug')}
                </Button>
              </div>
            </div>

            <!-- Energy Summary Card -->
            {#if smartPlugs && smartPlugs.length > 0}<Card className="mb-6">
                <CardHeader>
                  <h3 class="text-base font-semibold text-white flex items-center gap-2">
                    <Zap class="w-4 h-4 text-yellow-600 dark:text-yellow-400" />
                    {$t('settings.energySummary')}
                    {#if energyLoading}<Loader2 class="w-4 h-4 animate-spin text-bambu-gray ml-2" />{/if}
                  </h3>
                </CardHeader>
                <CardContent>
                  {#if plugEnergySummary}<div class="grid grid-cols-2 md:grid-cols-4 gap-4">
                      <!-- Current Power -->
                      <div class="bg-bambu-dark rounded-lg p-3">
                        <div class="flex items-center gap-2 text-bambu-gray text-xs mb-1">
                          <Zap class="w-3 h-3" />
                          {$t('settings.currentPower')}
                        </div>
                        <div class="text-xl font-bold text-white">
                          {plugEnergySummary.totalPower.toFixed(1)}
                          <span class="text-sm font-normal text-bambu-gray ml-1">W</span>
                        </div>
                        <div class="text-xs text-bambu-gray mt-1">
                          {$t('settings.plugsOnline', {
                            reachable: plugEnergySummary.reachableCount,
                            total: plugEnergySummary.totalPlugs,
                          })}
                        </div>
                      </div>

                      <!-- Today -->
                      <div class="bg-bambu-dark rounded-lg p-3">
                        <div class="flex items-center gap-2 text-bambu-gray text-xs mb-1">
                          <Calendar class="w-3 h-3" />
                          {$t('settings.today')}
                        </div>
                        <div class="text-xl font-bold text-white">
                          {plugEnergySummary.totalToday.toFixed(3)}
                          <span class="text-sm font-normal text-bambu-gray ml-1">kWh</span>
                        </div>
                        {#if (localSettings?.energy_cost_per_kwh ?? 0) > 0}<div
                            class="text-xs text-bambu-gray mt-1"
                          >
                            ~{(
                              plugEnergySummary.totalToday * (localSettings?.energy_cost_per_kwh ?? 0)
                            ).toFixed(2)}
                            {getCurrencySymbol(localSettings?.currency || 'USD')}
                          </div>{/if}
                      </div>

                      <!-- Yesterday -->
                      <div class="bg-bambu-dark rounded-lg p-3">
                        <div class="flex items-center gap-2 text-bambu-gray text-xs mb-1">
                          <TrendingUp class="w-3 h-3" />
                          {$t('settings.yesterday')}
                        </div>
                        <div class="text-xl font-bold text-white">
                          {plugEnergySummary.totalYesterday.toFixed(3)}
                          <span class="text-sm font-normal text-bambu-gray ml-1">kWh</span>
                        </div>
                        {#if (localSettings?.energy_cost_per_kwh ?? 0) > 0}<div
                            class="text-xs text-bambu-gray mt-1"
                          >
                            ~{(
                              plugEnergySummary.totalYesterday * (localSettings?.energy_cost_per_kwh ?? 0)
                            ).toFixed(2)}
                            {getCurrencySymbol(localSettings?.currency || 'USD')}
                          </div>{/if}
                      </div>

                      <!-- Total Lifetime -->
                      <div class="bg-bambu-dark rounded-lg p-3">
                        <div class="flex items-center gap-2 text-bambu-gray text-xs mb-1">
                          <DollarSign class="w-3 h-3" />
                          {$t('settings.total')}
                        </div>
                        <div class="text-xl font-bold text-white">
                          {plugEnergySummary.totalLifetime.toFixed(1)}
                          <span class="text-sm font-normal text-bambu-gray ml-1">kWh</span>
                        </div>
                        {#if (localSettings?.energy_cost_per_kwh ?? 0) > 0}<div
                            class="text-xs text-bambu-gray mt-1"
                          >
                            ~{(
                              plugEnergySummary.totalLifetime * (localSettings?.energy_cost_per_kwh ?? 0)
                            ).toFixed(2)}
                            {getCurrencySymbol(localSettings?.currency || 'USD')}
                          </div>{/if}
                      </div>
                    </div>{:else}{#if !energyLoading}<p class="text-sm text-bambu-gray">
                        {$t('settings.enablePlugsForSummary')}
                      </p>{/if}{/if}
                </CardContent>
              </Card>{/if}

            {#if plugsLoading}<div class="flex justify-center py-12">
                <Loader2 class="w-8 h-8 text-bambu-green animate-spin" />
              </div>{:else}{#if smartPlugs && smartPlugs.length > 0}<div
                  class="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-3 xl:grid-cols-4 gap-4"
                >
                  {#each smartPlugs as plug (plug.id)}
                    <SmartPlugCard
                      {plug}
                      onEdit={(p) => {
                        editingPlug = p;
                        showPlugModal = true;
                      }}
                    />
                  {/each}
                </div>{:else}<Card>
                  <CardContent className="py-12">
                    <div class="text-center text-bambu-gray">
                      <Plug class="w-16 h-16 mx-auto mb-4 opacity-30" />
                      <p class="text-lg font-medium text-white mb-2">{$t('settings.noSmartPlugsTitle')}</p>
                      <p class="text-sm mb-4">{$t('settings.noSmartPlugsDescription')}</p>
                      <Button
                        onclick={() => {
                          editingPlug = null;
                          showPlugModal = true;
                        }}
                      >
                        <Plus class="w-4 h-4" />
                        {$t('settings.addFirstSmartPlug')}
                      </Button>
                    </div>
                  </CardContent>
                </Card>{/if}{/if}
          </div>{/if}

        <!-- Notifications Tab -->
        {#if activeTab === 'notifications'}<div class="grid grid-cols-1 lg:grid-cols-2 gap-4">
            <!-- Left Column: Providers -->
            <div>
              <div class="flex items-center justify-between mb-4">
                <h2 class="text-lg font-semibold text-white flex items-center gap-2" id="card-providers">
                  <Bell class="w-5 h-5 text-bambu-green" />
                  {$t('settings.providers')}
                </h2>
                <div class="flex items-center gap-2">
                  <Button size="sm" variant="secondary" onclick={() => (showLogViewer = true)}>
                    <History class="w-4 h-4" />
                    {$t('settings.log')}
                  </Button>
                  {#if notificationProviders && notificationProviders.length > 0}<Button
                      size="sm"
                      variant="secondary"
                      onclick={() => {
                        testAllResult = null;
                        testAllMutation.mutate();
                      }}
                      disabled={testAllMutation.isPending}
                    >
                      {#if testAllMutation.isPending}<Loader2 class="w-4 h-4 animate-spin" />{:else}<Send
                          class="w-4 h-4"
                        />{/if}
                      {$t('settings.testAll')}
                    </Button>{/if}
                  <Button
                    size="sm"
                    onclick={() => {
                      editingProvider = null;
                      showNotificationModal = true;
                    }}
                  >
                    <Plus class="w-4 h-4" />
                    {$t('settings.addNotificationProvider')}
                  </Button>
                </div>
              </div>

              <!-- Notification Language Setting -->
              <Card className="mb-4">
                <CardContent className="py-3">
                  <div class="flex items-center justify-between">
                    <div>
                      <label for="notification-language" class="text-white text-sm font-medium">
                        {$t('settings.notificationLanguage')}
                      </label>
                      <p class="text-xs text-bambu-gray">{$t('settings.notificationLanguageDescription')}</p>
                    </div>
                    <select
                      id="notification-language"
                      value={draft.notification_language || 'en'}
                      onchange={(e) =>
                        updateSetting('notification_language', e.currentTarget.value, e.currentTarget)}
                      class="px-2 py-1.5 bg-bambu-dark border border-bambu-dark-tertiary rounded text-white text-sm focus:outline-none focus:ring-1 focus:ring-bambu-green"
                    >
                      {#each availableLanguages as lang (lang.code)}
                        <option value={lang.code}>
                          {lang.nativeName}
                        </option>
                      {/each}
                    </select>
                  </div>
                </CardContent>
              </Card>

              <!-- Bed Cooled Threshold Setting -->
              <Card className="mb-4">
                <CardContent className="py-3">
                  <div class="flex items-center justify-between">
                    <div>
                      <label for="bed-cooled-threshold" class="text-white text-sm font-medium">
                        {$t('settings.bedCooledThreshold')}
                      </label>
                      <p class="text-xs text-bambu-gray">{$t('settings.bedCooledThresholdDescription')}</p>
                    </div>
                    <div class="flex items-center gap-1">
                      <input
                        type="number"
                        id="bed-cooled-threshold"
                        min={20}
                        max={80}
                        step={1}
                        value={draft.bed_cooled_threshold ?? 35}
                        oninput={(e) =>
                          updateSetting(
                            'bed_cooled_threshold',
                            Number(e.currentTarget.value),
                            e.currentTarget,
                          )}
                        class="w-16 px-2 py-1.5 bg-bambu-dark border border-bambu-dark-tertiary rounded text-white text-sm text-center focus:outline-none focus:ring-1 focus:ring-bambu-green"
                      />
                      <span class="text-sm text-bambu-gray">°C</span>
                    </div>
                  </div>
                </CardContent>
              </Card>

              <!-- User Notifications Toggle -->
              <Card className="mb-4">
                <CardContent className="py-3">
                  <div
                    class={`flex items-center justify-between ${!advancedAuthStatus?.advanced_auth_enabled ? 'opacity-50' : ''}`}
                  >
                    <div>
                      <p class="text-white text-sm font-medium">{$t('settings.userNotificationsEnabled')}</p>
                      <p class="text-xs text-bambu-gray">
                        {!advancedAuthStatus?.advanced_auth_enabled
                          ? $t('settings.userNotificationsDisabledHint')
                          : $t('settings.userNotificationsEnabledDescription')}
                      </p>
                    </div>
                    <label class="relative inline-flex items-center cursor-pointer">
                      <input
                        type="checkbox"
                        aria-label={$t('settings.userNotificationsEnabled')}
                        class="sr-only peer"
                        checked={draft.user_notifications_enabled ?? true}
                        disabled={!advancedAuthStatus?.advanced_auth_enabled}
                        onchange={(e) =>
                          updateSetting(
                            'user_notifications_enabled',
                            e.currentTarget.checked,
                            e.currentTarget,
                          )}
                      />
                      <div
                        class="w-11 h-6 bg-bambu-dark-tertiary peer-focus:outline-none rounded-full peer peer-checked:after:translate-x-full peer-checked:after:border-white after:content-[''] after:absolute after:top-[2px] after:left-[2px] after:bg-white after:rounded-full after:h-5 after:w-5 after:transition-all peer-checked:bg-bambu-green peer-disabled:cursor-not-allowed"
                      ></div>
                    </label>
                  </div>
                </CardContent>
              </Card>

              <!-- Test All Results -->
              {#if testAllResult}<Card className="mb-4">
                  <CardContent className="py-3">
                    <div class="flex items-center justify-between mb-2">
                      <span class="text-sm font-medium text-white">{$t('settings.testResults')}</span>
                      <button
                        onclick={() => (testAllResult = null)}
                        class="text-bambu-gray hover:text-white text-xs"
                      >
                        {$t('common.dismiss')}
                      </button>
                    </div>
                    <div class="flex items-center gap-4 text-sm mb-2">
                      <span class="flex items-center gap-1 text-bambu-green">
                        <CheckCircle class="w-4 h-4" />
                        {$t('settings.testPassedCount', { count: testAllResult.success })}
                      </span>
                      {#if testAllResult.failed > 0}<span
                          class="flex items-center gap-1 text-red-700 dark:text-red-400"
                        >
                          <XCircle class="w-4 h-4" />
                          {$t('settings.testFailedCount', { count: testAllResult.failed })}
                        </span>{/if}
                    </div>
                    {#if testAllResult.results.filter((r) => !r.success).length > 0}<div
                        class="space-y-1 mt-2 pt-2 border-t border-bambu-dark-tertiary"
                      >
                        {#each testAllResult.results.filter((r) => !r.success) as result (result.provider_id)}
                          <div class="text-xs text-red-700 dark:text-red-400">
                            <span class="font-medium">{result.provider_name}:</span>
                            {result.message}
                          </div>
                        {/each}
                      </div>{/if}
                  </CardContent>
                </Card>{/if}

              {#if providersLoading}<div class="flex justify-center py-12">
                  <Loader2 class="w-6 h-6 text-bambu-green animate-spin" />
                </div>{:else}{#if notificationProviders && notificationProviders.length > 0}<div
                    class="space-y-3"
                  >
                    {#each notificationProviders as provider (provider.id)}
                      <NotificationProviderCard
                        {provider}
                        onEdit={(p) => {
                          editingProvider = p;
                          showNotificationModal = true;
                        }}
                      />
                    {/each}
                  </div>{:else}<Card>
                    <CardContent className="py-8">
                      <div class="text-center text-bambu-gray">
                        <Bell class="w-12 h-12 mx-auto mb-3 opacity-30" />
                        <p class="text-sm font-medium text-white mb-2">{$t('settings.noProvidersTitle')}</p>
                        <p class="text-xs mb-3">{$t('settings.noProvidersDescription')}</p>
                        <Button
                          size="sm"
                          onclick={() => {
                            editingProvider = null;
                            showNotificationModal = true;
                          }}
                        >
                          <Plus class="w-4 h-4" />
                          {$t('settings.addProvider')}
                        </Button>
                      </div>
                    </CardContent>
                  </Card>{/if}{/if}
            </div>

            <!-- Right Column: Templates -->
            <div>
              <h2 class="text-lg font-semibold text-white flex items-center gap-2 mb-2" id="card-templates">
                <FileText class="w-5 h-5 text-bambu-green" />
                {$t('settings.messageTemplates')}
              </h2>
              <p class="text-sm text-bambu-gray mb-3">
                {$t('settings.messageTemplatesDescription')}
              </p>

              <!-- Filter input -->
              <div class="relative mb-3">
                <Search
                  class="w-4 h-4 text-bambu-gray absolute left-3 top-1/2 -translate-y-1/2 pointer-events-none"
                />
                <input
                  type="text"
                  value={templateFilter}
                  oninput={(e) => (templateFilter = e.currentTarget.value)}
                  placeholder={$t('settings.filterTemplates', 'Filter templates…')}
                  aria-label={$t('settings.filterTemplates', 'Filter templates…')}
                  class="w-full pl-9 pr-8 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white text-sm focus:outline-none focus:border-bambu-green"
                />
                {#if templateFilter}<button
                    onclick={() => (templateFilter = '')}
                    class="absolute right-2 top-1/2 -translate-y-1/2 p-1 text-bambu-gray hover:text-white"
                    aria-label="Clear filter"
                  >
                    <X class="w-3.5 h-3.5" />
                  </button>{/if}
              </div>

              {#if templatesLoading}<div class="flex justify-center py-8">
                  <Loader2 class="w-6 h-6 text-bambu-green animate-spin" />
                </div>{:else}{#if notificationTemplates && notificationTemplates.length > 0}{#snippet templateList()}
                    {@const filter = templateFilter.trim().toLowerCase()}
                    {@const filtered = [...notificationTemplates]
                      .sort((a, b) => a.name.localeCompare(b.name))
                      .filter(
                        (tpl) =>
                          !filter ||
                          tpl.name.toLowerCase().includes(filter) ||
                          (tpl.title_template || '').toLowerCase().includes(filter),
                      )}
                    {#if filtered.length === 0}<p class="text-sm text-bambu-gray italic text-center py-6">
                        {$t('settings.noTemplatesMatch', 'No templates match your filter.')}
                      </p>
                    {:else}
                      <div class="space-y-2">
                        {#each filtered as template (template.id)}
                          <Card
                            className="cursor-pointer hover:border-bambu-green/50 transition-colors"
                            onclick={() => (editingTemplate = template)}
                          >
                            <CardContent className="py-2.5 px-3">
                              <div class="flex items-center justify-between">
                                <div class="min-w-0 flex-1">
                                  <p class="text-white font-medium text-sm truncate">{template.name}</p>
                                  <p class="text-bambu-gray text-xs truncate mt-0.5">
                                    {template.title_template}
                                  </p>
                                </div>
                                <button
                                  aria-label={$t('notifications.editTemplate', { name: template.name })}
                                  class="p-1.5 hover:bg-bambu-dark-tertiary rounded transition-colors shrink-0 ml-2"
                                  onclick={(e) => {
                                    e.stopPropagation();
                                    editingTemplate = template;
                                  }}
                                >
                                  <Edit2 class="w-4 h-4 text-bambu-gray" />
                                </button>
                              </div>
                            </CardContent>
                          </Card>
                        {/each}
                      </div>
                    {/if}
                  {/snippet}
                  {@render templateList()}{:else}<Card>
                    <CardContent className="py-8">
                      <div class="text-center text-bambu-gray">
                        <FileText class="w-12 h-12 mx-auto mb-3 opacity-30" />
                        <p class="text-sm">{$t('settings.noTemplatesAvailable')}</p>
                      </div>
                    </CardContent>
                  </Card>{/if}{/if}
            </div>
          </div>{/if}

        <!-- API Keys Tab -->
        {#if activeTab === 'apikeys'}<div
            class={hasPermission('api_keys:read')
              ? 'grid grid-cols-1 xl:grid-cols-2 gap-4'
              : 'grid grid-cols-1 gap-4'}
          >
            <!-- Left Column - API Keys Management. Admin-gated content
              (webhook keys, webhook docs) is hidden from users without
              api_keys:read; the Camera Tokens panel is always shown so
              users with camera:view can self-manage their own tokens. -->
            <div>
              {#if hasPermission('api_keys:read')}
                <div class="flex items-start justify-between gap-4 mb-6">
                  <div class="flex-1">
                    <h2 class="text-lg font-semibold text-white flex items-center gap-2" id="card-createapi">
                      <Key class="w-5 h-5 text-bambu-green" />
                      {$t('settings.apiKeys')}
                    </h2>
                    <p class="text-sm text-bambu-gray mt-1">
                      {$t('settings.apiKeysDescription')}
                    </p>
                  </div>
                  <Button size="sm" onclick={() => (showCreateAPIKey = true)} class="flex-shrink-0">
                    <Plus class="w-4 h-4" />
                    {$t('settings.createKey')}
                  </Button>
                </div>

                <!-- Created Key Display -->
                {#if createdAPIKey}{@const generatedKey = createdAPIKey}<Card
                    className="mb-6 border-bambu-green"
                  >
                    <CardContent className="py-4">
                      <div class="flex items-start gap-3">
                        <CheckCircle class="w-5 h-5 text-bambu-green flex-shrink-0 mt-0.5" />
                        <div class="flex-1">
                          <p class="text-white font-medium mb-1">{$t('settings.apiKeyCreated')}</p>
                          <p class="text-sm text-bambu-gray mb-2">
                            {$t('settings.apiKeyCopyWarning')}
                          </p>
                          <div class="flex items-center gap-2 bg-bambu-dark rounded-lg p-2">
                            <code class="flex-1 text-sm text-bambu-green font-mono break-all">
                              {createdAPIKey}
                            </code>
                            <Button
                              variant="secondary"
                              size="sm"
                              onclick={async () => {
                                try {
                                  if (navigator.clipboard && navigator.clipboard.writeText) {
                                    await navigator.clipboard.writeText(generatedKey);
                                  } else {
                                    const textArea = document.createElement('textarea');
                                    textArea.value = generatedKey;
                                    textArea.style.position = 'fixed';
                                    textArea.style.left = '-999999px';
                                    document.body.appendChild(textArea);
                                    textArea.select();
                                    document.execCommand('copy');
                                    document.body.removeChild(textArea);
                                  }
                                  showToast($t('settings.toast.keyCopied'));
                                } catch {
                                  showToast($t('settings.toast.copyFailed'), 'error');
                                }
                              }}
                            >
                              <Copy class="w-4 h-4" />
                            </Button>
                          </div>
                          <div class="flex gap-2 mt-3">
                            <Button
                              variant="secondary"
                              size="sm"
                              onclick={() => {
                                testApiKey = generatedKey;
                                showToast($t('settings.toast.keyAddedToBrowser'));
                              }}
                            >
                              {$t('settings.useInApiBrowser')}
                            </Button>
                            <Button variant="secondary" size="sm" onclick={() => (showApiKeyQR = true)}>
                              <QrCode class="w-4 h-4" />
                              {$t('settings.apiKeyQrButton')}
                            </Button>
                            <Button
                              variant="secondary"
                              size="sm"
                              onclick={() => {
                                showApiKeyQR = false;
                                createdAPIKey = null;
                              }}
                            >
                              {$t('common.dismiss')}
                            </Button>
                          </div>
                        </div>
                      </div>
                    </CardContent>
                  </Card>{/if}

                <!-- QR code with base URL + key for mobile clients. Prefer the
                configured External URL; fall back to the current origin. -->
                {#if showApiKeyQR && createdAPIKey}<ApiKeyQRCodeModal
                    apiKey={createdAPIKey}
                    baseUrl={localSettings?.external_url || undefined}
                    onClose={() => (showApiKeyQR = false)}
                  />{/if}

                <!-- Create Key Form -->
                {#if showCreateAPIKey}<Card className="mb-6">
                    <CardHeader>
                      <h3 class="text-base font-semibold text-white">{$t('settings.createNewApiKey')}</h3>
                    </CardHeader>
                    <CardContent className="space-y-3">
                      <div>
                        <label for="api-key-name" class="block text-sm text-bambu-gray mb-1">
                          {$t('settings.keyName')}
                        </label>
                        <input
                          id="api-key-name"
                          type="text"
                          value={newAPIKeyName}
                          oninput={(e) => (newAPIKeyName = e.currentTarget.value)}
                          placeholder={$t('settings.keyNamePlaceholder')}
                          class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none"
                        />
                      </div>
                      <div>
                        <span class="block text-sm text-bambu-gray mb-2">{$t('common.permissions')}</span>
                        <div class="space-y-2">
                          <label class="flex items-center gap-3 cursor-pointer">
                            <input
                              type="checkbox"
                              checked={newAPIKeyPermissions.can_read_status}
                              onchange={(e) =>
                                (newAPIKeyPermissions = {
                                  ...newAPIKeyPermissions,
                                  can_read_status: e.currentTarget.checked,
                                })}
                              class="w-4 h-4 text-bambu-green rounded border-bambu-dark-tertiary bg-bambu-dark focus:ring-bambu-green"
                            />
                            <div>
                              <span class="text-white">{$t('settings.readStatus')}</span>
                              <p class="text-xs text-bambu-gray">{$t('settings.readStatusDescription')}</p>
                            </div>
                          </label>
                          <label class="flex items-center gap-3 cursor-pointer">
                            <input
                              type="checkbox"
                              checked={newAPIKeyPermissions.can_queue}
                              onchange={(e) =>
                                (newAPIKeyPermissions = {
                                  ...newAPIKeyPermissions,
                                  can_queue: e.currentTarget.checked,
                                })}
                              class="w-4 h-4 text-bambu-green rounded border-bambu-dark-tertiary bg-bambu-dark focus:ring-bambu-green"
                            />
                            <div>
                              <span class="text-white">{$t('settings.manageQueue')}</span>
                              <p class="text-xs text-bambu-gray">{$t('settings.manageQueueDescription')}</p>
                            </div>
                          </label>
                          <label class="flex items-center gap-3 cursor-pointer">
                            <input
                              type="checkbox"
                              checked={newAPIKeyPermissions.can_control_printer}
                              onchange={(e) =>
                                (newAPIKeyPermissions = {
                                  ...newAPIKeyPermissions,
                                  can_control_printer: e.currentTarget.checked,
                                })}
                              class="w-4 h-4 text-bambu-green rounded border-bambu-dark-tertiary bg-bambu-dark focus:ring-bambu-green"
                            />
                            <div>
                              <span class="text-white">{$t('settings.controlPrinter')}</span>
                              <p class="text-xs text-bambu-gray">
                                {$t('settings.controlPrinterDescription')}
                              </p>
                            </div>
                          </label>
                          <label class="flex items-center gap-3 cursor-pointer">
                            <input
                              type="checkbox"
                              checked={newAPIKeyPermissions.can_manage_library}
                              onchange={(e) =>
                                (newAPIKeyPermissions = {
                                  ...newAPIKeyPermissions,
                                  can_manage_library: e.currentTarget.checked,
                                })}
                              class="w-4 h-4 text-bambu-green rounded border-bambu-dark-tertiary bg-bambu-dark focus:ring-bambu-green"
                            />
                            <div>
                              <span class="text-white">{$t('settings.manageLibrary')}</span>
                              <p class="text-xs text-bambu-gray">{$t('settings.manageLibraryDescription')}</p>
                            </div>
                          </label>
                          <label class="flex items-center gap-3 cursor-pointer">
                            <input
                              type="checkbox"
                              checked={newAPIKeyPermissions.can_manage_inventory}
                              onchange={(e) =>
                                (newAPIKeyPermissions = {
                                  ...newAPIKeyPermissions,
                                  can_manage_inventory: e.currentTarget.checked,
                                })}
                              class="w-4 h-4 text-bambu-green rounded border-bambu-dark-tertiary bg-bambu-dark focus:ring-bambu-green"
                            />
                            <div>
                              <span class="text-white">{$t('settings.manageInventory')}</span>
                              <p class="text-xs text-bambu-gray">
                                {$t('settings.manageInventoryDescription')}
                              </p>
                            </div>
                          </label>
                          <label class="flex items-center gap-3 cursor-pointer">
                            <input
                              type="checkbox"
                              checked={newAPIKeyPermissions.can_manage_maintenance}
                              onchange={(e) =>
                                (newAPIKeyPermissions = {
                                  ...newAPIKeyPermissions,
                                  can_manage_maintenance: e.currentTarget.checked,
                                })}
                              class="w-4 h-4 text-bambu-green rounded border-bambu-dark-tertiary bg-bambu-dark focus:ring-bambu-green"
                            />
                            <div>
                              <span class="text-white">{$t('settings.manageMaintenance')}</span>
                              <p class="text-xs text-bambu-gray">
                                {$t('settings.manageMaintenanceDescription')}
                              </p>
                            </div>
                          </label>
                          <label class="flex items-center gap-3 cursor-pointer">
                            <input
                              type="checkbox"
                              checked={newAPIKeyPermissions.can_manage_archives}
                              onchange={(e) =>
                                (newAPIKeyPermissions = {
                                  ...newAPIKeyPermissions,
                                  can_manage_archives: e.currentTarget.checked,
                                })}
                              class="w-4 h-4 text-bambu-green rounded border-bambu-dark-tertiary bg-bambu-dark focus:ring-bambu-green"
                            />
                            <div>
                              <span class="text-white">{$t('settings.manageArchives')}</span>
                              <p class="text-xs text-bambu-gray">
                                {$t('settings.manageArchivesDescription')}
                              </p>
                            </div>
                          </label>
                          <label class="flex items-center gap-3 cursor-pointer">
                            <input
                              type="checkbox"
                              checked={newAPIKeyPermissions.can_manage_projects}
                              onchange={(e) =>
                                (newAPIKeyPermissions = {
                                  ...newAPIKeyPermissions,
                                  can_manage_projects: e.currentTarget.checked,
                                })}
                              class="w-4 h-4 text-bambu-green rounded border-bambu-dark-tertiary bg-bambu-dark focus:ring-bambu-green"
                            />
                            <div>
                              <span class="text-white">{$t('settings.manageProjects')}</span>
                              <p class="text-xs text-bambu-gray">
                                {$t('settings.manageProjectsDescription')}
                              </p>
                            </div>
                          </label>
                          <label class="flex items-center gap-3 cursor-pointer">
                            <input
                              type="checkbox"
                              checked={newAPIKeyPermissions.can_access_cloud}
                              onchange={(e) =>
                                (newAPIKeyPermissions = {
                                  ...newAPIKeyPermissions,
                                  can_access_cloud: e.currentTarget.checked,
                                })}
                              class="w-4 h-4 text-bambu-green rounded border-bambu-dark-tertiary bg-bambu-dark focus:ring-bambu-green"
                            />
                            <div>
                              <span class="text-white">
                                {$t('settings.cloudAccess', 'Allow cloud access')}
                              </span>
                              <p class="text-xs text-bambu-gray">
                                {$t(
                                  'settings.cloudAccessDescription',
                                  'Read Bambu Cloud presets and filaments on your behalf. Requires you to be signed into Bambu Cloud.',
                                )}
                              </p>
                            </div>
                          </label>
                          <label class="flex items-center gap-3 cursor-pointer">
                            <input
                              type="checkbox"
                              checked={newAPIKeyPermissions.can_update_energy_cost}
                              onchange={(e) =>
                                (newAPIKeyPermissions = {
                                  ...newAPIKeyPermissions,
                                  can_update_energy_cost: e.currentTarget.checked,
                                })}
                              class="w-4 h-4 text-bambu-green rounded border-bambu-dark-tertiary bg-bambu-dark focus:ring-bambu-green"
                            />
                            <div>
                              <span class="text-white">{$t('settings.updateEnergyCost')}</span>
                              <p class="text-xs text-bambu-gray">
                                {$t('settings.updateEnergyCostDescription')}
                              </p>
                            </div>
                          </label>
                        </div>
                      </div>
                      <div class="flex items-center gap-2 pt-2">
                        <Button
                          onclick={() =>
                            createAPIKeyMutation.mutate({
                              name: newAPIKeyName || $t('settings.unnamedKey'),
                              ...newAPIKeyPermissions,
                            })}
                          disabled={createAPIKeyMutation.isPending}
                        >
                          {#if createAPIKeyMutation.isPending}<Loader2
                              class="w-4 h-4 animate-spin"
                            />{:else}<Plus class="w-4 h-4" />{/if}
                          {$t('settings.createKey')}
                        </Button>
                        <Button variant="secondary" onclick={() => (showCreateAPIKey = false)}>
                          {$t('common.cancel')}
                        </Button>
                      </div>
                    </CardContent>
                  </Card>{/if}

                <!-- Existing Keys List -->
                {#if apiKeysLoading}<div class="flex justify-center py-12">
                    <Loader2 class="w-8 h-8 text-bambu-green animate-spin" />
                  </div>{:else}{#if apiKeys && apiKeys.length > 0}<div class="space-y-3">
                      {#each apiKeys as key (key.id)}
                        <Card>
                          <CardContent className="py-3">
                            <div class="flex items-center justify-between">
                              <div class="flex items-center gap-3">
                                <Key
                                  class={`w-5 h-5 ${key.enabled ? 'text-bambu-green' : 'text-bambu-gray'}`}
                                />
                                <div>
                                  <p class="text-white font-medium">{key.name}</p>
                                  <p class="text-xs text-bambu-gray">
                                    {key.key_prefix}••••••••
                                    {#if key.last_used}{` · ${$t('settings.lastUsed')}: ${formatDateOnly(key.last_used)}`}{/if}
                                  </p>
                                </div>
                              </div>
                              <div class="flex items-center gap-2">
                                <div class="flex gap-1 text-xs flex-wrap justify-end">
                                  {#if key.can_read_status}<span
                                      class="px-1.5 py-0.5 bg-blue-100 dark:bg-blue-500/20 text-blue-700 dark:text-blue-400 rounded"
                                    >
                                      {$t('settings.read')}
                                    </span>{/if}
                                  {#if key.can_queue}<span
                                      class="px-1.5 py-0.5 bg-green-100 dark:bg-green-500/20 text-green-700 dark:text-green-400 rounded"
                                    >
                                      {$t('queue.title')}
                                    </span>{/if}
                                  {#if key.can_control_printer}<span
                                      class="px-1.5 py-0.5 bg-orange-100 dark:bg-orange-500/20 text-orange-700 dark:text-orange-400 rounded"
                                    >
                                      {$t('settings.control')}
                                    </span>{/if}
                                  {#if key.can_manage_library}<span
                                      class="px-1.5 py-0.5 bg-cyan-100 dark:bg-cyan-500/20 text-cyan-700 dark:text-cyan-400 rounded"
                                    >
                                      {$t('settings.libraryBadge')}
                                    </span>{/if}
                                  {#if key.can_manage_inventory}<span
                                      class="px-1.5 py-0.5 bg-pink-100 dark:bg-pink-500/20 text-pink-700 dark:text-pink-400 rounded"
                                    >
                                      {$t('settings.inventoryBadge')}
                                    </span>{/if}
                                  {#if key.can_manage_maintenance}<span
                                      class="px-1.5 py-0.5 bg-teal-100 dark:bg-teal-500/20 text-teal-700 dark:text-teal-400 rounded"
                                    >
                                      {$t('settings.maintenanceBadge')}
                                    </span>{/if}
                                  {#if key.can_manage_archives}<span
                                      class="px-1.5 py-0.5 bg-indigo-100 dark:bg-indigo-500/20 text-indigo-700 dark:text-indigo-400 rounded"
                                    >
                                      {$t('settings.archivesBadge')}
                                    </span>{/if}
                                  {#if key.can_manage_projects}<span
                                      class="px-1.5 py-0.5 bg-lime-100 dark:bg-lime-500/20 text-lime-700 dark:text-lime-400 rounded"
                                    >
                                      {$t('settings.projectsBadge')}
                                    </span>{/if}
                                  {#if key.can_access_cloud}<span
                                      class="px-1.5 py-0.5 bg-purple-100 dark:bg-purple-500/20 text-purple-700 dark:text-purple-400 rounded"
                                    >
                                      {$t('settings.cloudBadge', 'Cloud')}
                                    </span>{/if}
                                  {#if key.can_update_energy_cost}<span
                                      class="px-1.5 py-0.5 bg-amber-100 dark:bg-amber-500/20 text-amber-700 dark:text-amber-400 rounded"
                                    >
                                      {$t('settings.energyCostBadge')}
                                    </span>{/if}
                                  {#if key.user_id === null}<span
                                      class="px-1.5 py-0.5 bg-yellow-100 dark:bg-yellow-500/20 text-yellow-700 dark:text-yellow-400 rounded"
                                      title={$t(
                                        'settings.legacyKeyTooltip',
                                        'Created before per-user ownership; recreate to use cloud access',
                                      )}
                                    >
                                      {$t('settings.legacyKey', 'Legacy')}
                                    </span>{/if}
                                </div>
                                <Button
                                  variant="secondary"
                                  size="sm"
                                  onclick={() => (showDeleteAPIKeyConfirm = key.id)}
                                >
                                  <Trash2 class="w-4 h-4 text-red-600 dark:text-red-400" />
                                </Button>
                              </div>
                            </div>
                          </CardContent>
                        </Card>
                      {/each}
                    </div>{:else}<Card>
                      <CardContent className="py-12">
                        <div class="text-center text-bambu-gray">
                          <Key class="w-16 h-16 mx-auto mb-4 opacity-30" />
                          <p class="text-lg font-medium text-white mb-2">
                            {$t('settings.apiKeysEmptyTitle')}
                          </p>
                          <p class="text-sm mb-4">{$t('settings.apiKeysEmptyDescription')}</p>
                          <Button onclick={() => (showCreateAPIKey = true)}>
                            <Plus class="w-4 h-4" />
                            {$t('settings.createFirstKey')}
                          </Button>
                        </div>
                      </CardContent>
                    </Card>{/if}{/if}

                <!-- Webhook Documentation -->
                <Card className="mt-6">
                  <CardHeader>
                    <h3 class="text-base font-semibold text-white" id="card-webhooks">
                      {$t('settings.webhookEndpoints')}
                    </h3>
                  </CardHeader>
                  <CardContent className="space-y-3 text-sm">
                    <p class="text-bambu-gray">
                      {$t('settings.webhookApiKeyHint')}
                    </p>
                    <div class="space-y-2 font-mono text-xs">
                      <div class="p-2 bg-bambu-dark rounded">
                        <span class="text-blue-700 dark:text-blue-400">GET</span>{' '}
                        <span class="text-white">/api/v1/webhook/status</span>
                        <span class="text-bambu-gray"> - {$t('settings.webhook.getAllStatus')}</span>
                      </div>
                      <div class="p-2 bg-bambu-dark rounded">
                        <span class="text-blue-700 dark:text-blue-400">GET</span>{' '}
                        <span class="text-white">/api/v1/webhook/status/:id</span>
                        <span class="text-bambu-gray"> - {$t('settings.webhook.getSpecificStatus')}</span>
                      </div>
                      <div class="p-2 bg-bambu-dark rounded">
                        <span class="text-green-700 dark:text-green-400">POST</span>{' '}
                        <span class="text-white">/api/v1/webhook/queue</span>
                        <span class="text-bambu-gray"> - {$t('settings.webhook.addToQueue')}</span>
                      </div>
                      <div class="p-2 bg-bambu-dark rounded">
                        <span class="text-orange-700 dark:text-orange-400">POST</span>{' '}
                        <span class="text-white">/api/v1/webhook/printer/:id/pause</span>
                        <span class="text-bambu-gray"> - {$t('settings.webhook.pausePrint')}</span>
                      </div>
                      <div class="p-2 bg-bambu-dark rounded">
                        <span class="text-orange-700 dark:text-orange-400">POST</span>{' '}
                        <span class="text-white">/api/v1/webhook/printer/:id/resume</span>
                        <span class="text-bambu-gray"> - {$t('settings.webhook.resumePrint')}</span>
                      </div>
                      <div class="p-2 bg-bambu-dark rounded">
                        <span class="text-red-700 dark:text-red-400">POST</span>{' '}
                        <span class="text-white">/api/v1/webhook/printer/:id/stop</span>
                        <span class="text-bambu-gray"> - {$t('settings.webhook.stopPrint')}</span>
                      </div>
                    </div>
                  </CardContent>
                </Card>
              {/if}

              <!-- Long-lived camera-stream tokens (#1108) -->
              <Card className="mt-6">
                <CardHeader>
                  <h3
                    class="text-base font-semibold text-white flex items-center gap-2"
                    id="card-camera-tokens"
                  >
                    <Video class="w-4 h-4 text-bambu-green" />
                    {$t('cameraTokens.title', 'Camera API Tokens')}
                  </h3>
                </CardHeader>
                <CardContent>
                  {#if authEnabled && user?.id}
                    <CameraTokensSection />
                  {:else if !authEnabled}
                    <Button variant="secondary" onclick={() => navigate('/setup')}>
                      {$t('settings.enableAuthentication')}
                    </Button>
                  {/if}
                </CardContent>
              </Card>
            </div>

            <!-- Right Column - API Browser. Hidden from users without
              api_keys:read since the API Browser is the testing surface
              for those keys; non-admins land in this tab only for the
              Camera Tokens panel and don't need the browser. -->
            {#if hasPermission('api_keys:read')}<div>
                <div class="mb-6">
                  <h2 class="text-lg font-semibold text-white flex items-center gap-2" id="card-apibrowser">
                    <Globe class="w-5 h-5 text-bambu-green" />
                    {$t('settings.apiBrowser')}
                  </h2>
                  <p class="text-sm text-bambu-gray mt-1">
                    {$t('settings.apiBrowserDescription')}
                  </p>
                </div>

                <!-- API Key Input for Testing -->
                <Card className="mb-4">
                  <CardContent className="py-3">
                    <label for="api-browser-testing-key" class="block text-sm text-bambu-gray mb-2">
                      {$t('settings.apiKeyForTesting')}
                    </label>
                    <input
                      id="api-browser-testing-key"
                      type="text"
                      value={testApiKey}
                      oninput={(e) => (testApiKey = e.currentTarget.value)}
                      placeholder={$t('settings.apiKeyPlaceholder')}
                      class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white font-mono text-sm focus:border-bambu-green focus:outline-none"
                    />
                    <p class="text-xs text-bambu-gray mt-2">
                      {$t('settings.apiKeyHint')}
                    </p>
                  </CardContent>
                </Card>

                <APIBrowser apiKey={testApiKey} />
              </div>{/if}
          </div>{/if}

        <!-- Virtual Printer Tab -->
        {#if activeTab === 'virtual-printer'}<div id="card-vp">
            <VirtualPrinterList />
          </div>{/if}

        <!-- SpoolBuddy Tab -->
        {#if activeTab === 'spoolbuddy'}<div id="card-spoolbuddy">
            <SpoolBuddySettings />
          </div>{/if}

        <!-- Filament Tab -->
        <!-- Queue Tab — sub-tabs: Queue & Dispatch (current content) / Pipelines (#1425) -->
        {#if activeTab === 'queue'}<div class="space-y-3">
            <!-- Sub-tab nav, mirroring the Authentication tab pattern -->
            <div class="flex gap-1 border-b border-bambu-dark-tertiary">
              <button
                onclick={() => handleTabChange('queue', 'dispatch')}
                class={`px-4 py-2 text-sm font-medium transition-colors border-b-2 -mb-px flex items-center gap-2 ${
                  queueSubTab === 'dispatch'
                    ? 'text-bambu-green border-bambu-green'
                    : 'text-bambu-gray hover:text-gray-900 dark:hover:text-white border-transparent'
                }`}
              >
                <ListOrdered class="w-4 h-4" />
                {$t('settings.tabs.queueDispatch', 'Queue & Dispatch')}
              </button>
              <button
                onclick={() => handleTabChange('queue', 'pipelines')}
                class={`px-4 py-2 text-sm font-medium transition-colors border-b-2 -mb-px flex items-center gap-2 ${
                  queueSubTab === 'pipelines'
                    ? 'text-bambu-green border-bambu-green'
                    : 'text-bambu-gray hover:text-gray-900 dark:hover:text-white border-transparent'
                }`}
              >
                <Workflow class="w-4 h-4" />
                {$t('settings.tabs.queuePipelines', 'Pipelines')}
              </button>
            </div>

            {#if queueSubTab === 'pipelines'}<SlicerPipelinesPanel />{/if}
            {#if queueSubTab === 'dispatch' && localSettings}<div
                class="flex flex-col lg:flex-row gap-4 lg:gap-6"
              >
                <!-- Left Column -->
                <div class="lg:w-1/2 space-y-3">
                  <!-- Default Print Options -->
                  <Card id="card-print-options">
                    <CardHeader>
                      <h3 class="text-base font-semibold text-white flex items-center gap-2">
                        <ListOrdered class="w-4 h-4 text-bambu-green" />
                        {$t('settings.defaultPrintOptions', 'Default Print Options')}
                      </h3>
                    </CardHeader>
                    <CardContent className="space-y-3">
                      <p class="text-xs text-bambu-gray">
                        {$t(
                          'settings.defaultPrintOptionsDescription',
                          'Set default values for print options when starting new prints. These can be overridden per print in the print dialog.',
                        )}
                      </p>
                      {#each [{ key: 'default_bed_levelling' as const, label: $t('settings.defaultBedLevelling', 'Bed Levelling'), desc: $t('settings.defaultBedLevellingDesc', 'Auto-level bed before print'), fallback: true, dualNozzleOnly: false }, { key: 'default_flow_cali' as const, label: $t('settings.defaultFlowCali', 'Flow Calibration'), desc: $t('settings.defaultFlowCaliDesc', 'Calibrate extrusion flow'), fallback: false, dualNozzleOnly: false }, { key: 'default_vibration_cali' as const, label: $t('settings.defaultVibrationCali', 'Vibration Calibration'), desc: $t('settings.defaultVibrationCaliDesc', 'Reduce ringing artifacts'), fallback: true, dualNozzleOnly: false }, { key: 'default_layer_inspect' as const, label: $t('settings.defaultLayerInspect', 'First Layer Inspection'), desc: $t('settings.defaultLayerInspectDesc', 'AI inspection of first layer'), fallback: false, dualNozzleOnly: false }, { key: 'default_timelapse' as const, label: $t('settings.defaultTimelapse', 'Timelapse'), desc: $t('settings.defaultTimelapseDesc', 'Record timelapse video'), fallback: false, dualNozzleOnly: false }, { key: 'default_nozzle_offset_cali' as const, label: $t('settings.defaultNozzleOffsetCali', 'Nozzle Offset Calibration'), desc: $t('settings.defaultNozzleOffsetCaliDesc', 'Calibrate nozzle offsets between extruders'), fallback: true, dualNozzleOnly: true }].filter(({ dualNozzleOnly }) => !dualNozzleOnly || (printers || []).some((p) => p.nozzle_count === 2)) as { key, label, desc, fallback } (key)}
                        <div class="flex items-center justify-between">
                          <div class="flex-1 mr-4">
                            <label for={`default-${key}`} class="block text-sm text-white">{label}</label>
                            <p class="text-xs text-bambu-gray mt-0.5">{desc}</p>
                          </div>
                          <label class="relative inline-flex items-center cursor-pointer">
                            <input
                              id={`default-${key}`}
                              type="checkbox"
                              checked={localSettings[key] ?? fallback}
                              onchange={(e) => updateSetting(key, e.currentTarget.checked, e.currentTarget)}
                              class="sr-only peer"
                            />
                            <div
                              class="w-11 h-6 bg-bambu-dark-tertiary peer-focus:outline-none rounded-full peer peer-checked:after:translate-x-full peer-checked:after:border-white after:content-[''] after:absolute after:top-[2px] after:left-[2px] after:bg-white after:rounded-full after:h-5 after:w-5 after:transition-all peer-checked:bg-bambu-green"
                            ></div>
                          </label>
                        </div>
                      {/each}
                    </CardContent>
                  </Card>

                  <!-- Plate-Clear Confirmation -->
                  <Card id="card-plate">
                    <CardHeader>
                      <h3 class="text-base font-semibold text-white flex items-center gap-2">
                        <Shield class="w-4 h-4 text-bambu-green" />
                        {$t('settings.plateClear', 'Plate-Clear Confirmation')}
                      </h3>
                    </CardHeader>
                    <CardContent className="space-y-3">
                      <div class="flex items-center justify-between">
                        <div class="flex-1 mr-4">
                          <label for="require-plate-clear" class="block text-sm text-white">
                            {$t('settings.requirePlateClear', 'Require plate-clear confirmation')}
                          </label>
                          <p class="text-xs text-bambu-gray mt-1">
                            {$t(
                              'settings.requirePlateClearDescription',
                              'When enabled, the scheduler waits for per-printer plate-clear confirmation before starting queued prints on printers with finished jobs. Disabling this also hides the plate status badge and the "Mark plate as cleared" button on printer cards.',
                            )}
                          </p>
                        </div>
                        <label class="relative inline-flex items-center cursor-pointer">
                          <input
                            id="require-plate-clear"
                            type="checkbox"
                            checked={draft.require_plate_clear ?? false}
                            onchange={(e) =>
                              updateSetting('require_plate_clear', e.currentTarget.checked, e.currentTarget)}
                            class="sr-only peer"
                          />
                          <div
                            class="w-11 h-6 bg-bambu-dark-tertiary peer-focus:outline-none rounded-full peer peer-checked:after:translate-x-full peer-checked:after:border-white after:content-[''] after:absolute after:top-[2px] after:left-[2px] after:bg-white after:rounded-full after:h-5 after:w-5 after:transition-all peer-checked:bg-bambu-green"
                          ></div>
                        </label>
                      </div>
                    </CardContent>
                  </Card>

                  <!-- Temperature & Fan Presets -->
                  <Card id="card-temp-fan-presets">
                    <CardHeader>
                      <h3 class="text-base font-semibold text-white flex items-center gap-2">
                        <Thermometer class="w-4 h-4 text-bambu-green" />
                        {$t('settings.tempFanPresetsTitle', 'Temperature & Fan Presets')}
                      </h3>
                    </CardHeader>
                    <CardContent className="space-y-4">
                      <p class="text-xs text-bambu-gray">
                        {$t(
                          'settings.tempFanPresetsDescription',
                          'Customize the quick-select values shown in printer-card temperature and fan-speed popovers. The Off button is always shown.',
                        )}
                      </p>
                      {#each PRESET_CATEGORIES as category}
                        {@const raw = localSettings?.[category.key] ?? ''}
                        {@const triple = parsePresetTriple(raw, category.defaults, category.lo, category.hi)}
                        {@const unitLabel = category.unit === 'C' ? '°C' : '%'}
                        {@const labelKeyMap = {
                          nozzle_temp_presets: 'tempFanPresetsNozzle',
                          bed_temp_presets: 'tempFanPresetsBed',
                          chamber_temp_presets: 'tempFanPresetsChamber',
                          fan_speed_presets: 'tempFanPresetsFan',
                        } as const}
                        {@const fallbackLabels = {
                          nozzle_temp_presets: 'Nozzle temperature',
                          bed_temp_presets: 'Bed temperature',
                          chamber_temp_presets: 'Chamber temperature',
                          fan_speed_presets: 'Fan speed',
                        } as const}
                        {@const rowLabel = $t(
                          `settings.${labelKeyMap[category.key]}`,
                          fallbackLabels[category.key],
                        )}
                        <div role="group" aria-label={rowLabel}>
                          <div class="flex items-center justify-between mb-1">
                            <span class="text-sm text-white">
                              {rowLabel}
                              <span class="text-bambu-gray text-xs">
                                ({unitLabel} · {category.lo}–{category.hi})
                              </span>
                            </span>
                            <button
                              type="button"
                              onclick={() => updateSetting(category.key, '')}
                              title={$t('settings.tempFanPresetsReset', 'Reset to defaults')}
                              class="text-bambu-gray hover:text-white transition-colors p-1 rounded hover:bg-bambu-dark-tertiary"
                            >
                              <RotateCcw class="w-3.5 h-3.5" />
                            </button>
                          </div>
                          <div class="flex gap-2">
                            {#each [0, 1, 2] as idx (idx)}
                              <label class="flex-1 min-w-0">
                                <span class="sr-only">{rowLabel} {idx + 1}</span>
                                <input
                                  type="number"
                                  min={category.lo}
                                  max={category.hi}
                                  value={triple[idx]}
                                  oninput={(e) => {
                                    const next: [number, number, number] = [triple[0], triple[1], triple[2]];
                                    const parsedValue = parseInt(e.currentTarget.value, 10);
                                    const clamped = Math.max(
                                      category.lo,
                                      Math.min(
                                        category.hi,
                                        Number.isFinite(parsedValue) ? parsedValue : category.lo,
                                      ),
                                    );
                                    next[idx] = clamped;
                                    updateSetting(category.key, JSON.stringify(next));
                                  }}
                                  class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white text-sm focus:outline-none focus:border-bambu-green"
                                />
                              </label>
                            {/each}
                          </div>
                        </div>
                      {/each}
                    </CardContent>
                  </Card>

                  <!-- Staggered Batch Start -->
                  <Card id="card-staggered">
                    <CardHeader>
                      <h3 class="text-base font-semibold text-white flex items-center gap-2">
                        <Layers class="w-4 h-4 text-bambu-green" />
                        {$t('settings.staggeredStart', 'Staggered Start')}
                      </h3>
                    </CardHeader>
                    <CardContent className="space-y-3">
                      <p class="text-xs text-bambu-gray">
                        {$t(
                          'settings.staggeredStartDescription',
                          'Default group size and interval when staggering multi-printer batch starts. Can be overridden per batch in the print modal.',
                        )}
                      </p>
                      <div class="flex gap-4">
                        <div class="flex-1">
                          <label for="workflow-stagger-group-size" class="block text-xs text-bambu-gray mb-1">
                            {$t('settings.staggerGroupSize', 'Group size')}
                          </label>
                          <input
                            id="workflow-stagger-group-size"
                            type="number"
                            min={1}
                            max={50}
                            value={draft.stagger_group_size ?? 2}
                            oninput={(e) =>
                              updateSetting(
                                'stagger_group_size',
                                Math.max(1, Math.min(50, parseInt(e.currentTarget.value) || 1)),
                                e.currentTarget,
                              )}
                            class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white text-sm focus:outline-none focus:border-bambu-green"
                          />
                          <p class="text-xs text-bambu-gray mt-1">
                            {$t(
                              'settings.staggerGroupSizeHelp',
                              'Printers to start simultaneously per group',
                            )}
                          </p>
                        </div>
                        <div class="flex-1">
                          <label for="workflow-stagger-interval" class="block text-xs text-bambu-gray mb-1">
                            {$t('settings.staggerInterval', 'Interval (minutes)')}
                          </label>
                          <input
                            id="workflow-stagger-interval"
                            type="number"
                            min={1}
                            max={60}
                            value={draft.stagger_interval_minutes ?? 5}
                            oninput={(e) =>
                              updateSetting(
                                'stagger_interval_minutes',
                                Math.max(1, Math.min(60, parseInt(e.currentTarget.value) || 1)),
                                e.currentTarget,
                              )}
                            class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white text-sm focus:outline-none focus:border-bambu-green"
                          />
                          <p class="text-xs text-bambu-gray mt-1">
                            {$t('settings.staggerIntervalHelp', 'Delay between each group starting')}
                          </p>
                        </div>
                      </div>
                    </CardContent>
                  </Card>

                  <!-- Preheat & Heat Soak (#1468) -->
                  <Card id="card-preheat">
                    <CardHeader>
                      <h3 class="text-base font-semibold text-white flex items-center gap-2">
                        <Flame class="w-4 h-4 text-amber-600 dark:text-amber-400" />
                        {$t('settings.preheatTitle', 'Preheat & Heat Soak')}
                      </h3>
                    </CardHeader>
                    <CardContent className="space-y-3">
                      <p class="text-xs text-bambu-gray">
                        {$t(
                          'settings.preheatDescription',
                          'Heat the bed (and chamber, if supported) and hold at temperature before each queued print starts. Helpful for engineering filaments (PA, ABS) on printers without an active chamber heater — the bed warms the chamber by radiation while the soak timer runs. The bed target is read from the print file; chamber behaviour depends on printer model.',
                        )}
                      </p>
                      <div class="flex items-center justify-between">
                        <div class="flex-1 mr-4">
                          <label for="preheat-enabled" class="text-sm text-white">
                            {$t('settings.preheatEnabled', 'Enable preheat & soak')}
                          </label>
                          <p class="text-xs text-bambu-gray mt-0.5">
                            {$t(
                              'settings.preheatEnabledDesc',
                              'When off, queued prints dispatch immediately.',
                            )}
                          </p>
                        </div>
                        <label class="relative inline-flex items-center cursor-pointer">
                          <input
                            id="preheat-enabled"
                            type="checkbox"
                            checked={draft.preheat_enabled ?? false}
                            onchange={(e) =>
                              updateSetting('preheat_enabled', e.currentTarget.checked, e.currentTarget)}
                            class="sr-only peer"
                          />
                          <div
                            class="w-11 h-6 bg-bambu-dark-tertiary peer-focus:outline-none rounded-full peer peer-checked:after:translate-x-full peer-checked:after:border-white after:content-[''] after:absolute after:top-[2px] after:left-[2px] after:bg-white after:rounded-full after:h-5 after:w-5 after:transition-all peer-checked:bg-bambu-green"
                          ></div>
                        </label>
                      </div>
                      <div class="grid grid-cols-1 sm:grid-cols-2 gap-3 pt-1">
                        <div>
                          <label for="preheat-max-wait-seconds" class="block text-xs text-bambu-gray mb-1">
                            {$t('settings.preheatMaxWait', 'Max wait (seconds)')}
                          </label>
                          <input
                            id="preheat-max-wait-seconds"
                            type="number"
                            min={60}
                            max={3600}
                            value={draft.preheat_max_wait_seconds ?? 900}
                            oninput={(e) =>
                              updateSetting(
                                'preheat_max_wait_seconds',
                                Math.max(60, Math.min(3600, parseInt(e.currentTarget.value) || 900)),
                                e.currentTarget,
                              )}
                            class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white text-sm focus:outline-none focus:border-bambu-green disabled:opacity-50"
                            disabled={!(draft.preheat_enabled ?? false)}
                          />
                          <p class="text-xs text-bambu-gray mt-1">
                            {$t(
                              'settings.preheatMaxWaitHelp',
                              'Cap on the chamber warm-up phase before falling through.',
                            )}
                          </p>
                        </div>
                        <div>
                          <label for="preheat-soak-seconds" class="block text-xs text-bambu-gray mb-1">
                            {$t('settings.preheatSoak', 'Soak (seconds)')}
                          </label>
                          <input
                            id="preheat-soak-seconds"
                            type="number"
                            min={0}
                            max={1800}
                            value={draft.preheat_soak_seconds ?? 300}
                            oninput={(e) =>
                              updateSetting(
                                'preheat_soak_seconds',
                                Math.max(0, Math.min(1800, parseInt(e.currentTarget.value) || 0)),
                                e.currentTarget,
                              )}
                            class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white text-sm focus:outline-none focus:border-bambu-green disabled:opacity-50"
                            disabled={!(draft.preheat_enabled ?? false)}
                          />
                          <p class="text-xs text-bambu-gray mt-1">
                            {$t(
                              'settings.preheatSoakHelp',
                              'Hold time after target reached or max-wait elapsed.',
                            )}
                          </p>
                        </div>
                      </div>
                      <!-- Per-filament chamber target editor (#1468) -->
                      <div class="pt-2 border-t border-bambu-dark-tertiary/50">
                        <div class="flex items-center justify-between mb-1">
                          <span class="text-sm text-white">
                            {$t('settings.preheatFilamentTargetsLabel', 'Per-filament chamber target (°C)')}
                          </span>
                          <button
                            type="button"
                            onclick={() => updateSetting('preheat_filament_targets', '')}
                            title={$t('settings.preheatFilamentTargetsReset', 'Reset to defaults')}
                            class="text-bambu-gray hover:text-white transition-colors p-1 rounded hover:bg-bambu-dark-tertiary"
                          >
                            <RotateCcw class="w-3.5 h-3.5" />
                          </button>
                        </div>
                        <p class="text-xs text-bambu-gray mb-2">
                          {$t(
                            'settings.preheatFilamentTargetsHint',
                            'Bambuddy picks the highest target across the loaded AMS slots; PLA-only prints derive 0 and skip the chamber phase automatically.',
                          )}
                        </p>
                        <PreheatFilamentTargetsEditor
                          value={draft.preheat_filament_targets ?? ''}
                          onChange={(v) => updateSetting('preheat_filament_targets', v)}
                          disabled={!(draft.preheat_enabled ?? false)}
                        />
                      </div>
                      <p class="text-xs text-bambu-gray pt-1 border-t border-bambu-dark-tertiary/50">
                        <span class="font-medium text-bambu-gray/90">
                          {$t('settings.preheatHardwareTitle', 'Per-printer behaviour:')}
                        </span>{' '}
                        {$t(
                          'settings.preheatHardwareDetail',
                          'H2C/H2D/H2D Pro/H2S/X2D/X1E actively heat the chamber via M141. X1C/P2S read chamber temp but rely on bed-radiation heating. P1S/P1P/A1/A1 Mini have no chamber sensor — only the soak timer applies.',
                        )}
                      </p>
                    </CardContent>
                  </Card>

                  <!-- G-code Injection (#422) -->
                  <Card id="card-gcode">
                    <CardHeader>
                      <h3 class="text-base font-semibold text-white flex items-center gap-2">
                        <Code class="w-4 h-4 text-bambu-green" />
                        {$t('settings.gcodeInjection', 'G-code Injection')}
                      </h3>
                    </CardHeader>
                    <CardContent className="space-y-3">
                      <p class="text-xs text-bambu-gray">
                        {$t(
                          'settings.gcodeInjectionDescription',
                          'Configure custom G-code to inject at the start and/or end of prints for auto-print systems like Farmloop, SwapMod, AutoClear, and Printflow 3D. Snippets are configured per printer model and applied when "Inject G-code" is enabled on a queue item.',
                        )}
                      </p>
                      <div class="contents">
                        {#snippet gcodeEditor()}
                          {@const gcodeSnippets: Record<string, { start_gcode: string; end_gcode: string }> = (() => {
                  try {
                    return draft.gcode_snippets ? JSON.parse(draft.gcode_snippets) : {};
                  } catch {
                    return {};
                  }
                })()}
                          {@const printerModels = [
                            ...new Set((printers || []).filter((p) => p.model).map((p) => p.model as string)),
                          ].sort()}
                          {@const updateSnippet = (
                            model: string,
                            field: 'start_gcode' | 'end_gcode',
                            value: string,
                          ) => {
                            const updated = { ...gcodeSnippets };
                            if (!updated[model]) {
                              updated[model] = { start_gcode: '', end_gcode: '' };
                            }
                            updated[model][field] = value;
                            // Remove model entry if both fields are empty
                            if (!updated[model].start_gcode && !updated[model].end_gcode) {
                              delete updated[model];
                            }
                            const newValue = Object.keys(updated).length > 0 ? JSON.stringify(updated) : '';
                            // Update local state for immediate UI feedback, save on blur
                            localSettings = localSettings
                              ? updateSettingsDraft(localSettings, 'gcode_snippets', newValue)
                              : null;
                            pendingGcodeSnippets = newValue;
                          }}
                          {@const saveGcodeSnippets = () => {
                            if (pendingGcodeSnippets !== null) {
                              updateMutation.mutate({ gcode_snippets: pendingGcodeSnippets });
                              pendingGcodeSnippets = null;
                            }
                          }}
                          {#if printerModels.length === 0}<p class="text-sm text-bambu-gray italic">
                              {$t(
                                'settings.gcodeInjectionNoPrinters',
                                'No printers found. Add printers to configure G-code snippets.',
                              )}
                            </p>
                          {:else}
                            {#each printerModels as model}
                              {@const snippet = gcodeSnippets[model] || { start_gcode: '', end_gcode: '' }}
                              {@const hasContent = !!(snippet.start_gcode || snippet.end_gcode)}
                              <Collapsible
                                defaultOpen={hasContent}
                                className="border border-bambu-dark-tertiary rounded-lg px-3 py-2"
                              >
                                {#snippet summary()}<div class="flex items-center gap-2">
                                    <h4 class="text-sm font-medium text-white">{model}</h4>
                                    {#if hasContent}<span
                                        class="text-xs px-1.5 py-0.5 rounded bg-bambu-green/20 text-bambu-green"
                                      >
                                        {$t('settings.gcodeConfigured', 'Configured')}
                                      </span>{/if}
                                  </div>{/snippet}

                                <div class="space-y-2">
                                  <div>
                                    <label
                                      for={`gcode-start-${model}`}
                                      class="block text-xs text-bambu-gray mb-1"
                                    >
                                      {$t('settings.gcodeStartLabel', 'Start G-code')}
                                    </label>
                                    <textarea
                                      id={`gcode-start-${model}`}
                                      value={snippet.start_gcode}
                                      oninput={(e) =>
                                        updateSnippet(model, 'start_gcode', e.currentTarget.value)}
                                      onblur={saveGcodeSnippets}
                                      placeholder={$t(
                                        'settings.gcodeStartPlaceholder',
                                        'G-code prepended before the print starts...',
                                      )}
                                      rows={3}
                                      class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white text-xs font-mono focus:outline-none focus:border-bambu-green resize-y"
                                    ></textarea>
                                  </div>
                                  <div>
                                    <label
                                      for={`gcode-end-${model}`}
                                      class="block text-xs text-bambu-gray mb-1"
                                    >
                                      {$t('settings.gcodeEndLabel', 'End G-code')}
                                    </label>
                                    <textarea
                                      id={`gcode-end-${model}`}
                                      value={snippet.end_gcode}
                                      oninput={(e) =>
                                        updateSnippet(model, 'end_gcode', e.currentTarget.value)}
                                      onblur={saveGcodeSnippets}
                                      placeholder={$t(
                                        'settings.gcodeEndPlaceholder',
                                        'G-code appended after the print ends...',
                                      )}
                                      rows={3}
                                      class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white text-xs font-mono focus:outline-none focus:border-bambu-green resize-y"
                                    ></textarea>
                                  </div>
                                </div>
                              </Collapsible>
                            {/each}
                          {/if}
                        {/snippet}
                        {@render gcodeEditor()}
                      </div>
                    </CardContent>
                  </Card>
                </div>
                <!-- Right Column -->
                <div class="lg:w-1/2 space-y-3">
                  <!-- Slicer Pipelines (#1425 PR C). Cap on the copies input in
              the Run-with-pipeline modal to prevent fat-fingered queue
              floods. Hard ceiling at 1000 enforced server-side. -->
                  <Card id="card-pipelines">
                    <CardHeader>
                      <h3 class="text-base font-semibold text-white flex items-center gap-2">
                        <Workflow class="w-4 h-4 text-bambu-green" />
                        {$t('settings.pipelineLimits.title', 'Slicer Pipeline limits')}
                      </h3>
                    </CardHeader>
                    <CardContent className="space-y-2">
                      <div class="flex items-center justify-between gap-3">
                        <div class="flex-1">
                          <p class="text-sm text-white">
                            {$t('settings.pipelineLimits.maxCopiesLabel', 'Max copies per run')}
                          </p>
                          <p class="text-xs text-bambu-gray mt-0.5">
                            {$t(
                              'settings.pipelineLimits.maxCopiesDesc',
                              'Upper bound on the copies operators can request when running a pipeline. Server-side hard cap is 1000.',
                            )}
                          </p>
                        </div>
                        <input
                          type="number"
                          min={1}
                          max={1000}
                          value={draft.pipeline_max_copies ?? 50}
                          oninput={(e) => {
                            const n = parseInt(e.currentTarget.value, 10);
                            if (Number.isNaN(n)) return;
                            updateSetting('pipeline_max_copies', Math.max(1, Math.min(1000, n)));
                          }}
                          aria-label={$t('settings.pipelineLimits.maxCopiesLabel', 'Max copies per run')}
                          class="w-24 px-2 py-1 bg-bambu-dark border border-bambu-dark-tertiary rounded text-white text-sm"
                        />
                      </div>
                    </CardContent>
                  </Card>

                  <!-- Slicer -->
                  <Card id="card-slicer">
                    <CardHeader>
                      <h3 class="text-base font-semibold text-white flex items-center gap-2">
                        <Cog class="w-4 h-4 text-bambu-green" />
                        {$t('settings.slicerCard', 'Slicer')}
                      </h3>
                    </CardHeader>
                    <CardContent className="space-y-3">
                      <div>
                        <label for="preferred-slicer" class="block text-sm text-bambu-gray mb-1">
                          {$t('settings.preferredSlicer')}
                        </label>
                        <div class="relative">
                          <select
                            id="preferred-slicer"
                            value={draft.preferred_slicer ?? 'bambu_studio'}
                            onchange={(e) =>
                              updateSetting(
                                'preferred_slicer',
                                e.currentTarget.value as 'bambu_studio' | 'orcaslicer',
                                e.currentTarget,
                              )}
                            class="w-full px-3 py-2 pr-10 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none appearance-none cursor-pointer"
                          >
                            <option value="bambu_studio">{$t('settings.slicerBambuStudio')}</option>
                            <option value="orcaslicer">{$t('settings.slicerOrcaSlicer')}</option>
                          </select>
                          <ChevronDown
                            class="absolute right-3 top-1/2 -translate-y-1/2 w-4 h-4 text-bambu-gray pointer-events-none"
                          />
                        </div>
                        <p class="text-xs text-bambu-gray mt-1">
                          {$t('settings.preferredSlicerDescription')}
                        </p>
                        <!-- Upstream OrcaSlicer 2.3.2 / 2.4.0-dev have two known
                    CLI bugs that block slicing many Bambu-authored 3MFs:
                    a SIGSEGV on painted multi-extruder 3MFs (#12426) and
                    a strict range-check on sentinel parameter values
                    BambuStudio writes by default. Until the upstream
                    fixes land, surface a clear warning when a user has
                    OrcaSlicer selected so they know what to expect; we
                    don't auto-switch them in case they're testing. -->
                        {#if (draft.preferred_slicer ?? 'bambu_studio') === 'orcaslicer'}<div
                            role="alert"
                            class="text-xs text-amber-800 dark:text-amber-200 bg-amber-50 dark:bg-amber-900/20 border border-amber-300 dark:border-amber-700/40 rounded p-2 mt-2"
                          >
                            {$t(
                              'settings.orcaslicerKnownIssuesWarning',
                              'OrcaSlicer 2.3.2 / 2.4.0-dev have known CLI bugs that block slicing many Bambu-authored 3MFs — see upstream issues #12426 (segfault on painted multi-extruder files) and #13386 (parameter-range strict-validation reject). Bambu Studio is recommended until the upstream fixes land.',
                            )}
                          </div>{/if}
                      </div>
                      <!-- Desktop "Open in Slicer" override (#1329). Independent of the
                  API slicer so a user can slice via the Bambu Studio sidecar
                  but open files locally in OrcaSlicer, or vice versa. -->
                      <div>
                        <label for="open-in-slicer" class="block text-sm text-bambu-gray mb-1">
                          {$t('settings.openInSlicerLabel', 'Open in Slicer')}
                        </label>
                        <div class="relative">
                          <select
                            id="open-in-slicer"
                            value={draft.open_in_slicer ?? ''}
                            onchange={(e) =>
                              updateSetting(
                                'open_in_slicer',
                                e.currentTarget.value === ''
                                  ? null
                                  : (e.currentTarget.value as 'bambu_studio' | 'orcaslicer'),
                              )}
                            class="w-full px-3 py-2 pr-10 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none appearance-none cursor-pointer"
                          >
                            <option value="">
                              {$t('settings.openInSlicerInherit', 'Same as API slicer')}
                            </option>
                            <option value="bambu_studio">{$t('settings.slicerBambuStudio')}</option>
                            <option value="orcaslicer">{$t('settings.slicerOrcaSlicer')}</option>
                          </select>
                          <ChevronDown
                            class="absolute right-3 top-1/2 -translate-y-1/2 w-4 h-4 text-bambu-gray pointer-events-none"
                          />
                        </div>
                        <p class="text-xs text-bambu-gray mt-1">
                          {$t(
                            'settings.openInSlicerDescription',
                            "Desktop slicer used by the 'Open in Slicer' button. Leave on 'Same as API slicer' to inherit, or pick a different slicer to use locally.",
                          )}
                        </p>
                      </div>
                      <div class="flex items-center justify-between gap-3">
                        <div class="min-w-0">
                          <label for="use-slicer-api" class="block text-white">
                            {$t('settings.useSlicerApi')}
                          </label>
                          <p class="text-sm text-bambu-gray">
                            {$t('settings.useSlicerApiDescription')}
                          </p>
                        </div>
                        <label class="flex items-center cursor-pointer shrink-0">
                          <input
                            id="use-slicer-api"
                            type="checkbox"
                            checked={draft.use_slicer_api ?? false}
                            onchange={(e) =>
                              updateSetting('use_slicer_api', e.currentTarget.checked, e.currentTarget)}
                            class="sr-only peer"
                          />
                          <div
                            class="relative w-11 h-6 bg-bambu-dark-tertiary rounded-full peer peer-checked:bg-bambu-green peer-focus:outline-none peer-focus:ring-2 peer-focus:ring-bambu-green/50 transition-colors after:content-[''] after:absolute after:top-0.5 after:left-0.5 after:bg-white after:rounded-full after:h-5 after:w-5 after:transition-transform peer-checked:after:translate-x-5"
                          ></div>
                        </label>
                      </div>
                      {#if draft.use_slicer_api ?? false}<div>
                          <label for="workflow-slicer-api-url" class="block text-sm text-bambu-gray mb-1">
                            {(draft.preferred_slicer ?? 'bambu_studio') === 'orcaslicer'
                              ? $t('settings.orcaslicerApiUrl', 'OrcaSlicer sidecar URL')
                              : $t('settings.bambuStudioApiUrl', 'Bambu Studio sidecar URL')}
                          </label>
                          <input
                            id="workflow-slicer-api-url"
                            type="text"
                            value={((draft.preferred_slicer ?? 'bambu_studio') === 'orcaslicer'
                              ? draft.orcaslicer_api_url
                              : draft.bambu_studio_api_url) ?? ''}
                            oninput={(e) =>
                              updateSetting(
                                (draft.preferred_slicer ?? 'bambu_studio') === 'orcaslicer'
                                  ? 'orcaslicer_api_url'
                                  : 'bambu_studio_api_url',
                                e.currentTarget.value,
                              )}
                            placeholder={(draft.preferred_slicer ?? 'bambu_studio') === 'orcaslicer'
                              ? 'http://localhost:3003'
                              : 'http://localhost:3001'}
                            class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none placeholder:text-bambu-gray/40"
                          />
                          <p class="text-xs text-bambu-gray mt-1">
                            {$t(
                              'settings.slicerApiUrlDescription',
                              'URL of the slicer-API sidecar container. Leave blank to use the SLICER_API_URL / BAMBU_STUDIO_API_URL env var defaults.',
                            )}
                          </p>
                        </div>{/if}
                    </CardContent>
                  </Card>

                  <!-- Slicer Preset Bundles — only meaningful when the sidecar is in use,
              since uploads / lists round-trip through it. Hide it entirely when
              use_slicer_api is off so the Settings page doesn't show a panel that
              can't do anything. -->
                  {#if draft.use_slicer_api ?? false}<SlicerBundlesPanel />{/if}

                  <!-- Auto-Drying -->
                  <Card>
                    <CardHeader>
                      <h3 class="text-base font-semibold text-white flex items-center gap-2" id="card-drying">
                        <Flame class="w-4 h-4 text-amber-600 dark:text-amber-400" />
                        {$t('settings.queueDrying')}
                      </h3>
                    </CardHeader>
                    <CardContent className="space-y-3">
                      <p class="text-xs text-bambu-gray">
                        {$t('settings.queueDryingDescription')}
                      </p>
                      <div class="flex items-center justify-between">
                        <div>
                          <label for="queue-drying-enabled" class="block text-sm text-white">
                            {$t('settings.queueDryingEnabled')}
                          </label>
                          <p class="text-xs text-bambu-gray mt-0.5">
                            {$t('settings.queueDryingEnabledDescription')}
                          </p>
                        </div>
                        <label class="relative inline-flex items-center cursor-pointer">
                          <input
                            type="checkbox"
                            id="queue-drying-enabled"
                            checked={draft.queue_drying_enabled ?? false}
                            onchange={(e) =>
                              updateSetting('queue_drying_enabled', e.currentTarget.checked, e.currentTarget)}
                            class="sr-only peer"
                          />
                          <div
                            class="w-11 h-6 bg-bambu-dark-tertiary peer-focus:outline-none rounded-full peer peer-checked:after:translate-x-full peer-checked:after:border-white after:content-[''] after:absolute after:top-[2px] after:left-[2px] after:bg-white after:rounded-full after:h-5 after:w-5 after:transition-all peer-checked:bg-bambu-green"
                          ></div>
                        </label>
                      </div>
                      {#if draft.queue_drying_enabled}<div class="flex items-center justify-between">
                          <div>
                            <label for="queue-drying-block" class="block text-sm text-white">
                              {$t('settings.queueDryingBlock')}
                            </label>
                            <p class="text-xs text-bambu-gray mt-0.5">
                              {$t('settings.queueDryingBlockDescription')}
                            </p>
                          </div>
                          <label class="relative inline-flex items-center cursor-pointer">
                            <input
                              type="checkbox"
                              id="queue-drying-block"
                              checked={draft.queue_drying_block ?? false}
                              onchange={(e) =>
                                updateSetting('queue_drying_block', e.currentTarget.checked, e.currentTarget)}
                              class="sr-only peer"
                            />
                            <div
                              class="w-11 h-6 bg-bambu-dark-tertiary peer-focus:outline-none rounded-full peer peer-checked:after:translate-x-full peer-checked:after:border-white after:content-[''] after:absolute after:top-[2px] after:left-[2px] after:bg-white after:rounded-full after:h-5 after:w-5 after:transition-all peer-checked:bg-amber-500"
                            ></div>
                          </label>
                        </div>{/if}
                      <div class="flex items-center justify-between">
                        <div>
                          <label for="ambient-drying-enabled" class="block text-sm text-white">
                            {$t('settings.ambientDryingEnabled')}
                          </label>
                          <p class="text-xs text-bambu-gray mt-0.5">
                            {$t('settings.ambientDryingEnabledDescription')}
                          </p>
                        </div>
                        <label class="relative inline-flex items-center cursor-pointer">
                          <input
                            type="checkbox"
                            id="ambient-drying-enabled"
                            checked={draft.ambient_drying_enabled ?? false}
                            onchange={(e) =>
                              updateSetting(
                                'ambient_drying_enabled',
                                e.currentTarget.checked,
                                e.currentTarget,
                              )}
                            class="sr-only peer"
                          />
                          <div
                            class="w-11 h-6 bg-bambu-dark-tertiary peer-focus:outline-none rounded-full peer peer-checked:after:translate-x-full peer-checked:after:border-white after:content-[''] after:absolute after:top-[2px] after:left-[2px] after:bg-white after:rounded-full after:h-5 after:w-5 after:transition-all peer-checked:bg-bambu-green"
                          ></div>
                        </label>
                      </div>
                      <div class="flex items-center justify-between">
                        <div>
                          <label for="print-drying-enabled" class="block text-sm text-white">
                            {$t('settings.printDryingEnabled')}
                          </label>
                          <p class="text-xs text-bambu-gray mt-0.5">
                            {$t('settings.printDryingEnabledDescription')}
                          </p>
                        </div>
                        <label class="relative inline-flex items-center cursor-pointer">
                          <input
                            type="checkbox"
                            id="print-drying-enabled"
                            checked={draft.print_drying_enabled ?? false}
                            onchange={(e) =>
                              updateSetting('print_drying_enabled', e.currentTarget.checked, e.currentTarget)}
                            class="sr-only peer"
                          />
                          <div
                            class="w-11 h-6 bg-bambu-dark-tertiary peer-focus:outline-none rounded-full peer peer-checked:after:translate-x-full peer-checked:after:border-white after:content-[''] after:absolute after:top-[2px] after:left-[2px] after:bg-white after:rounded-full after:h-5 after:w-5 after:transition-all peer-checked:bg-bambu-green"
                          ></div>
                        </label>
                      </div>
                      <!-- Drying Presets Table -->
                      <div class="space-y-2">
                        <p class="text-sm text-white font-medium">{$t('settings.dryingPresets')}</p>
                        <p class="text-xs text-bambu-gray">{$t('settings.dryingPresetsDescription')}</p>
                        <div class="overflow-x-auto">
                          <table class="w-full text-xs">
                            <thead>
                              <tr class="text-bambu-gray border-b border-bambu-dark-tertiary">
                                <th class="text-left py-1.5" scope="col">{$t('settings.dryingFilament')}</th>
                                <th
                                  id="drying-ams-2-pro"
                                  class="text-center py-1.5"
                                  colspan={2}
                                  scope="colgroup"
                                >
                                  AMS 2 Pro
                                </th>
                                <th
                                  id="drying-ams-ht"
                                  class="text-center py-1.5"
                                  colspan={2}
                                  scope="colgroup"
                                >
                                  AMS-HT
                                </th>
                              </tr>
                              <tr class="sr-only">
                                <th scope="col">{$t('settings.dryingFilament')}</th>
                                <th id="drying-pro-temperature" scope="col">
                                  {$t('printers.drying.temperature')} (°C)
                                </th>
                                <th id="drying-pro-duration" scope="col">
                                  {$t('printers.drying.duration')} (h)
                                </th>
                                <th id="drying-ht-temperature" scope="col">
                                  {$t('printers.drying.temperature')} (°C)
                                </th>
                                <th id="drying-ht-duration" scope="col">
                                  {$t('printers.drying.duration')} (h)
                                </th>
                              </tr>
                            </thead>
                            <tbody>
                              {#snippet dryingEditor()}
                                {@const defaults: Record<string, { n3f: number; n3s: number; n3f_hours: number; n3s_hours: number }> = {
                          PLA: { n3f: 45, n3s: 45, n3f_hours: 12, n3s_hours: 12 },
                          PETG: { n3f: 65, n3s: 65, n3f_hours: 12, n3s_hours: 12 },
                          TPU: { n3f: 65, n3s: 75, n3f_hours: 12, n3s_hours: 18 },
                          ABS: { n3f: 65, n3s: 80, n3f_hours: 12, n3s_hours: 8 },
                          ASA: { n3f: 65, n3s: 80, n3f_hours: 12, n3s_hours: 8 },
                          PA: { n3f: 65, n3s: 85, n3f_hours: 12, n3s_hours: 12 },
                          PC: { n3f: 65, n3s: 80, n3f_hours: 12, n3s_hours: 8 },
                          PVA: { n3f: 65, n3s: 85, n3f_hours: 12, n3s_hours: 18 },
                        }}
                                {@const presets = (() => {
                                  let presets = { ...defaults };
                                  try {
                                    if (draft.drying_presets) {
                                      const parsed = JSON.parse(draft.drying_presets);
                                      if (typeof parsed === 'object' && parsed !== null) {
                                        presets = { ...defaults, ...parsed };
                                      }
                                    }
                                  } catch {
                                    /* use defaults */
                                  }
                                  return presets;
                                })()}
                                {@const updatePreset = (fil: string, key: string, value: number) => {
                                  const updated = { ...presets, [fil]: { ...presets[fil], [key]: value } };
                                  updateSetting('drying_presets', JSON.stringify(updated));
                                }}
                                {#each Object.entries(presets) as [fil, preset]}
                                  {@const filamentHeaderId = `drying-filament-${encodeURIComponent(fil)}`}
                                  <tr class="border-b border-bambu-dark-tertiary/50">
                                    <th
                                      id={filamentHeaderId}
                                      scope="row"
                                      class="py-1.5 pr-2 text-left text-white font-medium"
                                    >
                                      {fil}
                                    </th>
                                    <td class="py-1 px-1">
                                      <div class="flex items-center justify-end gap-1">
                                        <input
                                          type="number"
                                          min={30}
                                          max={65}
                                          value={preset.n3f}
                                          aria-labelledby={`${filamentHeaderId} drying-ams-2-pro drying-pro-temperature`}
                                          oninput={(e) =>
                                            updatePreset(
                                              fil,
                                              'n3f',
                                              Math.max(1, parseInt(e.currentTarget.value) || 0),
                                            )}
                                          class="w-14 px-1.5 py-1 bg-bambu-dark border border-bambu-dark-tertiary rounded text-white text-center text-xs focus:border-amber-500/50 focus:outline-none [appearance:textfield] [&::-webkit-outer-spin-button]:appearance-none [&::-webkit-inner-spin-button]:appearance-none"
                                        />
                                        <span class="text-bambu-gray">°C</span>
                                      </div>
                                    </td>
                                    <td class="py-1 px-1">
                                      <div class="flex items-center gap-1">
                                        <input
                                          type="number"
                                          min={1}
                                          max={24}
                                          value={preset.n3f_hours}
                                          aria-labelledby={`${filamentHeaderId} drying-ams-2-pro drying-pro-duration`}
                                          oninput={(e) =>
                                            updatePreset(
                                              fil,
                                              'n3f_hours',
                                              Math.max(1, parseInt(e.currentTarget.value) || 0),
                                            )}
                                          class="w-14 px-1.5 py-1 bg-bambu-dark border border-bambu-dark-tertiary rounded text-white text-center text-xs focus:border-amber-500/50 focus:outline-none [appearance:textfield] [&::-webkit-outer-spin-button]:appearance-none [&::-webkit-inner-spin-button]:appearance-none"
                                        />
                                        <span class="text-bambu-gray">h</span>
                                      </div>
                                    </td>
                                    <td class="py-1 px-1">
                                      <div class="flex items-center justify-end gap-1">
                                        <input
                                          type="number"
                                          min={30}
                                          max={85}
                                          value={preset.n3s}
                                          aria-labelledby={`${filamentHeaderId} drying-ams-ht drying-ht-temperature`}
                                          oninput={(e) =>
                                            updatePreset(
                                              fil,
                                              'n3s',
                                              Math.max(1, parseInt(e.currentTarget.value) || 0),
                                            )}
                                          class="w-14 px-1.5 py-1 bg-bambu-dark border border-bambu-dark-tertiary rounded text-white text-center text-xs focus:border-amber-500/50 focus:outline-none [appearance:textfield] [&::-webkit-outer-spin-button]:appearance-none [&::-webkit-inner-spin-button]:appearance-none"
                                        />
                                        <span class="text-bambu-gray">°C</span>
                                      </div>
                                    </td>
                                    <td class="py-1 px-1">
                                      <div class="flex items-center gap-1">
                                        <input
                                          type="number"
                                          min={1}
                                          max={24}
                                          value={preset.n3s_hours}
                                          aria-labelledby={`${filamentHeaderId} drying-ams-ht drying-ht-duration`}
                                          oninput={(e) =>
                                            updatePreset(
                                              fil,
                                              'n3s_hours',
                                              Math.max(1, parseInt(e.currentTarget.value) || 0),
                                            )}
                                          class="w-14 px-1.5 py-1 bg-bambu-dark border border-bambu-dark-tertiary rounded text-white text-center text-xs focus:border-amber-500/50 focus:outline-none [appearance:textfield] [&::-webkit-outer-spin-button]:appearance-none [&::-webkit-inner-spin-button]:appearance-none"
                                        />
                                        <span class="text-bambu-gray">h</span>
                                      </div>
                                    </td>
                                  </tr>
                                {/each}
                              {/snippet}
                              {@render dryingEditor()}
                            </tbody>
                          </table>
                        </div>
                      </div>
                      <!-- Per-Filament Humidity Thresholds (#1605) -->
                      <div class="space-y-2">
                        <p class="text-sm text-white font-medium">{$t('settings.humidityThresholds')}</p>
                        <p class="text-xs text-bambu-gray">{$t('settings.humidityThresholdsDescription')}</p>
                        <div class="overflow-x-auto">
                          <table class="w-full text-xs">
                            <thead>
                              <tr class="text-bambu-gray border-b border-bambu-dark-tertiary">
                                <th class="text-left py-1.5" scope="col">{$t('settings.dryingFilament')}</th>
                                <th id="humidity-threshold-column" class="text-right py-1.5 pr-2" scope="col">
                                  {$t('settings.humidityThresholdCol')}
                                </th>
                              </tr>
                            </thead>
                            <tbody>
                              {#snippet humidityEditor()}
                                {@const defaultFair = draft.ams_humidity_fair ?? 60}
                                {@const filamentTypes = [
                                  'PLA',
                                  'PETG',
                                  'TPU',
                                  'ABS',
                                  'ASA',
                                  'PA',
                                  'PC',
                                  'PVA',
                                ]}
                                {@const thresholds = (() => {
                                  let thresholds: Record<string, number> = {};
                                  try {
                                    if (draft.ams_humidity_thresholds) {
                                      const parsed = JSON.parse(draft.ams_humidity_thresholds);
                                      if (typeof parsed === 'object' && parsed !== null) {
                                        thresholds = parsed;
                                      }
                                    }
                                  } catch {
                                    /* invalid → empty */
                                  }
                                  return thresholds;
                                })()}
                                {@const rows: Array<{ key: string; label: string; value: number; isDefault: boolean }> = [
                          {
                            key: 'default',
                            label: $t('settings.humidityThresholdDefault'),
                            value: Number(thresholds.default ?? defaultFair),
                            isDefault: true,
                          },
                          ...filamentTypes.map((fil) => ({
                            key: fil,
                            label: fil,
                            value: Number(thresholds[fil] ?? thresholds.default ?? defaultFair),
                            isDefault: false,
                          })),
                        ]}
                                {@const commitThreshold = (key: string, raw: string) => {
                                  // Empty / blank → drop the override, falling back to
                                  // the default (or to ams_humidity_fair for the
                                  // default row itself).
                                  if (raw.trim() === '') {
                                    const next = { ...thresholds };
                                    delete next[key];
                                    updateSetting('ams_humidity_thresholds', JSON.stringify(next));
                                    return;
                                  }
                                  const parsed = parseInt(raw, 10);
                                  if (Number.isNaN(parsed)) {
                                    return;
                                  }
                                  const clamped = Math.max(5, Math.min(95, parsed));
                                  const next = { ...thresholds, [key]: clamped };
                                  updateSetting('ams_humidity_thresholds', JSON.stringify(next));
                                }}
                                {#each rows as row}
                                  {@const draft = humidityDrafts[row.key]}
                                  {@const displayValue = draft !== undefined ? draft : String(row.value)}
                                  <tr class="border-b border-bambu-dark-tertiary/50">
                                    <th
                                      id={`humidity-filament-${row.key}`}
                                      scope="row"
                                      class={`py-1.5 pr-2 text-left font-medium ${row.isDefault ? 'text-bambu-gray italic' : 'text-white'}`}
                                    >
                                      {row.label}
                                    </th>
                                    <td class="py-1 pr-2">
                                      <div class="flex items-center justify-end gap-1">
                                        <input
                                          type="number"
                                          min={5}
                                          max={95}
                                          value={displayValue}
                                          aria-labelledby={`humidity-filament-${row.key} humidity-threshold-column`}
                                          oninput={(e) =>
                                            (humidityDrafts = {
                                              ...humidityDrafts,
                                              [row.key]: e.currentTarget.value,
                                            })}
                                          onblur={(e) => {
                                            commitThreshold(row.key, e.currentTarget.value);
                                            humidityDrafts = (() => {
                                              const next = { ...humidityDrafts };
                                              delete next[row.key];
                                              return next;
                                            })();
                                          }}
                                          onkeydown={(e) => {
                                            if (e.key === 'Enter') {
                                              (e.currentTarget as HTMLInputElement).blur();
                                            }
                                          }}
                                          class="w-14 px-1.5 py-1 bg-bambu-dark border border-bambu-dark-tertiary rounded text-white text-center text-xs focus:border-amber-500/50 focus:outline-none [appearance:textfield] [&::-webkit-outer-spin-button]:appearance-none [&::-webkit-inner-spin-button]:appearance-none"
                                        />
                                        <span class="text-bambu-gray">%</span>
                                      </div>
                                    </td>
                                  </tr>
                                {/each}
                              {/snippet}
                              {@render humidityEditor()}
                            </tbody>
                          </table>
                        </div>
                      </div>
                    </CardContent>
                  </Card>
                </div>
              </div>{/if}
          </div>{/if}

        {#if activeTab === 'filament' && localSettings}
          <div class="flex flex-col lg:flex-row gap-4 lg:gap-6">
            <!-- Left Column (1/3) - Mode Selector + AMS Thresholds -->
            <div class="lg:w-1/3 space-y-3">
              <SpoolmanSettings />

              <Card id="card-filamentchecks">
                <CardHeader>
                  <h2 class="text-lg font-semibold text-white">{$t('settings.filamentChecks')}</h2>
                </CardHeader>
                <CardContent className="space-y-3">
                  <div class="flex items-center justify-between">
                    <div>
                      <p class="text-white">{$t('settings.disableFilamentWarnings')}</p>
                      <p class="text-sm text-bambu-gray">
                        {$t('settings.disableFilamentWarningsDesc')}
                      </p>
                    </div>
                    <label class="relative inline-flex items-center cursor-pointer">
                      <input
                        type="checkbox"
                        checked={draft.disable_filament_warnings}
                        onchange={(e) =>
                          updateSetting(
                            'disable_filament_warnings',
                            e.currentTarget.checked,
                            e.currentTarget,
                          )}
                        class="sr-only peer"
                      />
                      <div
                        class="w-11 h-6 bg-bambu-dark-tertiary peer-focus:outline-none rounded-full peer peer-checked:after:translate-x-full peer-checked:after:border-white after:content-[''] after:absolute after:top-[2px] after:left-[2px] after:bg-white after:rounded-full after:h-5 after:w-5 after:transition-all peer-checked:bg-bambu-green"
                      ></div>
                    </label>
                  </div>
                  <div class="flex items-center justify-between">
                    <div>
                      <p class="text-white">{$t('settings.preferLowestFilament')}</p>
                      <p class="text-sm text-bambu-gray">
                        {$t('settings.preferLowestFilamentDesc')}
                      </p>
                      <p class="text-xs text-bambu-gray/70 mt-1">
                        {$t('settings.preferLowestFilamentBackupNote')}
                      </p>
                    </div>
                    <label class="relative inline-flex items-center cursor-pointer">
                      <input
                        type="checkbox"
                        checked={draft.prefer_lowest_filament}
                        onchange={(e) =>
                          updateSetting('prefer_lowest_filament', e.currentTarget.checked, e.currentTarget)}
                        class="sr-only peer"
                      />
                      <div
                        class="w-11 h-6 bg-bambu-dark-tertiary peer-focus:outline-none rounded-full peer peer-checked:after:translate-x-full peer-checked:after:border-white after:content-[''] after:absolute after:top-[2px] after:left-[2px] after:bg-white after:rounded-full after:h-5 after:w-5 after:transition-all peer-checked:bg-bambu-green"
                      ></div>
                    </label>
                  </div>
                </CardContent>
              </Card>

              <!-- Per-Printer Mapping Default -->
              <Card id="card-printmodal">
                <CardHeader>
                  <h2 class="text-lg font-semibold text-white">{$t('settings.printModal')}</h2>
                </CardHeader>
                <CardContent className="space-y-3">
                  <div class="flex items-center justify-between">
                    <div>
                      <p class="text-white">{$t('settings.expandCustomMapping')}</p>
                      <p class="text-sm text-bambu-gray">
                        {$t('settings.expandCustomMappingDescription')}
                      </p>
                    </div>
                    <label class="relative inline-flex items-center cursor-pointer">
                      <input
                        type="checkbox"
                        checked={draft.per_printer_mapping_expanded ?? false}
                        onchange={(e) =>
                          updateSetting(
                            'per_printer_mapping_expanded',
                            e.currentTarget.checked,
                            e.currentTarget,
                          )}
                        class="sr-only peer"
                      />
                      <div
                        class="w-11 h-6 bg-bambu-dark-tertiary peer-focus:outline-none rounded-full peer peer-checked:after:translate-x-full peer-checked:after:border-white after:content-[''] after:absolute after:top-[2px] after:left-[2px] after:bg-white after:rounded-full after:h-5 after:w-5 after:transition-all peer-checked:bg-bambu-green"
                      ></div>
                    </label>
                  </div>
                </CardContent>
              </Card>

              <Card id="card-amsthresholds">
                <CardHeader>
                  <h2 class="text-lg font-semibold text-white">{$t('settings.amsDisplayThresholds')}</h2>
                </CardHeader>
                <CardContent className="space-y-3">
                  <p class="text-sm text-bambu-gray">
                    {$t('settings.amsThresholdsDescription')}
                  </p>

                  <!-- Humidity Thresholds -->
                  <div class="space-y-3">
                    <div class="flex items-center gap-2 text-white">
                      <Droplets class="w-4 h-4 text-blue-600 dark:text-blue-400" />
                      <span class="font-medium">{$t('settings.humidity')}</span>
                    </div>
                    <div class="grid grid-cols-2 gap-3">
                      <div>
                        <label for="settings-good-green" class="block text-sm text-bambu-gray mb-1">
                          {$t('settings.goodGreen')} ≤
                        </label>
                        <div class="flex items-center gap-2">
                          <input
                            id="settings-good-green"
                            type="number"
                            min="0"
                            max="100"
                            value={draft.ams_humidity_good ?? 40}
                            oninput={(e) =>
                              updateSetting(
                                'ams_humidity_good',
                                parseInt(e.currentTarget.value) || 40,
                                e.currentTarget,
                              )}
                            class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none"
                          />
                          <span class="text-bambu-gray">%</span>
                        </div>
                      </div>
                      <div>
                        <label for="settings-fair-orange" class="block text-sm text-bambu-gray mb-1">
                          {$t('settings.fairOrange')} ≤
                        </label>
                        <div class="flex items-center gap-2">
                          <input
                            id="settings-fair-orange"
                            type="number"
                            min="0"
                            max="100"
                            value={draft.ams_humidity_fair ?? 60}
                            oninput={(e) =>
                              updateSetting(
                                'ams_humidity_fair',
                                parseInt(e.currentTarget.value) || 60,
                                e.currentTarget,
                              )}
                            class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none"
                          />
                          <span class="text-bambu-gray">%</span>
                        </div>
                      </div>
                    </div>
                    <p class="text-xs text-bambu-gray">
                      {$t('settings.aboveFairBad')}
                    </p>
                    <p class="text-xs text-amber-700/80 dark:text-amber-400/70">
                      {$t('settings.fairAlsoDryingThreshold')}
                    </p>
                  </div>

                  <!-- Temperature Thresholds -->
                  <div class="space-y-3 pt-2 border-t border-bambu-dark-tertiary">
                    <div class="flex items-center gap-2 text-white">
                      <Thermometer class="w-4 h-4 text-orange-600 dark:text-orange-400" />
                      <span class="font-medium">{$t('settings.temperature')}</span>
                    </div>
                    <div class="grid grid-cols-2 gap-3">
                      <div>
                        <label for="settings-good-blue" class="block text-sm text-bambu-gray mb-1">
                          {$t('settings.goodBlue')} ≤
                        </label>
                        <div class="flex items-center gap-2">
                          <input
                            id="settings-good-blue"
                            type="number"
                            step="0.5"
                            min="0"
                            max="60"
                            value={draft.ams_temp_good ?? 28}
                            oninput={(e) =>
                              updateSetting(
                                'ams_temp_good',
                                parseFloat(e.currentTarget.value) || 28,
                                e.currentTarget,
                              )}
                            class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none"
                          />
                          <span class="text-bambu-gray">°C</span>
                        </div>
                      </div>
                      <div>
                        <label for="settings-fair-orange-second" class="block text-sm text-bambu-gray mb-1">
                          {$t('settings.fairOrange')} ≤
                        </label>
                        <div class="flex items-center gap-2">
                          <input
                            id="settings-fair-orange-second"
                            type="number"
                            step="0.5"
                            min="0"
                            max="60"
                            value={draft.ams_temp_fair ?? 35}
                            oninput={(e) =>
                              updateSetting(
                                'ams_temp_fair',
                                parseFloat(e.currentTarget.value) || 35,
                                e.currentTarget,
                              )}
                            class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none"
                          />
                          <span class="text-bambu-gray">°C</span>
                        </div>
                      </div>
                    </div>
                    <p class="text-xs text-bambu-gray">
                      {$t('settings.aboveFairHot')}
                    </p>
                  </div>

                  <!-- History Retention -->
                  <div class="space-y-3 pt-4 border-t border-bambu-dark-tertiary">
                    <div class="flex items-center gap-2 text-white">
                      <Database class="w-4 h-4 text-purple-600 dark:text-purple-400" />
                      <span class="font-medium">{$t('settings.historyRetention')}</span>
                    </div>
                    <div>
                      <label for="settings-keep-sensor-history" class="block text-sm text-bambu-gray mb-1">
                        {$t('settings.keepSensorHistory')}
                      </label>
                      <div class="flex items-center gap-2">
                        <input
                          id="settings-keep-sensor-history"
                          type="number"
                          min="1"
                          max="365"
                          value={draft.ams_history_retention_days ?? 30}
                          oninput={(e) =>
                            updateSetting(
                              'ams_history_retention_days',
                              parseInt(e.currentTarget.value) || 30,
                              e.currentTarget,
                            )}
                          class="w-24 px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none"
                        />
                        <span class="text-bambu-gray">{$t('common.days')}</span>
                      </div>
                    </div>
                    <p class="text-xs text-bambu-gray">
                      {$t('settings.historyRetentionDescription')}
                    </p>
                  </div>
                </CardContent>
              </Card>
            </div>

            <!-- Right Column (2/3) - Spool Catalog + Color Catalog -->
            <div class="lg:w-2/3 space-y-3">
              <SpoolCatalogSettings />
              <ColorCatalogSettings />
            </div>
          </div>
        {/if}

        <!-- Delete API Key Confirmation -->
        {#if showDeleteAPIKeyConfirm !== null}<ConfirmModal
            title={$t('settings.deleteApiKeyTitle')}
            message={$t('settings.deleteApiKeyMessage')}
            confirmText={$t('settings.deleteKey')}
            variant="danger"
            onConfirm={() => {
              if (showDeleteAPIKeyConfirm !== null) deleteAPIKeyMutation.mutate(showDeleteAPIKeyConfirm);
              showDeleteAPIKeyConfirm = null;
            }}
            onCancel={() => (showDeleteAPIKeyConfirm = null)}
          />{/if}

        <!-- Smart Plug Modal -->
        {#if showPlugModal}<AddSmartPlugModal
            plug={editingPlug}
            onClose={() => {
              showPlugModal = false;
              editingPlug = null;
            }}
          />{/if}

        <!-- Notification Modal -->
        {#if showNotificationModal}<AddNotificationModal
            provider={editingProvider}
            onClose={() => {
              showNotificationModal = false;
              editingProvider = null;
            }}
          />{/if}

        <!-- Template Editor Modal -->
        {#if editingTemplate}<NotificationTemplateEditor
            template={editingTemplate}
            onClose={() => (editingTemplate = null)}
          />{/if}

        <!-- Notification Log Viewer -->
        {#if showLogViewer}<NotificationLogViewer onClose={() => (showLogViewer = false)} />{/if}

        <!-- Confirm Modal: Clear Notification Logs -->
        {#if showClearLogsConfirm}<ConfirmModal
            title={$t('settings.clearNotificationLogs')}
            message={$t('settings.clearLogsMessage')}
            confirmText={$t('settings.clearLogs')}
            variant="warning"
            onConfirm={async () => {
              showClearLogsConfirm = false;
              try {
                const result = await api.clearNotificationLogs(30);
                showToast(result.message, 'success');
              } catch {
                showToast($t('settings.toast.clearLogsFailed'), 'error');
              }
            }}
            onCancel={() => (showClearLogsConfirm = false)}
          />{/if}

        <!-- Confirm Modal: Clear Local Storage -->
        {#if showClearStorageConfirm}<ConfirmModal
            title={$t('settings.resetUiPreferences')}
            message={$t('settings.resetUiPreferencesMessage')}
            confirmText={$t('settings.resetPreferences')}
            variant="default"
            onConfirm={() => {
              showClearStorageConfirm = false;
              localStorage.clear();
              showToast($t('settings.toast.uiPreferencesReset'), 'success');
              setTimeout(() => window.location.reload(), 1000);
            }}
            onCancel={() => (showClearStorageConfirm = false)}
          />{/if}

        <!-- Confirm Modal: Bulk Plug Action -->
        {#if showBulkPlugConfirm}<ConfirmModal
            title={`Turn All Plugs ${showBulkPlugConfirm === 'on' ? 'On' : 'Off'}`}
            message={`This will turn ${showBulkPlugConfirm === 'on' ? 'ON' : 'OFF'} all ${smartPlugs?.filter((p) => p.enabled).length || 0} enabled smart plugs. ${showBulkPlugConfirm === 'off' ? 'Any running printers may be affected!' : ''}`}
            confirmText={`Turn All ${showBulkPlugConfirm === 'on' ? 'On' : 'Off'}`}
            variant={showBulkPlugConfirm === 'off' ? 'danger' : 'warning'}
            onConfirm={() => {
              const action = showBulkPlugConfirm;
              showBulkPlugConfirm = null;
              if (action) bulkPlugActionMutation.mutate(action);
            }}
            onCancel={() => (showBulkPlugConfirm = null)}
          />{/if}

        <!-- Release Notes Modal -->
        {#if showReleaseNotes && updateCheck?.release_notes}<div
            role="presentation"
            class="fixed inset-0 bg-black/50 flex items-center justify-center z-50 p-4"
            onclick={() => (showReleaseNotes = false)}
          >
            <Card
              className="w-full max-w-2xl max-h-[80vh] flex flex-col"
              onclick={(e: MouseEvent) => e.stopPropagation()}
            >
              <CardHeader className="flex flex-row items-center justify-between shrink-0">
                <div>
                  <h2 class="text-lg font-semibold text-white">
                    Release Notes - v{updateCheck.latest_version}
                  </h2>
                  {#if updateCheck.release_name && updateCheck.release_name !== updateCheck.latest_version}<p
                      class="text-sm text-bambu-gray"
                    >
                      {updateCheck.release_name}
                    </p>{/if}
                </div>
                <button
                  onclick={() => (showReleaseNotes = false)}
                  class="p-1 rounded hover:bg-bambu-dark-tertiary text-bambu-gray hover:text-white"
                >
                  <X class="w-5 h-5" />
                </button>
              </CardHeader>
              <CardContent className="overflow-y-auto flex-1">
                <pre class="text-sm text-bambu-gray whitespace-pre-wrap font-sans">
                {updateCheck.release_notes}
              </pre>
              </CardContent>
              <div class="p-4 border-t border-bambu-dark-tertiary shrink-0 flex gap-2">
                {#if updateCheck.release_url}<a
                    href={updateCheck.release_url}
                    target="_blank"
                    rel="noopener noreferrer"
                    class="flex-1"
                  >
                    <Button variant="secondary" class="w-full">
                      <ExternalLink class="w-4 h-4" />
                      View on GitHub
                    </Button>
                  </a>{/if}
                <Button onclick={() => (showReleaseNotes = false)} class="flex-1">Close</Button>
              </div>
            </Card>
          </div>{/if}

        <!-- Users Tab -->
        {#if activeTab === 'users'}<div class="space-y-3">
            <!-- Sub-tab Navigation -->
            <div class="flex flex-wrap gap-1 border-b border-bambu-dark-tertiary">
              <button
                onclick={() => (usersSubTab = 'users')}
                class={`px-4 py-2 text-sm font-medium transition-colors border-b-2 -mb-px lg:border-b-0 lg:border-l-2 lg:-ml-px lg:mb-0 lg:justify-start flex items-center gap-2 ${
                  usersSubTab === 'users'
                    ? 'text-bambu-green border-bambu-green'
                    : 'text-bambu-gray hover:text-gray-900 dark:hover:text-white border-transparent'
                }`}
              >
                <Users class="w-4 h-4" />
                {$t('settings.tabs.users')}
              </button>
              <button
                onclick={() => (usersSubTab = 'email')}
                class={`px-4 py-2 text-sm font-medium transition-colors border-b-2 -mb-px lg:border-b-0 lg:border-l-2 lg:-ml-px lg:mb-0 lg:justify-start flex items-center gap-2 ${
                  usersSubTab === 'email'
                    ? 'text-bambu-green border-bambu-green'
                    : 'text-bambu-gray hover:text-gray-900 dark:hover:text-white border-transparent'
                }`}
              >
                <Mail class="w-4 h-4" />
                {$t('settings.tabs.emailAuth') || 'Email Authentication'}
                {#if advancedAuthStatus?.advanced_auth_enabled}<span class="w-2 h-2 rounded-full bg-green-400"
                  ></span>{/if}
              </button>
              <button
                onclick={() => (usersSubTab = 'ldap')}
                class={`px-4 py-2 text-sm font-medium transition-colors border-b-2 -mb-px lg:border-b-0 lg:border-l-2 lg:-ml-px lg:mb-0 lg:justify-start flex items-center gap-2 ${
                  usersSubTab === 'ldap'
                    ? 'text-bambu-green border-bambu-green'
                    : 'text-bambu-gray hover:text-gray-900 dark:hover:text-white border-transparent'
                }`}
              >
                <Shield class="w-4 h-4" />
                {$t('settings.tabs.ldap') || 'LDAP'}
                {#if ldapStatus?.ldap_enabled}<span class="w-2 h-2 rounded-full bg-green-400"></span>{/if}
              </button>
              <button
                onclick={() => (usersSubTab = 'twofa')}
                class={`px-4 py-2 text-sm font-medium transition-colors border-b-2 -mb-px flex items-center gap-2 ${
                  usersSubTab === 'twofa'
                    ? 'text-bambu-green border-bambu-green'
                    : 'text-bambu-gray hover:text-gray-900 dark:hover:text-white border-transparent'
                }`}
              >
                <Shield class="w-4 h-4" />
                {$t('settings.tabs.twoFa')}
                <span
                  class={`w-2 h-2 rounded-full ${
                    twoFAStatus?.totp_enabled || twoFAStatus?.email_otp_enabled
                      ? 'bg-green-400'
                      : 'bg-bambu-gray/40'
                  }`}
                ></span>
              </button>
              {#if isAdmin}<button
                  onclick={() => (usersSubTab = 'oidc')}
                  class={`px-4 py-2 text-sm font-medium transition-colors border-b-2 -mb-px flex items-center gap-2 ${
                    usersSubTab === 'oidc'
                      ? 'text-bambu-green border-bambu-green'
                      : 'text-bambu-gray hover:text-gray-900 dark:hover:text-white border-transparent'
                  }`}
                >
                  <Globe class="w-4 h-4" />
                  {$t('settings.tabs.oidc')}
                  <span
                    class={`w-2 h-2 rounded-full ${
                      oidcProvidersAll.some((p) => p.is_enabled) ? 'bg-green-400' : 'bg-bambu-gray/40'
                    }`}
                  ></span>
                </button>{/if}
              {#if isAdmin}<button
                  onclick={() => (usersSubTab = 'security')}
                  class={`px-4 py-2 text-sm font-medium transition-colors border-b-2 -mb-px flex items-center gap-2 ${
                    usersSubTab === 'security'
                      ? 'text-bambu-green border-bambu-green'
                      : 'text-bambu-gray hover:text-gray-900 dark:hover:text-white border-transparent'
                  }`}
                >
                  <Shield class="w-4 h-4" />
                  {$t('settings.tabs.security')}
                </button>{/if}
            </div>

            <!-- Users Sub-tab -->
            {#if usersSubTab === 'users'}
              <!-- Auth Toggle Header -->
              <Card>
                <CardContent className="py-4">
                  <div class="flex items-center justify-between">
                    <div class="flex items-center gap-3">
                      <div
                        class={`w-10 h-10 rounded-full flex items-center justify-center ${authEnabled ? 'bg-green-500/20' : 'bg-gray-500/20'}`}
                      >
                        {#if authEnabled}<Lock
                            class="w-5 h-5 text-green-600 dark:text-green-400"
                          />{:else}<Unlock class="w-5 h-5 text-gray-400" />{/if}
                      </div>
                      <div>
                        <h3 class="text-white font-medium">{$t('settings.authentication')}</h3>
                        <p class="text-sm text-bambu-gray">
                          {authEnabled
                            ? $t('settings.authEnabledDescription')
                            : $t('settings.authDisabledDescription')}
                        </p>
                      </div>
                    </div>
                    {#if !authEnabled}<Button onclick={() => navigate('/setup')}>
                        <Lock class="w-4 h-4" />
                        {$t('common.enable')}
                      </Button>{:else}{#if user?.is_admin}<Button
                          variant="secondary"
                          onclick={() => (showDisableAuthConfirm = true)}
                        >
                          <Unlock class="w-4 h-4" />
                          {$t('common.disable')}
                        </Button>{/if}{/if}
                  </div>
                </CardContent>
              </Card>

              <!-- Advanced Authentication Notice Box -->
              {#if advancedAuthStatus?.advanced_auth_enabled}<Card
                  className="border-blue-500/30 bg-blue-500/5"
                >
                  <CardContent className="py-4">
                    <div class="flex items-start gap-3">
                      <div
                        class="w-10 h-10 rounded-full flex items-center justify-center bg-blue-500/20 flex-shrink-0"
                      >
                        <Mail class="w-5 h-5 text-blue-600 dark:text-blue-400" />
                      </div>
                      <div>
                        <h3 class="text-white font-medium">{$t('settings.email.advancedAuthEnabled')}</h3>
                        <p class="text-sm text-bambu-gray mt-1">
                          {$t('settings.email.advancedAuthEnabledDesc')}
                        </p>
                      </div>
                    </div>
                  </CardContent>
                </Card>{/if}

              {#if authEnabled}<div class="grid grid-cols-1 xl:grid-cols-2 gap-6">
                  <!-- Left Column: Session Policy + Current User + User List -->
                  <div class="space-y-3">
                    <!-- Session Policy (#1706) — admin-set ceiling for user session lifetime -->
                    <Card id="card-session-policy">
                      <CardHeader>
                        <h3 class="text-lg font-semibold text-white flex items-center gap-2">
                          <Lock class="w-5 h-5 text-bambu-green" />
                          {$t('settings.sessionPolicy.title')}
                        </h3>
                      </CardHeader>
                      <CardContent>
                        <p class="text-sm text-bambu-gray mb-4">
                          {$t('settings.sessionPolicy.description')}
                        </p>
                        <div class="grid grid-cols-2 sm:grid-cols-4 gap-2 mb-4">
                          {#each [{ hours: 24, labelKey: 'settings.sessionPolicy.preset24h' }, { hours: 168, labelKey: 'settings.sessionPolicy.preset7d' }, { hours: 720, labelKey: 'settings.sessionPolicy.preset30d' }] as preset}
                            {@const current = localSettings?.session_max_hours ?? 24}
                            {@const isActive = current === preset.hours}
                            <button
                              type="button"
                              onclick={() => updateSetting('session_max_hours', preset.hours)}
                              disabled={authEnabled && !hasPermission('settings:update')}
                              class={`px-3 py-2 rounded-lg text-sm font-medium transition-colors ${
                                isActive
                                  ? 'bg-bambu-green text-white'
                                  : 'bg-bambu-dark-tertiary text-bambu-gray hover:text-white hover:bg-bambu-dark'
                              } disabled:opacity-50 disabled:cursor-not-allowed`}
                            >
                              {$t(preset.labelKey)}
                            </button>
                          {/each}
                          <div class="flex items-center gap-1">
                            <input
                              type="number"
                              min={1}
                              max={720}
                              value={localSettings?.session_max_hours ?? 24}
                              oninput={(e) => {
                                const raw = parseInt(e.currentTarget.value, 10);
                                if (Number.isNaN(raw)) return;
                                updateSetting('session_max_hours', Math.max(1, Math.min(720, raw)));
                              }}
                              disabled={authEnabled && !hasPermission('settings:update')}
                              aria-label={$t('settings.sessionPolicy.customHoursLabel')}
                              class="w-20 px-2 py-2 bg-bambu-dark-tertiary text-white text-sm rounded-lg border border-bambu-dark-tertiary focus:border-bambu-green focus:outline-none disabled:opacity-50"
                            />
                            <span class="text-sm text-bambu-gray">
                              {$t('settings.sessionPolicy.hoursSuffix')}
                            </span>
                          </div>
                        </div>
                        {#if (localSettings?.session_max_hours ?? 24) > 24}<div
                            class="flex items-start gap-2 p-3 rounded-lg bg-yellow-50 dark:bg-yellow-500/10 border border-yellow-300 dark:border-yellow-500/30"
                          >
                            <AlertTriangle
                              class="w-4 h-4 text-yellow-600 dark:text-yellow-400 flex-shrink-0 mt-0.5"
                            />
                            <p class="text-xs text-yellow-800 dark:text-yellow-200">
                              {$t('settings.sessionPolicy.warning')}
                            </p>
                          </div>{/if}
                      </CardContent>
                    </Card>

                    <!-- Current User Card -->
                    {#if user}<Card>
                        <CardHeader>
                          <div class="flex items-center justify-between">
                            <h3
                              class="text-lg font-semibold text-white flex items-center gap-2"
                              id="card-currentuser"
                            >
                              <Users class="w-5 h-5 text-bambu-green" />
                              {$t('settings.currentUser')}
                            </h3>
                            {#if user.auth_source !== 'ldap'}<Button
                                size="sm"
                                variant="ghost"
                                onclick={() => (showChangePasswordModal = true)}
                              >
                                <Key class="w-4 h-4" />
                                {$t('settings.changePassword')}
                              </Button>{/if}
                          </div>
                        </CardHeader>
                        <CardContent>
                          <div class="flex items-center justify-between">
                            <div>
                              <p class="text-white font-medium text-lg">{user.username}</p>
                              <div class="flex flex-wrap gap-1 mt-2">
                                {#if user.is_admin}<span
                                    class="px-2 py-0.5 rounded-full text-xs font-medium bg-purple-100 dark:bg-purple-500/20 text-purple-700 dark:text-purple-300"
                                  >
                                    {$t('settings.admin')}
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
                              </div>
                            </div>
                          </div>
                        </CardContent>
                      </Card>{/if}

                    <!-- User List -->
                    <Card>
                      <CardHeader>
                        <div class="flex items-center justify-between">
                          <h3
                            class="text-lg font-semibold text-white flex items-center gap-2"
                            id="card-users"
                          >
                            <Users class="w-5 h-5 text-bambu-green" />
                            {$t('settings.users')}
                          </h3>
                          {#if hasPermission('users:create')}<Button
                              size="sm"
                              onclick={() => {
                                showCreateUserModal = true;
                                userFormData = {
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
                              {$t('settings.addUser')}
                            </Button>{/if}
                        </div>
                      </CardHeader>
                      <CardContent>
                        {#if usersLoading}<div class="flex items-center justify-center py-8">
                            <Loader2 class="w-6 h-6 text-bambu-green animate-spin" />
                          </div>{:else}{#if usersData.length === 0}<p
                              class="text-center text-bambu-gray py-8"
                            >
                              {$t('settings.noUsersFound')}
                            </p>{:else}<div class="divide-y divide-bambu-dark-tertiary">
                              {#each usersData as userItem (userItem.id)}
                                <div class="py-3 flex items-center justify-between">
                                  <div class="flex-1 min-w-0">
                                    <p class="text-white font-medium truncate">{userItem.username}</p>
                                    <div class="flex flex-wrap gap-1 mt-1">
                                      {#if userItem.auth_source === 'ldap'}<span
                                          class="px-2 py-0.5 rounded-full text-xs font-medium bg-cyan-100 dark:bg-cyan-500/20 text-cyan-700 dark:text-cyan-300"
                                        >
                                          LDAP
                                        </span>{/if}
                                      {#if userItem.is_admin}<span
                                          class="px-2 py-0.5 rounded-full text-xs font-medium bg-purple-100 dark:bg-purple-500/20 text-purple-700 dark:text-purple-300"
                                        >
                                          {$t('settings.admin')}
                                        </span>{/if}
                                      {#each userItem.groups ?? [] as group (group.id)}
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
                                    </div>
                                  </div>
                                  <div class="flex items-center gap-1 ml-4">
                                    {#if hasPermission('users:update')}<Button
                                        size="sm"
                                        variant="ghost"
                                        aria-label={$t('common.edit') + ' ' + userItem.username}
                                        onclick={() => startEditUser(userItem)}
                                      >
                                        <Edit2 class="w-4 h-4" />
                                      </Button>{/if}
                                    {#if hasPermission('users:delete') && userItem.id !== user?.id}<Button
                                        size="sm"
                                        variant="ghost"
                                        aria-label={$t('common.delete') + ' ' + userItem.username}
                                        onclick={() => handleDeleteUserClick(userItem.id)}
                                      >
                                        <Trash2 class="w-4 h-4" />
                                      </Button>{/if}
                                  </div>
                                </div>
                              {/each}
                            </div>{/if}{/if}
                      </CardContent>
                    </Card>
                  </div>

                  <!-- Right Column: Groups -->
                  <div>
                    <Card>
                      <CardHeader>
                        <div class="flex items-center justify-between">
                          <h3
                            class="text-lg font-semibold text-white flex items-center gap-2"
                            id="card-groups"
                          >
                            <Shield class="w-5 h-5 text-bambu-green" />
                            {$t('settings.groups')}
                          </h3>
                          {#if hasPermission('groups:create')}<Button
                              size="sm"
                              onclick={() => navigate('/groups/new')}
                            >
                              <Plus class="w-4 h-4" />
                              {$t('settings.addGroup')}
                            </Button>{/if}
                        </div>
                      </CardHeader>
                      <CardContent>
                        {#if groupsLoading}<div class="flex items-center justify-center py-8">
                            <Loader2 class="w-6 h-6 text-bambu-green animate-spin" />
                          </div>{:else}{#if groupsData.length === 0}<p
                              class="text-center text-bambu-gray py-8"
                            >
                              {$t('settings.noGroupsFound')}
                            </p>{:else}<div class="divide-y divide-bambu-dark-tertiary">
                              {#each groupsData as group (group.id)}
                                <div class="py-3">
                                  <div class="flex items-center justify-between">
                                    <div class="flex items-center gap-2">
                                      <Shield
                                        class={`w-4 h-4 ${
                                          group.name === 'Administrators'
                                            ? 'text-purple-600 dark:text-purple-400'
                                            : group.name === 'Operators'
                                              ? 'text-blue-600 dark:text-blue-400'
                                              : group.name === 'Viewers'
                                                ? 'text-green-600 dark:text-green-400'
                                                : 'text-bambu-gray'
                                        }`}
                                      />
                                      <span class="text-white font-medium">{group.name}</span>
                                      {#if group.is_system}<span
                                          class="px-2 py-0.5 rounded text-xs bg-yellow-100 dark:bg-yellow-500/20 text-yellow-700 dark:text-yellow-400"
                                        >
                                          {$t('settings.system')}
                                        </span>{/if}
                                    </div>
                                    <div class="flex items-center gap-1">
                                      {#if hasPermission('groups:update')}<Button
                                          size="sm"
                                          variant="ghost"
                                          aria-label={$t('common.edit') + ' ' + group.name}
                                          onclick={() => navigate(`/groups/${group.id}/edit`)}
                                        >
                                          <Edit2 class="w-4 h-4" />
                                        </Button>{/if}
                                      {#if hasPermission('groups:delete') && !group.is_system}<Button
                                          size="sm"
                                          variant="ghost"
                                          aria-label={$t('common.delete') + ' ' + group.name}
                                          onclick={() => (deleteGroupId = group.id)}
                                        >
                                          <Trash2 class="w-4 h-4" />
                                        </Button>{/if}
                                    </div>
                                  </div>
                                  <p class="text-sm text-bambu-gray mt-1 ml-6">
                                    {group.description || $t('settings.noDescription')}
                                  </p>
                                  <div class="flex items-center gap-4 mt-2 ml-6 text-xs text-bambu-gray">
                                    <span>{$t('settings.userCount', { count: group.user_count })}</span>
                                    <span>
                                      {$t('settings.permissionCount', { count: group.permissions.length })}
                                    </span>
                                  </div>
                                </div>
                              {/each}
                            </div>{/if}{/if}
                      </CardContent>
                    </Card>
                  </div>
                </div>{/if}

              <!-- Auth Disabled Info -->
              {#if !authEnabled}<Card>
                  <CardContent className="py-6">
                    <div class="text-center">
                      <Unlock class="w-12 h-12 text-bambu-gray mx-auto mb-4" />
                      <h3 class="text-lg font-medium text-white mb-2">{$t('settings.authDisabledTitle')}</h3>
                      <p class="text-sm text-bambu-gray mb-4 max-w-md mx-auto">
                        {$t('settings.authDisabledMessage')}
                      </p>
                      <ul class="space-y-2 text-sm text-bambu-gray mb-6 text-left max-w-xs mx-auto">
                        <li class="flex items-start gap-2">
                          <CheckCircle class="w-4 h-4 text-bambu-green mt-0.5 flex-shrink-0" />
                          <span>{$t('settings.authDisabledFeature1')}</span>
                        </li>
                        <li class="flex items-start gap-2">
                          <CheckCircle class="w-4 h-4 text-bambu-green mt-0.5 flex-shrink-0" />
                          <span>{$t('settings.authDisabledFeature2')}</span>
                        </li>
                        <li class="flex items-start gap-2">
                          <CheckCircle class="w-4 h-4 text-bambu-green mt-0.5 flex-shrink-0" />
                          <span>{$t('settings.authDisabledFeature3')}</span>
                        </li>
                      </ul>
                      <Button onclick={() => navigate('/setup')}>
                        <Lock class="w-4 h-4" />
                        {$t('settings.enableAuthentication')}
                      </Button>
                    </div>
                  </CardContent>
                </Card>{/if}
            {/if}

            <!-- Email Auth Sub-tab -->
            {#if usersSubTab === 'email'}<div class="max-w-5xl" id="card-smtp">
                <EmailSettings />
              </div>{/if}

            {#if usersSubTab === 'ldap'}<div class="max-w-5xl" id="card-ldap">
                <LDAPSettings />
              </div>{/if}

            {#if usersSubTab === 'twofa'}<div class="max-w-2xl">
                {#if authEnabled && user?.id}
                  <TwoFactorSettings />
                {:else if !authEnabled}
                  <Button variant="secondary" onclick={() => navigate('/setup')}>
                    {$t('settings.enableAuthentication')}
                  </Button>
                {/if}
              </div>{/if}

            {#if usersSubTab === 'oidc' && isAdmin}<div class="max-w-3xl space-y-4">
                <Card>
                  <CardContent className="space-y-3 p-4">
                    <label class="flex items-start gap-3 cursor-pointer">
                      <input
                        type="checkbox"
                        checked={draft.local_login_enabled === false}
                        onchange={(e) =>
                          updateSetting('local_login_enabled', !e.currentTarget.checked, e.currentTarget)}
                        class="mt-1 h-4 w-4 rounded border-bambu-dark-tertiary bg-bambu-dark-secondary text-bambu-green focus:ring-bambu-green/50 cursor-pointer"
                      />
                      <div>
                        <p class="text-sm font-medium text-white">{$t('settings.localLogin.disable')}</p>
                        <p class="text-xs text-bambu-gray mt-0.5">{$t('settings.localLogin.disableHint')}</p>
                      </div>
                    </label>
                  </CardContent>
                </Card>
                <OIDCProviderSettings />
              </div>{/if}

            {#if usersSubTab === 'security' && isAdmin}<div class="max-w-3xl">
                <SecurityStatusCard />
              </div>{/if}
          </div>{/if}

        <!-- Create User Modal -->
        {#if showCreateUserModal && !advancedAuthStatus?.advanced_auth_enabled}<div
            role="presentation"
            class="fixed inset-0 bg-black flex items-center justify-center z-50 p-4"
            onclick={() => {
              showCreateUserModal = false;
              userFormData = {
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
                    <Users class="w-5 h-5 text-bambu-green" />
                    <h2 class="text-lg font-semibold text-white">{$t('settings.createUser')}</h2>
                  </div>
                  <Button
                    variant="ghost"
                    size="sm"
                    onclick={() => {
                      showCreateUserModal = false;
                      userFormData = {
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
                      aria-selected={createUserTab === 'local'}
                      onclick={() => (createUserTab = 'local')}
                      class={`flex-1 px-3 py-2 text-sm rounded-md transition-colors ${
                        createUserTab === 'local'
                          ? 'bg-bambu-green/15 text-bambu-green'
                          : 'text-bambu-gray hover:text-white'
                      }`}
                    >
                      {$t('users.modal.localTab')}
                    </button>
                    <button
                      type="button"
                      role="tab"
                      aria-selected={createUserTab === 'ldap'}
                      onclick={() => (createUserTab = 'ldap')}
                      class={`flex-1 px-3 py-2 text-sm rounded-md transition-colors ${
                        createUserTab === 'ldap'
                          ? 'bg-bambu-green/15 text-bambu-green'
                          : 'text-bambu-gray hover:text-white'
                      }`}
                    >
                      {$t('users.modal.ldapTab')}
                    </button>
                  </div>{/if}

                {#if createUserTab === 'ldap' && ldapStatus?.ldap_enabled}
                  <LdapUserPicker
                    onSuccess={(user) => {
                      showCreateUserModal = false;
                      createUserTab = 'local';
                      userFormData = {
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
                        showCreateUserModal = false;
                        createUserTab = 'local';
                        userFormData = {
                          username: '',
                          password: '',
                          email: '',
                          confirmPassword: '',
                          role: 'user',
                          group_ids: [],
                        };
                      }}
                    >
                      {$t('common.cancel')}
                    </Button>
                  </div>
                {:else}
                  <div class="space-y-3">
                    <div>
                      <label
                        for="settings-create-user-username"
                        class="block text-sm font-medium text-white mb-2"
                      >
                        {$t('settings.username')}
                      </label>
                      <input
                        id="settings-create-user-username"
                        type="text"
                        value={userFormData.username}
                        oninput={(e) => (userFormData = { ...userFormData, username: e.currentTarget.value })}
                        class="w-full px-4 py-3 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg text-white placeholder-bambu-gray focus:outline-none focus:ring-2 focus:ring-bambu-green/50 focus:border-bambu-green transition-colors"
                        placeholder={$t('settings.enterUsername')}
                        autocomplete="username"
                      />
                    </div>
                    <div>
                      <label
                        for="settings-create-user-password"
                        class="block text-sm font-medium text-white mb-2"
                      >
                        {$t('settings.password')}
                      </label>
                      <input
                        id="settings-create-user-password"
                        type="password"
                        value={userFormData.password}
                        oninput={(e) => (userFormData = { ...userFormData, password: e.currentTarget.value })}
                        class="w-full px-4 py-3 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg text-white placeholder-bambu-gray focus:outline-none focus:ring-2 focus:ring-bambu-green/50 focus:border-bambu-green transition-colors"
                        placeholder={$t('settings.enterPassword')}
                        autocomplete="new-password"
                        minlength={8}
                      />
                      <p class="text-bambu-gray text-xs mt-1">{$t('settings.passwordRequirements')}</p>
                    </div>
                    <div>
                      <label
                        for="settings-create-user-confirm-password"
                        class="block text-sm font-medium text-white mb-2"
                      >
                        {$t('settings.confirmPassword')}
                      </label>
                      <input
                        id="settings-create-user-confirm-password"
                        type="password"
                        value={userFormData.confirmPassword}
                        oninput={(e) =>
                          (userFormData = { ...userFormData, confirmPassword: e.currentTarget.value })}
                        class={`w-full px-4 py-3 bg-bambu-dark-secondary border rounded-lg text-white placeholder-bambu-gray focus:outline-none focus:ring-2 focus:ring-bambu-green/50 focus:border-bambu-green transition-colors ${
                          userFormData.confirmPassword &&
                          userFormData.password !== userFormData.confirmPassword
                            ? 'border-red-500'
                            : 'border-bambu-dark-tertiary'
                        }`}
                        placeholder={$t('settings.confirmPasswordPlaceholder')}
                        autocomplete="new-password"
                        minlength={6}
                      />
                      {#if userFormData.confirmPassword && userFormData.password !== userFormData.confirmPassword}<p
                          class="text-red-700 dark:text-red-400 text-xs mt-1"
                        >
                          {$t('settings.passwordsDoNotMatch')}
                        </p>{/if}
                    </div>
                    <div>
                      <span class="block text-sm font-medium text-white mb-2">{$t('settings.groups')}</span>
                      <div
                        class="space-y-2 max-h-40 overflow-y-auto p-2 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg"
                      >
                        {#each groupsData as group (group.id)}
                          <label
                            class="flex items-center gap-3 px-2 py-1.5 rounded hover:bg-bambu-dark-tertiary cursor-pointer"
                          >
                            <input
                              type="checkbox"
                              checked={userFormData.group_ids.includes(group.id)}
                              onchange={() => toggleUserGroup(group.id)}
                              class="w-4 h-4 rounded border-bambu-gray text-bambu-green focus:ring-bambu-green focus:ring-offset-0 bg-bambu-dark"
                            />
                            <span class="text-sm text-white">{group.name}</span>
                            {#if group.is_system}<span class="text-xs text-yellow-700 dark:text-yellow-400">
                                {$t('settings.systemBadge')}
                              </span>{/if}
                          </label>
                        {/each}
                        {#if groupsData.length === 0}<p class="text-sm text-bambu-gray">
                            {$t('settings.noGroupsAvailable')}
                          </p>{/if}
                      </div>
                    </div>
                  </div>
                  <div class="mt-6 flex justify-end gap-3">
                    <Button
                      variant="secondary"
                      onclick={() => {
                        showCreateUserModal = false;
                        userFormData = {
                          username: '',
                          password: '',
                          email: '',
                          confirmPassword: '',
                          role: 'user',
                          group_ids: [],
                        };
                      }}
                    >
                      {$t('common.cancel')}
                    </Button>
                    <Button
                      onclick={handleCreateUser}
                      disabled={createUserMutation.isPending ||
                        !userFormData.username ||
                        !userFormData.password ||
                        userFormData.password !== userFormData.confirmPassword ||
                        checkPasswordComplexity(userFormData.password) !== null}
                    >
                      {#if createUserMutation.isPending}
                        <Loader2 class="w-4 h-4 animate-spin" />
                        {$t('settings.creating')}
                      {:else}
                        <Plus class="w-4 h-4" />
                        {$t('settings.createUser')}
                      {/if}
                    </Button>
                  </div>
                {/if}
              </CardContent>
            </Card>
          </div>{/if}

        <!-- Create User Modal - Advanced Authentication -->
        {#if showCreateUserModal && advancedAuthStatus?.advanced_auth_enabled}<CreateUserAdvancedAuthModal
            formData={userFormData}
            setFormData={(value) => {
              userFormData = value;
            }}
            groups={groupsData}
            onClose={() => {
              showCreateUserModal = false;
              userFormData = {
                username: '',
                password: '',
                email: '',
                confirmPassword: '',
                role: 'user',
                group_ids: [],
              };
            }}
            onCreate={handleCreateUser}
            isCreating={createUserMutation.isPending}
            isCreateButtonDisabled={createUserMutation.isPending ||
              !userFormData.username ||
              !userFormData.email}
            ldapEnabled={ldapStatus?.ldap_enabled}
            onLdapProvisioned={(user) => {
              showCreateUserModal = false;
              userFormData = {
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
        {#if showEditUserModal && editingUserId !== null}<div
            role="presentation"
            class="fixed inset-0 bg-black flex items-center justify-center z-50 p-4"
            onclick={() => {
              showEditUserModal = false;
              editingUserId = null;
              userFormData = {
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
                    <Edit2 class="w-5 h-5 text-bambu-green" />
                    <h2 class="text-lg font-semibold text-white">{$t('settings.editUser')}</h2>
                  </div>
                  <Button
                    variant="ghost"
                    size="sm"
                    onclick={() => {
                      showEditUserModal = false;
                      editingUserId = null;
                      userFormData = {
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
                <div class="space-y-3">
                  <!-- Username Field -->
                  <div>
                    <label
                      for="settings-edit-user-username"
                      class="block text-sm font-medium text-white mb-2"
                    >
                      {$t('settings.username')}
                      {#if advancedAuthStatus?.advanced_auth_enabled}<span
                          class="text-red-700 dark:text-red-400"
                        >
                          *
                        </span>{/if}
                    </label>
                    <input
                      id="settings-edit-user-username"
                      type="text"
                      value={userFormData.username}
                      oninput={(e) => (userFormData = { ...userFormData, username: e.currentTarget.value })}
                      class="w-full px-4 py-3 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg text-white placeholder-bambu-gray focus:outline-none focus:ring-2 focus:ring-bambu-green/50 focus:border-bambu-green transition-colors"
                      placeholder={$t('settings.enterUsername')}
                      autocomplete="username"
                    />
                  </div>

                  <!-- Email Field -->
                  <div>
                    <label for="settings-edit-user-email" class="block text-sm font-medium text-white mb-2">
                      {$t('users.form.email') || 'Email'}
                      {#if advancedAuthStatus?.advanced_auth_enabled}<span
                          class="text-red-700 dark:text-red-400"
                        >
                          *
                        </span>{:else}<span class="text-bambu-gray font-normal">
                          ({$t('users.form.optional') || 'optional'})
                        </span>{/if}
                    </label>
                    <input
                      id="settings-edit-user-email"
                      type="email"
                      value={userFormData.email}
                      oninput={(e) => (userFormData = { ...userFormData, email: e.currentTarget.value })}
                      class="w-full px-4 py-3 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg text-white placeholder-bambu-gray focus:outline-none focus:ring-2 focus:ring-bambu-green/50 focus:border-bambu-green transition-colors"
                      placeholder={$t('users.form.emailPlaceholder') || 'user@example.com'}
                      required={advancedAuthStatus?.advanced_auth_enabled}
                    />
                  </div>

                  <!-- Password Fields - only show when Advanced Auth is disabled -->
                  {#if !advancedAuthStatus?.advanced_auth_enabled}
                    <div>
                      <label
                        for="settings-edit-user-password"
                        class="block text-sm font-medium text-white mb-2"
                      >
                        {$t('users.form.password') || 'Password'}
                        <span class="text-bambu-gray font-normal">
                          ({$t('users.form.leaveBlankToKeep') || 'leave blank to keep current'})
                        </span>
                      </label>
                      <input
                        id="settings-edit-user-password"
                        type="password"
                        value={userFormData.password}
                        oninput={(e) =>
                          (userFormData = {
                            ...userFormData,
                            password: e.currentTarget.value,
                            confirmPassword: '',
                          })}
                        class="w-full px-4 py-3 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg text-white placeholder-bambu-gray focus:outline-none focus:ring-2 focus:ring-bambu-green/50 focus:border-bambu-green transition-colors"
                        placeholder={$t('settings.enterNewPassword')}
                        autocomplete="new-password"
                        minlength={8}
                      />
                      <p class="text-bambu-gray text-xs mt-1">{$t('settings.passwordRequirements')}</p>
                    </div>
                    {#if userFormData.password}<div>
                        <label
                          for="settings-edit-user-confirm-password"
                          class="block text-sm font-medium text-white mb-2"
                        >
                          {$t('settings.confirmPassword')}
                        </label>
                        <input
                          id="settings-edit-user-confirm-password"
                          type="password"
                          value={userFormData.confirmPassword}
                          oninput={(e) =>
                            (userFormData = { ...userFormData, confirmPassword: e.currentTarget.value })}
                          class={`w-full px-4 py-3 bg-bambu-dark-secondary border rounded-lg text-white placeholder-bambu-gray focus:outline-none focus:ring-2 focus:ring-bambu-green/50 focus:border-bambu-green transition-colors ${
                            userFormData.confirmPassword &&
                            userFormData.password !== userFormData.confirmPassword
                              ? 'border-red-500'
                              : 'border-bambu-dark-tertiary'
                          }`}
                          placeholder={$t('settings.confirmNewPassword')}
                          autocomplete="new-password"
                          minlength={6}
                        />
                        {#if userFormData.confirmPassword && userFormData.password !== userFormData.confirmPassword}<p
                            class="text-red-700 dark:text-red-400 text-xs mt-1"
                          >
                            {$t('settings.passwordsDoNotMatch')}
                          </p>{/if}
                      </div>{/if}
                  {/if}

                  <!-- Info box about auto-generated password when Advanced Auth is enabled -->
                  {#if advancedAuthStatus?.advanced_auth_enabled}<div
                      class="bg-bambu-dark-secondary/50 border border-bambu-green/20 rounded-lg p-3 space-y-3"
                    >
                      <p class="text-sm text-bambu-gray">
                        {$t('users.form.passwordManagedByAdvancedAuth') ||
                          'Password is managed by Advanced Authentication. Use "Reset Password" to send a new password to the user via email.'}
                      </p>
                      <Button
                        variant="secondary"
                        size="sm"
                        onclick={() => editingUserId && resetPasswordMutation.mutate(editingUserId)}
                        disabled={resetPasswordMutation.isPending || !userFormData.email}
                        class="w-full"
                      >
                        {#if resetPasswordMutation.isPending}
                          <Loader2 class="w-4 h-4 animate-spin" />
                          {$t('users.form.resettingPassword') || 'Resetting Password...'}
                        {:else}
                          <RotateCcw class="w-4 h-4" />
                          {$t('users.form.resetPassword') || 'Reset Password'}
                        {/if}
                      </Button>
                    </div>{/if}

                  <!-- Groups Field -->
                  <div>
                    <span class="block text-sm font-medium text-white mb-2">
                      {$t('users.form.groups') || 'Groups'}
                    </span>
                    <div
                      class="space-y-2 max-h-40 overflow-y-auto p-2 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg"
                    >
                      {#each groupsData as group (group.id)}
                        <label
                          class="flex items-center gap-3 px-2 py-1.5 rounded hover:bg-bambu-dark-tertiary cursor-pointer"
                        >
                          <input
                            type="checkbox"
                            checked={userFormData.group_ids.includes(group.id)}
                            onchange={() => toggleUserGroup(group.id)}
                            class="w-4 h-4 rounded border-bambu-gray text-bambu-green focus:ring-bambu-green focus:ring-offset-0 bg-bambu-dark"
                          />
                          <span class="text-sm text-white">{group.name}</span>
                          {#if group.is_system}<span class="text-xs text-yellow-700 dark:text-yellow-400">
                              ({$t('users.system') || 'System'})
                            </span>{/if}
                        </label>
                      {/each}
                    </div>
                  </div>
                </div>
                <div class="mt-6 flex justify-end gap-3">
                  <Button
                    variant="secondary"
                    onclick={() => {
                      showEditUserModal = false;
                      editingUserId = null;
                      userFormData = {
                        username: '',
                        password: '',
                        email: '',
                        confirmPassword: '',
                        role: 'user',
                        group_ids: [],
                      };
                    }}
                  >
                    {$t('users.modal.cancel') || 'Cancel'}
                  </Button>
                  <Button
                    onclick={() => editingUserId !== null && handleUpdateUser(editingUserId)}
                    disabled={updateUserMutation.isPending ||
                      !userFormData.username ||
                      (advancedAuthStatus?.advanced_auth_enabled && !userFormData.email) ||
                      Boolean(
                        !advancedAuthStatus?.advanced_auth_enabled &&
                        userFormData.password &&
                        (userFormData.password !== userFormData.confirmPassword ||
                          checkPasswordComplexity(userFormData.password) !== null),
                      )}
                  >
                    {#if updateUserMutation.isPending}
                      <Loader2 class="w-4 h-4 animate-spin" />
                      {$t('users.modal.saving') || 'Saving...'}
                    {:else}
                      <Save class="w-4 h-4" />
                      {$t('users.modal.saveChanges') || 'Save Changes'}
                    {/if}
                  </Button>
                </div>
              </CardContent>
            </Card>
          </div>{/if}

        <!-- Delete User Confirmation Modal -->
        {#if deleteUserId !== null}<div
            role="presentation"
            class="fixed inset-0 bg-black/80 flex items-center justify-center z-50 p-4"
            onclick={() => {
              deleteUserId = null;
              deleteUserItemCounts = null;
            }}
          >
            <Card className="w-full max-w-md" onclick={(e: MouseEvent) => e.stopPropagation()}>
              <CardHeader>
                <div class="flex items-center gap-2 text-red-700 dark:text-red-400">
                  <Trash2 class="w-5 h-5" />
                  <h3 class="text-lg font-semibold">{$t('settings.deleteUserTitle')}</h3>
                </div>
              </CardHeader>
              <CardContent className="space-y-3">
                {#if deleteUserLoading}<div class="flex items-center justify-center py-4">
                    <div
                      class="animate-spin rounded-full h-6 w-6 border-2 border-bambu-green border-t-transparent"
                    ></div>
                  </div>{:else}{#if deleteUserItemCounts && deleteUserItemCounts.archives + deleteUserItemCounts.queue_items + deleteUserItemCounts.library_files > 0}
                    <p class="text-white">{$t('settings.userHasCreated')}</p>
                    <ul class="list-disc list-inside text-bambu-gray space-y-1">
                      {#if deleteUserItemCounts.archives > 0}<li>
                          {deleteUserItemCounts.archives} archive{deleteUserItemCounts.archives !== 1
                            ? 's'
                            : ''}
                        </li>{/if}
                      {#if deleteUserItemCounts.queue_items > 0}<li>
                          {deleteUserItemCounts.queue_items} queue item{deleteUserItemCounts.queue_items !== 1
                            ? 's'
                            : ''}
                        </li>{/if}
                      {#if deleteUserItemCounts.library_files > 0}<li>
                          {deleteUserItemCounts.library_files} library file{deleteUserItemCounts.library_files !==
                          1
                            ? 's'
                            : ''}
                        </li>{/if}
                    </ul>
                    <p class="text-bambu-gray text-sm">{$t('settings.userItemsQuestion')}</p>
                    <div class="flex flex-col gap-2">
                      <Button
                        variant="danger"
                        onclick={() =>
                          deleteUserId !== null &&
                          deleteUserMutation.mutate({ id: deleteUserId, deleteItems: true })}
                        disabled={deleteUserMutation.isPending}
                        class="justify-center"
                      >
                        {$t('settings.deleteUserAndItems')}
                      </Button>
                      <Button
                        variant="secondary"
                        onclick={() =>
                          deleteUserId !== null &&
                          deleteUserMutation.mutate({ id: deleteUserId, deleteItems: false })}
                        disabled={deleteUserMutation.isPending}
                        class="justify-center"
                      >
                        {$t('settings.deleteUserKeepItems')}
                      </Button>
                      <Button
                        variant="ghost"
                        onclick={() => {
                          deleteUserId = null;
                          deleteUserItemCounts = null;
                        }}
                        disabled={deleteUserMutation.isPending}
                        class="justify-center"
                      >
                        {$t('common.cancel')}
                      </Button>
                    </div>
                  {:else}
                    <p class="text-white">{$t('settings.deleteUserConfirm')}</p>
                    <p class="text-bambu-gray text-sm">{$t('settings.actionCannotBeUndone')}</p>
                    <div class="flex gap-2 justify-end">
                      <Button
                        variant="ghost"
                        onclick={() => {
                          deleteUserId = null;
                          deleteUserItemCounts = null;
                        }}
                        disabled={deleteUserMutation.isPending}
                      >
                        {$t('common.cancel')}
                      </Button>
                      <Button
                        variant="danger"
                        onclick={() =>
                          deleteUserId !== null &&
                          deleteUserMutation.mutate({ id: deleteUserId, deleteItems: false })}
                        disabled={deleteUserMutation.isPending}
                      >
                        {$t('settings.deleteUserTitle')}
                      </Button>
                    </div>
                  {/if}{/if}
              </CardContent>
            </Card>
          </div>{/if}

        <!-- Delete Group Confirmation Modal -->
        {#if deleteGroupId !== null}<ConfirmModal
            title={$t('settings.deleteGroupTitle')}
            message={$t('settings.deleteGroupMessage')}
            confirmText={$t('settings.deleteGroup')}
            variant="danger"
            onConfirm={() => {
              if (deleteGroupId !== null) deleteGroupMutation.mutate(deleteGroupId);
              deleteGroupId = null;
            }}
            onCancel={() => (deleteGroupId = null)}
          />{/if}

        <!-- Backup Tab -->
        {#if activeTab === 'failure-detection'}<div id="card-failure-detection">
            <FailureDetectionSettings />
          </div>{/if}

        {#if activeTab === 'backup'}<div id="card-backup">
            <div
              class="mb-4 p-3 bg-amber-50 dark:bg-amber-500/10 border border-amber-300 dark:border-amber-500/30 rounded-lg flex items-start gap-2"
            >
              <Shield class="text-amber-600 dark:text-amber-400 flex-shrink-0 mt-0.5" size={16} />
              <p class="text-sm text-amber-700 dark:text-amber-400">{$t('backup.includesEncryptionKey')}</p>
            </div>
            <GitHubBackupSettings />
          </div>{/if}

        <!-- Disable Authentication Confirmation Modal -->
        {#if showDisableAuthConfirm}<ConfirmModal
            title={$t('settings.disableAuthenticationTitle')}
            message={$t('settings.disableAuthenticationMessage')}
            confirmText={$t('settings.disableAuthentication')}
            variant="danger"
            onConfirm={async () => {
              try {
                await api.disableAuth();
                showToast($t('settings.toast.authDisabled'), 'success');
                await refreshAuth();
                showDisableAuthConfirm = false;
                // Refresh the page to ensure all protected routes are accessible
                window.location.href = '/';
              } catch (error: unknown) {
                const message =
                  error instanceof Error ? error.message : $t('settings.toast.authDisableFailed');
                showToast(message, 'error');
              }
            }}
            onCancel={() => (showDisableAuthConfirm = false)}
          />{/if}

        <!-- Change Password Modal -->
        {#if showChangePasswordModal}<div
            role="presentation"
            class="fixed inset-0 bg-black/70 flex items-center justify-center z-50 p-4"
            onclick={() => {
              showChangePasswordModal = false;
              changePasswordData = { currentPassword: '', newPassword: '', confirmPassword: '' };
            }}
          >
            <Card className="w-full max-w-md" onclick={(e: MouseEvent) => e.stopPropagation()}>
              <CardHeader>
                <div class="flex items-center justify-between">
                  <div class="flex items-center gap-2">
                    <Key class="w-5 h-5 text-bambu-green" />
                    <h2 class="text-lg font-semibold text-white">{$t('settings.changePassword')}</h2>
                  </div>
                  <Button
                    variant="ghost"
                    size="sm"
                    onclick={() => {
                      showChangePasswordModal = false;
                      changePasswordData = { currentPassword: '', newPassword: '', confirmPassword: '' };
                    }}
                  >
                    <X class="w-5 h-5" />
                  </Button>
                </div>
              </CardHeader>
              <CardContent>
                <div class="space-y-3">
                  <div>
                    <label for="settings-current-password" class="block text-sm font-medium text-white mb-2">
                      Current Password
                    </label>
                    <input
                      id="settings-current-password"
                      type="password"
                      value={changePasswordData.currentPassword}
                      oninput={(e) =>
                        (changePasswordData = {
                          ...changePasswordData,
                          currentPassword: e.currentTarget.value,
                        })}
                      class="w-full px-4 py-3 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg text-white placeholder-bambu-gray focus:outline-none focus:ring-2 focus:ring-bambu-green/50 focus:border-bambu-green transition-colors"
                      placeholder={$t('settings.enterCurrentPassword')}
                      autocomplete="current-password"
                    />
                  </div>
                  <div>
                    <label for="settings-new-password" class="block text-sm font-medium text-white mb-2">
                      New Password
                    </label>
                    <input
                      id="settings-new-password"
                      type="password"
                      value={changePasswordData.newPassword}
                      oninput={(e) =>
                        (changePasswordData = { ...changePasswordData, newPassword: e.currentTarget.value })}
                      class="w-full px-4 py-3 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg text-white placeholder-bambu-gray focus:outline-none focus:ring-2 focus:ring-bambu-green/50 focus:border-bambu-green transition-colors"
                      placeholder={$t('settings.enterNewPasswordMin6')}
                      autocomplete="new-password"
                      minlength={6}
                    />
                  </div>
                  <div>
                    <label
                      for="settings-confirm-new-password"
                      class="block text-sm font-medium text-white mb-2"
                    >
                      Confirm New Password
                    </label>
                    <input
                      id="settings-confirm-new-password"
                      type="password"
                      value={changePasswordData.confirmPassword}
                      oninput={(e) =>
                        (changePasswordData = {
                          ...changePasswordData,
                          confirmPassword: e.currentTarget.value,
                        })}
                      class={`w-full px-4 py-3 bg-bambu-dark-secondary border rounded-lg text-white placeholder-bambu-gray focus:outline-none focus:ring-2 focus:ring-bambu-green/50 focus:border-bambu-green transition-colors ${
                        changePasswordData.confirmPassword &&
                        changePasswordData.newPassword !== changePasswordData.confirmPassword
                          ? 'border-red-500'
                          : 'border-bambu-dark-tertiary'
                      }`}
                      placeholder={$t('settings.confirmNewPassword')}
                      autocomplete="new-password"
                      minlength={6}
                    />
                    {#if changePasswordData.confirmPassword && changePasswordData.newPassword !== changePasswordData.confirmPassword}<p
                        class="text-red-700 dark:text-red-400 text-xs mt-1"
                      >
                        {$t('settings.passwordsDoNotMatch')}
                      </p>{/if}
                  </div>
                </div>
                <div class="mt-6 flex justify-end gap-3">
                  <Button
                    variant="secondary"
                    onclick={() => {
                      showChangePasswordModal = false;
                      changePasswordData = { currentPassword: '', newPassword: '', confirmPassword: '' };
                    }}
                  >
                    {$t('common.cancel')}
                  </Button>
                  <Button
                    onclick={async () => {
                      if (changePasswordData.newPassword !== changePasswordData.confirmPassword) {
                        showToast($t('settings.toast.passwordsDoNotMatch'), 'error');
                        return;
                      }
                      if (changePasswordData.newPassword.length < 6) {
                        showToast($t('settings.toast.passwordTooShort'), 'error');
                        return;
                      }
                      changePasswordLoading = true;
                      try {
                        await api.changePassword(
                          changePasswordData.currentPassword,
                          changePasswordData.newPassword,
                        );
                        showToast($t('settings.toast.passwordChanged'), 'success');
                        showChangePasswordModal = false;
                        changePasswordData = { currentPassword: '', newPassword: '', confirmPassword: '' };
                      } catch (error: unknown) {
                        const message = error instanceof Error ? error.message : 'Failed to change password';
                        showToast(message, 'error');
                      } finally {
                        changePasswordLoading = false;
                      }
                    }}
                    disabled={changePasswordLoading ||
                      !changePasswordData.currentPassword ||
                      !changePasswordData.newPassword ||
                      changePasswordData.newPassword !== changePasswordData.confirmPassword ||
                      changePasswordData.newPassword.length < 6}
                  >
                    {#if changePasswordLoading}
                      <Loader2 class="w-4 h-4 animate-spin" />
                      {$t('settings.changing')}
                    {:else}
                      <Key class="w-4 h-4" />
                      {$t('settings.changePassword')}
                    {/if}
                  </Button>
                </div>
              </CardContent>
            </Card>
          </div>{/if}
      </div>
    </div>
  </div>
{/if}
