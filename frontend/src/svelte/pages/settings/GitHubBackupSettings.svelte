<script lang="ts">
  import { queryKeys } from '../../../api/queryKeys';
  import {
    GitBranch,
    Play,
    Clock,
    CheckCircle,
    XCircle,
    Loader2,
    ExternalLink,
    RefreshCw,
    Download,
    Upload,
    Database,
    History,
    AlertTriangle,
    Trash2,
    RotateCcw,
    FolderArchive,
  } from '@lucide/svelte';
  import { api } from '../../../api/client';
  import {
    type GitHubBackupConfig,
    type GitHubBackupConfigCreate,
    type GitHubBackupLog,
    type GitHubBackupStatus,
    type GitHubBackupTriggerResponse,
    type GitProviderType,
    type LocalBackupFile,
    type LocalBackupStatus,
    type ScheduleType,
    type CloudAuthStatus,
    type Printer,
  } from '../../../api/client';
  import { formatRelativeTime, parseUTCDate } from '../../../utils/date';
  import Card from './Card.svelte';
  import CardContent from './CardContent.svelte';
  import CardHeader from './CardHeader.svelte';
  import Button from '../../Button.svelte';
  import Toggle from './Toggle.svelte';
  import ConfirmModal from './ConfirmModal.svelte';
  import StatusBadge from './StatusBadge.svelte';

  import { t } from '../../i18n';
  import { showToast } from '../../toast.svelte';
  import { queryClient, createQuery, createMutation as mutation } from '../inventory/query.svelte';
  import { QueryObserver } from '@tanstack/query-core';
  import { untrack } from 'svelte';

  function formatDateTime(dateStr: string | null): string {
    if (!dateStr) return '-';
    const date = parseUTCDate(dateStr);
    if (!date) return '-';
    return date.toLocaleString();
  }

  const PROVIDER_REPO_URL_I18N_KEY: Record<GitProviderType, string> = {
    github: 'backup.repoUrlPlaceholderGitHub',
    gitea: 'backup.repoUrlPlaceholderGitea',
    forgejo: 'backup.repoUrlPlaceholderForgejo',
    gitlab: 'backup.repoUrlPlaceholderGitLab',
  };

  const PROVIDER_TOKEN_HINT_I18N_KEY: Record<GitProviderType, string> = {
    github: 'backup.tokenHint',
    gitea: 'backup.tokenHintGitea',
    forgejo: 'backup.tokenHintForgejo',
    gitlab: 'backup.tokenHintGitLab',
  };

  const PROVIDER_TOKEN_PLACEHOLDER: Record<GitProviderType, string> = {
    github: 'ghp_xxxxxxxxxxxx',
    gitea: 'your_access_token',
    forgejo: 'your_access_token',
    gitlab: 'glpat-xxxxxxxxxxxx',
  };

  interface GitHubBackupAutosaveState {
    repository_url: string;
    branch: string;
    provider: GitProviderType;
    allow_insecure_http: boolean;
    schedule_enabled: boolean;
    schedule_type: ScheduleType;
    backup_kprofiles: boolean;
    backup_cloud_profiles: boolean;
    backup_settings: boolean;
    backup_spools: boolean;
    backup_archives: boolean;
    enabled: boolean;
  }

  function changesSince(
    current: GitHubBackupAutosaveState,
    saved: GitHubBackupAutosaveState,
  ): Partial<GitHubBackupAutosaveState> {
    const keys = Object.keys(current) as Array<keyof GitHubBackupAutosaveState>;
    return Object.fromEntries(
      keys.filter((key) => current[key] !== saved[key]).map((key) => [key, current[key]]),
    );
  }

  // Local state for form
  let repoUrl = $state('');

  let accessToken = $state('');

  let branch = $state('main');

  let provider = $state.raw<GitProviderType>('github');

  let scheduleEnabled = $state(false);

  let scheduleType = $state.raw<ScheduleType>('daily');

  let backupKProfiles = $state(true);

  let backupCloudProfiles = $state(true);

  let backupSettings = $state(false);

  let backupSpools = $state(false);

  let backupArchives = $state(false);

  let allowInsecureHttp = $state(false);

  let enabled = $state(true);

  // Local backup state
  let isExporting = $state(false);

  let isRestoring = $state(false);

  let operationStatus = $state<string>('');

  let showRestoreConfirm = $state(false);

  let restoreFile = $state.raw<File | null>(null);

  let restoreResult = $state.raw<{ success: boolean; message: string } | null>(null);

  let fileInputRef = $state<HTMLInputElement | null>(null);

  // Scheduled local backup state
  let deleteConfirmFile = $state.raw<string | null>(null);

  let restoreConfirmFile = $state.raw<string | null>(null);

  let localBackupPath = $state('');

  const localBackupStatusRequest = createQuery<LocalBackupStatus>(() => ({
    queryKey: ['local-backup-status'],
    queryFn: api.getLocalBackupStatus,
    refetchInterval: (query) => (query.state.data?.is_running ? 1000 : 10000),
  }));
  const { data: localBackupStatus, refetch: refetchLocalStatus } = $derived(localBackupStatusRequest.current);

  const localBackupsRequest = createQuery<LocalBackupFile[]>(() => ({
    queryKey: ['local-backup-files'],
    queryFn: api.getLocalBackups,
    refetchInterval: 30000,
  }));
  const { data: localBackups, refetch: refetchLocalBackups } = $derived(localBackupsRequest.current);

  // Sync local path state from server
  $effect(() => {
    if (localBackupStatus?.path !== undefined) {
      localBackupPath = localBackupStatus.path;
    }
  });

  const triggerLocalBackupMutation = mutation({
    mutationFn: api.triggerLocalBackup,
    onSuccess: (data) => {
      if (data.success) {
        showToast($t('backup.scheduledBackupComplete'));
      } else {
        showToast(data.message, 'error');
      }
      refetchLocalStatus();
      refetchLocalBackups();
    },
    onError: () => showToast($t('backup.scheduledBackupFailed'), 'error'),
  });

  const deleteLocalBackupMutation = mutation({
    mutationFn: (filename: string) => api.deleteLocalBackup(filename),
    onSuccess: () => {
      refetchLocalBackups();
      deleteConfirmFile = null;
    },
  });

  const restoreLocalBackupMutation = mutation({
    mutationFn: async (filename: string) => {
      restoreConfirmFile = null;
      isRestoring = true;
      restoreResult = null;
      operationStatus = $t('backup.restoring');
      return api.restoreLocalBackup(filename);
    },
    onSuccess: (data) => {
      isRestoring = false;
      operationStatus = '';
      if (data.success) {
        restoreResult = { success: true, message: data.message };
        showToast($t('backup.restoreComplete'), 'success');
      } else {
        restoreResult = { success: false, message: data.message };
        showToast(data.message, 'error');
      }
    },
    onError: (e) => {
      isRestoring = false;
      operationStatus = '';
      const msg = e instanceof Error ? e.message : $t('backup.failedToRestore');
      restoreResult = { success: false, message: msg };
      showToast(msg, 'error');
    },
  });

  // Block navigation while backup/restore is in progress
  $effect(() => {
    const isOperationInProgress = isExporting || isRestoring;

    if (isOperationInProgress) {
      const handleBeforeUnload = (e: BeforeUnloadEvent) => {
        e.preventDefault();
        e.returnValue = 'A backup operation is in progress. Are you sure you want to leave?';
        return e.returnValue;
      };

      window.addEventListener('beforeunload', handleBeforeUnload);
      return () => window.removeEventListener('beforeunload', handleBeforeUnload);
    }
  });

  // Test connection state
  let testLoading = $state(false);

  let testResult = $state.raw<{
    success: boolean;
    message: string;
    isPrivate: boolean | null;
  } | null>(null);

  // Inline save-error banner — backend rejection messages (e.g. the
  // "repository is not private" guard) are far too long for a toast.
  // Cleared on success, on the next save attempt, and when the user starts
  // editing the repo URL / token / provider so the banner doesn't persist
  // after the user has already addressed the cause.
  let saveError = $state.raw<string | null>(null);

  let lastSaved = $state.raw<GitHubBackupAutosaveState | null>(null);
  let saving = $state(false);
  let failedDraft: GitHubBackupAutosaveState | null = null;
  let failedTokenRevision = 0;
  let tokenRevision = 0;

  const autoSaveState = $derived.by<GitHubBackupAutosaveState>(() => ({
    repository_url: repoUrl,
    branch,
    provider,
    allow_insecure_http: allowInsecureHttp,
    schedule_enabled: scheduleEnabled,
    schedule_type: scheduleType,
    backup_kprofiles: backupKProfiles,
    backup_cloud_profiles: backupCloudProfiles,
    backup_settings: backupSettings,
    backup_spools: backupSpools,
    backup_archives: backupArchives,
    enabled,
  }));

  // Queries
  const configRequest = createQuery<GitHubBackupConfig | null>(() => ({
    queryKey: ['github-backup-config'],
    queryFn: api.getGitHubBackupConfig,
  }));
  const { data: config, isLoading: configLoading } = $derived(configRequest.current);

  const statusRequest = createQuery<GitHubBackupStatus>(() => ({
    queryKey: ['github-backup-status'],
    queryFn: api.getGitHubBackupStatus,
    refetchInterval: (query) => (query.state.data?.is_running ? 500 : 10000), // Poll fast during backup
  }));
  const { data: status } = $derived(statusRequest.current);

  const logsRequest = createQuery<GitHubBackupLog[]>(() => ({
    queryKey: ['github-backup-logs'],
    queryFn: () => api.getGitHubBackupLogs(20),
  }));
  const { data: logs } = $derived(logsRequest.current);

  const cloudStatusRequest = createQuery<CloudAuthStatus>(() => ({
    queryKey: ['cloud-status'],
    queryFn: api.getCloudStatus,
  }));
  const { data: cloudStatus } = $derived(cloudStatusRequest.current);

  // Fetch printers and their statuses for K-profile availability
  const printersRequest = createQuery<Printer[]>(() => ({
    queryKey: ['printers'],
    queryFn: api.getPrinters,
  }));
  const { data: printers } = $derived(printersRequest.current);

  // Fetch printer statuses from API (not just cache) to get accurate connection status
  let connectedIds = $state.raw(new Set<number>());
  $effect(() => {
    const ids = new Set<number>();
    const unsubscribe = (printers ?? []).map((printer) => {
      const observer = new QueryObserver(queryClient, {
        queryKey: queryKeys.printerStatus(printer.id),
        queryFn: () => api.getPrinterStatus(printer.id),
        staleTime: 10000,
        refetchInterval: 30000,
      });
      const update = (result: ReturnType<typeof observer.getCurrentResult>) => {
        if (result.data?.connected) ids.add(printer.id);
        else ids.delete(printer.id);
        connectedIds = new Set(ids);
      };
      update(observer.getCurrentResult());
      return observer.subscribe(update);
    });
    return () => unsubscribe.forEach((stop) => stop());
  });

  const printerStatuses = $derived(
    (printers ?? []).map((printer) => ({
      printer,
      connected: connectedIds.has(printer.id),
    })),
  );

  const totalPrinters = $derived(printerStatuses.length);

  const connectedPrinters = $derived(printerStatuses.filter((p) => p.connected).length);

  const noPrintersConnected = $derived(totalPrinters > 0 && connectedPrinters === 0);

  const somePrintersDisconnected = $derived(connectedPrinters > 0 && connectedPrinters < totalPrinters);

  // Hydrate only from remote changes while the editor is clean. A save
  // response can arrive while another branch or token edit is pending.
  $effect(() => {
    const data = config;
    if (!data) {
      lastSaved = null;
      return;
    }
    const editing = untrack(
      () => lastSaved && (accessToken || Object.keys(changesSince(autoSaveState, lastSaved)).length),
    );
    if (editing) return;
    repoUrl = data.repository_url;
    branch = data.branch;
    provider = data.provider ?? 'github';
    scheduleEnabled = data.schedule_enabled;
    scheduleType = data.schedule_type;
    backupKProfiles = data.backup_kprofiles;
    backupCloudProfiles = data.backup_cloud_profiles;
    backupSettings = data.backup_settings;
    backupSpools = data.backup_spools;
    backupArchives = data.backup_archives;
    allowInsecureHttp = data.allow_insecure_http ?? false;
    enabled = data.enabled;
    lastSaved = untrack(() => autoSaveState);
  });

  // Serialize updates and send only changed fields unless replacing a token.
  // Never put the entered token in the shared query cache.
  $effect(() => {
    if (!config || !lastSaved || saving) return;
    const draft = autoSaveState;
    const token = accessToken;
    const revision = tokenRevision;
    if (failedDraft === draft && failedTokenRevision === revision) return;
    const patch = changesSince(draft, lastSaved);
    if (!token && !Object.keys(patch).length) return;
    const timer = setTimeout(
      async () => {
        saving = true;
        saveError = null;
        try {
          const updated = token
            ? await api.saveGitHubBackupConfig({ ...draft, access_token: token })
            : await api.updateGitHubBackupConfig(patch);
          lastSaved = draft;
          failedDraft = null;
          if (token && tokenRevision === revision) accessToken = '';
          queryClient.setQueryData(['github-backup-config'], updated);
          void queryClient.invalidateQueries({ queryKey: ['github-backup-status'] });
          showToast($t(token ? 'backup.tokenUpdated' : 'backup.settingsSaved'));
        } catch (error) {
          failedDraft = draft;
          failedTokenRevision = revision;
          saveError = error instanceof Error ? error.message : $t('settings.toast.saveFailed');
        } finally {
          saving = false;
        }
      },
      token ? 1000 : 500,
    );
    return () => clearTimeout(timer);
  });

  // Mutations
  const saveConfigMutation = mutation({
    mutationFn: (data: GitHubBackupConfigCreate) => api.saveGitHubBackupConfig(data),
    onMutate: () => {
      saveError = null;
    },
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['github-backup-config'] });
      queryClient.invalidateQueries({ queryKey: ['github-backup-status'] });
      showToast($t('backup.githubBackupEnabled'));
      accessToken = '';
    },
    onError: (error: Error) => {
      saveError = error.message;
    },
  });

  const triggerBackupMutation = mutation<GitHubBackupTriggerResponse>({
    mutationFn: api.triggerGitHubBackup,
    onSuccess: (result) => {
      queryClient.invalidateQueries({ queryKey: ['github-backup-status'] });
      queryClient.invalidateQueries({ queryKey: ['github-backup-logs'] });
      if (result.success) {
        if (result.files_changed > 0) {
          showToast($t('backup.backupCompleteFiles', { count: result.files_changed }));
        } else {
          showToast($t('backup.backupSkippedNoChanges'));
        }
      } else {
        showToast($t('backup.backupFailed2', { message: result.message }), 'error');
      }
    },
    onError: (error: Error) => {
      showToast($t('backup.backupFailed2', { message: error.message }), 'error');
    },
  });

  const clearLogsMutation = mutation<{ deleted: number; message: string }>({
    mutationFn: () => api.clearGitHubBackupLogs(0),
    onSuccess: (result) => {
      queryClient.invalidateQueries({ queryKey: ['github-backup-logs'] });
      showToast($t('backup.clearedLogs', { count: result.deleted }));
    },
    onError: (error: Error) => {
      showToast($t('backup.failedToClearLogs', { message: error.message }), 'error');
    },
  });

  const handleTestConnection = async () => {
    testLoading = true;
    testResult = null;
    try {
      let result;
      // If user entered a new token, test with those credentials
      if (accessToken) {
        if (!repoUrl) {
          showToast($t('backup.enterRepoUrl'), 'error');
          testLoading = false;
          return;
        }
        result = await api.testGitHubConnection(repoUrl, accessToken, provider);
      } else if (config?.has_token) {
        // Use stored credentials
        result = await api.testGitHubStoredConnection();
      } else {
        showToast($t('backup.enterRepoAndToken'), 'error');
        testLoading = false;
        return;
      }
      testResult = {
        success: result.success,
        message: result.message,
        isPrivate: result.is_private,
      };
    } catch (error) {
      testResult = { success: false, message: (error as Error).message, isPrivate: null };
    } finally {
      testLoading = false;
    }
  };

  // Initial setup save (only for new configs)
  const handleInitialSetup = () => {
    if (!repoUrl) {
      showToast($t('backup.repoRequired'), 'error');
      return;
    }
    if (!accessToken) {
      showToast($t('backup.tokenRequired'), 'error');
      return;
    }

    saveConfigMutation.mutate({
      repository_url: repoUrl,
      access_token: accessToken,
      branch,
      provider,
      allow_insecure_http: allowInsecureHttp,
      schedule_enabled: scheduleEnabled,
      schedule_type: scheduleType,
      backup_kprofiles: backupKProfiles,
      backup_cloud_profiles: backupCloudProfiles,
      backup_settings: backupSettings,
      backup_spools: backupSpools,
      backup_archives: backupArchives,
      enabled,
    });
  };
</script>

{#if configLoading}
  <div id="card-backup-history" class="flex items-center justify-center py-12">
    <Loader2 class="w-8 h-8 animate-spin text-bambu-green" />
  </div>
{:else}
  <div class="grid grid-cols-1 lg:grid-cols-2 gap-6">
    <!-- Left Column - Git Backup -->
    <div class="space-y-6">
      <Card id="card-backup-github">
        <CardHeader>
          <div class="flex items-center justify-between">
            <div class="flex items-center gap-2">
              <GitBranch class="w-5 h-5 text-gray-400" />
              <h2 class="text-lg font-semibold text-white">{$t('backup.githubBackup')}</h2>
            </div>
            {#if config}<div class="flex items-center gap-2">
                <span class="text-sm text-bambu-gray">{$t('backup.enabled')}</span>
                <Toggle
                  ariaLabel={$t('backup.githubBackup')}
                  checked={enabled}
                  onChange={(value) => {
                    enabled = value;
                  }}
                />
              </div>{/if}
          </div>
        </CardHeader>
        <CardContent className="space-y-4">
          <p class="text-sm text-bambu-gray">
            {$t('backup.githubDescription')}
          </p>

          <!-- Provider Selection -->
          <div>
            <label for="git-provider-select" class="block text-sm text-bambu-gray mb-1">
              {$t('backup.provider')}
            </label>
            <select
              id="git-provider-select"
              value={provider}
              onchange={(e) => {
                provider = e.currentTarget.value as GitProviderType;
                testResult = null;
                saveError = null;
              }}
              class="w-full h-10 px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none"
            >
              <option value="github">{$t('backup.providerGitHub')}</option>
              <option value="gitlab">{$t('backup.providerGitLab')}</option>
              <option value="gitea">{$t('backup.providerGitea')}</option>
              <option value="forgejo">{$t('backup.providerForgejo')}</option>
            </select>
          </div>

          <!-- Repository URL -->
          <div>
            <label for="github-backup-repository-url" class="block text-sm text-bambu-gray mb-1">
              {$t('backup.repositoryUrl')}
            </label>
            <input
              id="github-backup-repository-url"
              type="text"
              value={repoUrl}
              oninput={(e) => {
                repoUrl = e.currentTarget.value;
                testResult = null;
                saveError = null;
              }}
              placeholder={$t(PROVIDER_REPO_URL_I18N_KEY[provider])}
              class="w-full h-10 px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none"
            />
            <label class="flex items-start gap-2 mt-2 cursor-pointer">
              <input
                type="checkbox"
                checked={allowInsecureHttp}
                onchange={(e) => {
                  allowInsecureHttp = e.currentTarget.checked;
                  testResult = null;
                }}
                class="w-4 h-4 mt-0.5 rounded border-bambu-dark-tertiary bg-bambu-dark text-bambu-green focus:ring-bambu-green"
              />
              <div>
                <span class="text-sm text-white">{$t('backup.allowInsecureHttp')}</span>
                <p class="text-xs text-bambu-gray">{$t('backup.allowInsecureHttpHint')}</p>
              </div>
            </label>
          </div>

          <!-- Access Token -->
          <div>
            <label for="github-backup-access-token" class="block text-sm text-bambu-gray mb-1">
              {$t('backup.personalAccessToken')}
              {#if config?.has_token}<span class="text-green-700 dark:text-green-400">
                  {$t('backup.tokenSaved')}
                </span>{/if}
            </label>
            <input
              id="github-backup-access-token"
              type="password"
              value={accessToken}
              oninput={(e) => {
                tokenRevision++;
                accessToken = e.currentTarget.value;
                testResult = null;
                saveError = null;
              }}
              placeholder={config?.has_token
                ? $t('backup.enterNewToken')
                : PROVIDER_TOKEN_PLACEHOLDER[provider]}
              class="w-full h-10 px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none"
            />
            <p class="text-xs text-bambu-gray mt-1">
              {$t(PROVIDER_TOKEN_HINT_I18N_KEY[provider])}
            </p>
          </div>

          <!-- Branch - inline with schedule -->
          <div class="grid grid-cols-2 gap-4">
            <div>
              <label for="github-backup-branch" class="block text-sm text-bambu-gray mb-1">
                {$t('backup.branch')}
              </label>
              <input
                id="github-backup-branch"
                type="text"
                value={branch}
                oninput={(e) => (branch = e.currentTarget.value)}
                placeholder="main"
                class="w-full h-10 px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none"
              />
            </div>
            <div>
              <label for="github-backup-auto-schedule" class="block text-sm text-bambu-gray mb-1">
                {$t('backup.autoBackup')}
              </label>
              <select
                id="github-backup-auto-schedule"
                value={scheduleEnabled ? scheduleType : 'disabled'}
                onchange={(e) => {
                  if (e.currentTarget.value === 'disabled') {
                    scheduleEnabled = false;
                  } else {
                    scheduleEnabled = true;
                    scheduleType = e.currentTarget.value as ScheduleType;
                  }
                }}
                class="w-full h-10 px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none"
              >
                <option value="disabled">{$t('backup.manualOnly')}</option>
                <option value="hourly">{$t('backup.hourly')}</option>
                <option value="daily">{$t('backup.daily')}</option>
                <option value="weekly">{$t('backup.weekly')}</option>
              </select>
            </div>
          </div>

          <!-- What to backup -->
          <div>
            <span class="block text-sm text-bambu-gray mb-2">{$t('backup.includeInBackup')}</span>
            <div class="space-y-2">
              <label
                class={`flex items-start gap-2 ${noPrintersConnected ? 'cursor-not-allowed opacity-60' : 'cursor-pointer'}`}
              >
                <input
                  type="checkbox"
                  checked={backupKProfiles}
                  onchange={(e) => (backupKProfiles = e.currentTarget.checked)}
                  class="w-4 h-4 mt-0.5 rounded border-bambu-dark-tertiary bg-bambu-dark text-bambu-green focus:ring-bambu-green"
                  disabled={noPrintersConnected}
                />
                <div class="flex-1">
                  <div class="flex items-center gap-2">
                    <span class={`text-sm ${noPrintersConnected ? 'text-bambu-gray' : 'text-white'}`}>
                      {$t('backup.kProfiles')}
                    </span>
                    {#if noPrintersConnected}<span
                        class="inline-flex items-center gap-1 px-1.5 py-0.5 rounded text-xs bg-yellow-100 dark:bg-yellow-500/20 text-yellow-700 dark:text-yellow-400"
                      >
                        <AlertTriangle class="w-3 h-3" />
                        {$t('backup.noPrintersConnected')}
                      </span>{/if}
                    {#if somePrintersDisconnected}<span
                        class="inline-flex items-center gap-1 px-1.5 py-0.5 rounded text-xs bg-yellow-100 dark:bg-yellow-500/20 text-yellow-700 dark:text-yellow-400"
                      >
                        <AlertTriangle class="w-3 h-3" />
                        {$t('backup.printersConnected', {
                          connected: connectedPrinters,
                          total: totalPrinters,
                        })}
                      </span>{/if}
                  </div>
                  <p class="text-xs text-bambu-gray">{$t('backup.kProfilesDescription')}</p>
                </div>
              </label>
              <label
                class={`flex items-start gap-2 ${!cloudStatus?.is_authenticated ? 'cursor-not-allowed opacity-60' : 'cursor-pointer'}`}
              >
                <input
                  type="checkbox"
                  checked={backupCloudProfiles}
                  onchange={(e) => (backupCloudProfiles = e.currentTarget.checked)}
                  class="w-4 h-4 mt-0.5 rounded border-bambu-dark-tertiary bg-bambu-dark text-bambu-green focus:ring-bambu-green"
                  disabled={!cloudStatus?.is_authenticated}
                />
                <div>
                  <div class="flex items-center gap-2">
                    <span
                      class={`text-sm ${cloudStatus?.is_authenticated ? 'text-white' : 'text-bambu-gray'}`}
                    >
                      {$t('backup.cloudProfiles')}
                    </span>
                    {#if !cloudStatus?.is_authenticated}<span
                        class="inline-flex items-center gap-1 px-1.5 py-0.5 rounded text-xs bg-yellow-100 dark:bg-yellow-500/20 text-yellow-700 dark:text-yellow-400"
                      >
                        <AlertTriangle class="w-3 h-3" />
                        {$t('backup.cloudLoginRequiredShort')}
                      </span>{/if}
                  </div>
                  <p class="text-xs text-bambu-gray">{$t('backup.cloudProfilesDescription')}</p>
                </div>
              </label>
              <label class="flex items-start gap-2 cursor-pointer">
                <input
                  type="checkbox"
                  checked={backupSettings}
                  onchange={(e) => (backupSettings = e.currentTarget.checked)}
                  class="w-4 h-4 mt-0.5 rounded border-bambu-dark-tertiary bg-bambu-dark text-bambu-green focus:ring-bambu-green"
                />
                <div>
                  <span class="text-white text-sm">{$t('backup.appSettings')}</span>
                  <p class="text-xs text-bambu-gray">{$t('backup.appSettingsDescription')}</p>
                </div>
              </label>
              <label class="flex items-start gap-2 cursor-pointer">
                <input
                  type="checkbox"
                  checked={backupSpools}
                  onchange={(e) => (backupSpools = e.currentTarget.checked)}
                  class="w-4 h-4 mt-0.5 rounded border-bambu-dark-tertiary bg-bambu-dark text-bambu-green focus:ring-bambu-green"
                />
                <div>
                  <span class="text-white text-sm">{$t('backup.spoolInventory')}</span>
                  <p class="text-xs text-bambu-gray">{$t('backup.spoolInventoryDescription')}</p>
                </div>
              </label>
              <label class="flex items-start gap-2 cursor-pointer">
                <input
                  type="checkbox"
                  checked={backupArchives}
                  onchange={(e) => (backupArchives = e.currentTarget.checked)}
                  class="w-4 h-4 mt-0.5 rounded border-bambu-dark-tertiary bg-bambu-dark text-bambu-green focus:ring-bambu-green"
                />
                <div>
                  <span class="text-white text-sm">{$t('backup.printArchives')}</span>
                  <p class="text-xs text-bambu-gray">{$t('backup.printArchivesDescription')}</p>
                </div>
              </label>
            </div>
          </div>

          <!-- Test + Status + Actions -->
          <div class="border-t border-bambu-dark-tertiary pt-4 space-y-3">
            <!-- Status line -->
            {#if status?.configured}<div class="flex items-center justify-between text-sm">
                <div class="flex items-center gap-2 text-bambu-gray">
                  {#if status.last_backup_at}
                    <span>
                      {$t('backup.lastBackupAt')}
                      {formatRelativeTime(status.last_backup_at, 'system', $t)}
                    </span>
                    <StatusBadge status={status.last_backup_status} />
                  {:else}<span>{$t('backup.noBackupsYet')}</span>{/if}
                </div>
                {#if status.next_scheduled_run}<span class="text-bambu-gray">
                    <Clock class="w-3 h-3 inline mr-1" />
                    {$t('backup.next')}
                    {formatRelativeTime(status.next_scheduled_run, 'system', $t)}
                  </span>{/if}
              </div>{/if}

            <!-- Save error — inline banner. Keeps long backend rejection
                  messages (e.g. the "repository is not private" guard)
                  readable instead of clipped to a toast. -->
            {#if saveError}<div
                class="text-sm text-red-700 dark:text-red-400 bg-red-50 dark:bg-red-500/10 border border-red-300 dark:border-red-500/30 rounded p-3 flex items-start gap-2"
              >
                <XCircle class="w-4 h-4 mt-0.5 shrink-0" />
                <div class="flex-1 leading-relaxed whitespace-pre-wrap break-words">{saveError}</div>
                <button
                  type="button"
                  onclick={() => (saveError = null)}
                  class="text-bambu-gray hover:text-white shrink-0"
                  aria-label={$t('common.dismiss', 'Dismiss')}
                >
                  <XCircle class="w-4 h-4" />
                </button>
              </div>{/if}

            <!-- Test result -->
            {#if testResult}<div class="space-y-1.5">
                <div
                  class={`text-sm flex items-center gap-1 ${testResult.success ? 'text-green-700 dark:text-green-400' : 'text-red-700 dark:text-red-400'}`}
                >
                  {#if testResult.success}<CheckCircle class="w-4 h-4" />{:else}<XCircle
                      class="w-4 h-4"
                    />{/if}
                  {testResult.message}
                </div>
                {#if testResult.success && testResult.isPrivate === true}<div
                    class="text-xs flex items-center gap-1 text-green-700 dark:text-green-400"
                  >
                    <CheckCircle class="w-3.5 h-3.5" />
                    {$t('backup.repoIsPrivate', 'Repository is private — safe to back up to.')}
                  </div>{/if}
                {#if testResult.success && testResult.isPrivate === false}<div
                    class="text-xs text-red-700 dark:text-red-400 bg-red-50 dark:bg-red-500/10 border border-red-300 dark:border-red-500/30 rounded p-2 flex items-start gap-1.5"
                  >
                    <XCircle class="w-4 h-4 mt-0.5 shrink-0" />
                    <span>
                      {$t(
                        'backup.repoIsPublicWarning',
                        "Repository is PUBLIC. Bambuddy backups include MQTT credentials, Home Assistant tokens, Prometheus tokens, your Bambu Cloud email, and printer access codes via K-profiles. Saving is blocked until you make the repository private in your provider's settings.",
                      )}
                    </span>
                  </div>{/if}
                {#if testResult.success && testResult.isPrivate === null}<div
                    class="text-xs text-yellow-700 dark:text-yellow-400 bg-yellow-50 dark:bg-yellow-500/10 border border-yellow-300 dark:border-yellow-500/30 rounded p-2 flex items-start gap-1.5"
                  >
                    <XCircle class="w-4 h-4 mt-0.5 shrink-0" />
                    <span>
                      {$t(
                        'backup.repoVisibilityUnknown',
                        'Could not determine repository visibility. Bambuddy refuses to back up to anything not confirmed private; saving will be blocked.',
                      )}
                    </span>
                  </div>{/if}
              </div>{/if}

            <!-- Action buttons -->
            <div class="flex flex-wrap items-center gap-2">
              {#if status?.configured}
                {#if triggerBackupMutation.isPending || status.is_running}<div
                    class="flex items-center gap-2 text-bambu-green"
                  >
                    <Loader2 class="w-4 h-4 animate-spin" />
                    <span class="text-sm">{status.progress || $t('backup.startingBackup')}</span>
                  </div>{:else}
                  <Button
                    variant="primary"
                    size="sm"
                    onclick={() => triggerBackupMutation.mutate()}
                    disabled={!config?.enabled}
                  >
                    <Play class="w-4 h-4" />
                    {$t('backup.backupNow')}
                  </Button>
                  <Button variant="secondary" size="sm" onclick={handleTestConnection} disabled={testLoading}>
                    {#if testLoading}<Loader2 class="w-4 h-4 animate-spin" />{:else}<RefreshCw
                        class="w-4 h-4"
                      />{/if}
                    {$t('backup.test')}
                  </Button>
                {/if}
              {:else}
                <Button
                  variant="primary"
                  size="sm"
                  onclick={handleInitialSetup}
                  disabled={saveConfigMutation.isPending || !repoUrl || !accessToken}
                >
                  {#if saveConfigMutation.isPending}<Loader2
                      class="w-4 h-4 animate-spin"
                    />{:else}<CheckCircle class="w-4 h-4" />{/if}
                  {$t('backup.enableBackup')}
                </Button>
                <Button
                  variant="secondary"
                  size="sm"
                  onclick={handleTestConnection}
                  disabled={testLoading || !repoUrl || !accessToken}
                >
                  {#if testLoading}<Loader2 class="w-4 h-4 animate-spin" />{:else}<RefreshCw
                      class="w-4 h-4"
                    />{/if}
                  {$t('backup.testConnection')}
                </Button>
              {/if}
            </div>
          </div>
        </CardContent>
      </Card>

      <!-- Backup History - only show if configured and has logs -->
      <div id="card-backup-history">
      {#if logs && logs.length > 0}<Card>
          <CardHeader>
            <div class="flex items-center justify-between">
              <div class="flex items-center gap-2">
                <History class="w-5 h-5 text-gray-400" />
                <h2 class="text-lg font-semibold text-white">{$t('backup.history')}</h2>
              </div>
              <Button
                variant="ghost"
                size="sm"
                onclick={() => clearLogsMutation.mutate()}
                disabled={clearLogsMutation.isPending}
              >
                <Trash2 class="w-4 h-4" />
                {$t('backup.clear')}
              </Button>
            </div>
          </CardHeader>
          <CardContent>
            <div class="overflow-x-auto">
              <table class="w-full text-sm">
                <thead>
                  <tr class="text-bambu-gray border-b border-bambu-dark-tertiary">
                    <th class="text-left py-2 px-2">{$t('backup.date')}</th>
                    <th class="text-left py-2 px-2">{$t('backup.status')}</th>
                    <th class="text-left py-2 px-2">{$t('backup.commit')}</th>
                  </tr>
                </thead>
                <tbody>
                  {#each logs.slice(0, 10) as log (log.id)}
                    <tr class="border-b border-bambu-dark-tertiary/50 hover:bg-bambu-dark-secondary">
                      <td class="py-2 px-2 text-white">{formatDateTime(log.started_at)}</td>
                      <td class="py-2 px-2"><StatusBadge status={log.status} /></td>
                      <td class="py-2 px-2">
                        {#if log.commit_sha}<a
                            href={`${config?.repository_url}/commit/${log.commit_sha}`}
                            target="_blank"
                            rel="noopener noreferrer"
                            class="text-bambu-green hover:underline inline-flex items-center gap-1"
                          >
                            {log.commit_sha.substring(0, 7)}
                            <ExternalLink class="w-3 h-3" />
                          </a>{:else}<span class="text-bambu-gray">-</span>{/if}
                      </td>
                    </tr>
                  {/each}
                </tbody>
              </table>
            </div>
          </CardContent>
        </Card>{/if}
      </div>
    </div>

    <!-- Right Column - Local Backup -->
    <div class="space-y-6">
      <Card id="card-backup-local">
        <CardHeader>
          <div class="flex items-center gap-2">
            <Database class="w-5 h-5 text-gray-400" />
            <h2 class="text-lg font-semibold text-white">{$t('backup.localBackup')}</h2>
          </div>
        </CardHeader>
        <CardContent className="space-y-4">
          <p class="text-sm text-bambu-gray">
            {$t('backup.localBackupDescription')}
          </p>

          <!-- Export -->
          <div class="flex items-center justify-between py-3 border-b border-bambu-dark-tertiary">
            <div>
              <p class="text-white">{$t('backup.downloadBackupLabel')}</p>
              <p class="text-sm text-bambu-gray">
                {$t('backup.completeBackupZip')}
              </p>
            </div>
            <Button
              variant="secondary"
              size="sm"
              disabled={isExporting || isRestoring}
              onclick={async () => {
                isExporting = true;
                operationStatus = $t('backup.preparingBackup');
                try {
                  operationStatus = $t('backup.creatingArchive');
                  const { blob, filename } = await api.exportBackup();
                  operationStatus = $t('backup.downloadingFile');
                  const url = URL.createObjectURL(blob);
                  const a = document.createElement('a');
                  a.href = url;
                  a.download = filename;
                  a.click();
                  URL.revokeObjectURL(url);
                  showToast($t('backup.backupDownloaded'));
                } catch (e) {
                  showToast(
                    $t('backup.failedToCreateBackup', {
                      message: e instanceof Error ? e.message : 'Unknown error',
                    }),
                    'error',
                  );
                } finally {
                  isExporting = false;
                  operationStatus = '';
                }
              }}
            >
              <Download class="w-4 h-4" />
              {$t('backup.download')}
            </Button>
          </div>

          <!-- Import -->
          <div class="flex items-center justify-between py-3 border-b border-bambu-dark-tertiary">
            <div>
              <p class="text-white">{$t('backup.restoreBackup')}</p>
              <p class="text-sm text-bambu-gray">
                {$t('backup.restoreDescription')}
              </p>
              <p class="text-xs text-bambu-gray-light mt-1">
                {$t('backup.restoreNote')}
              </p>
            </div>
            <input
              bind:this={fileInputRef}
              type="file"
              accept=".zip"
              class="hidden"
              onchange={(e) => {
                const file = e.currentTarget.files?.[0];
                if (file) {
                  restoreFile = file;
                  showRestoreConfirm = true;
                }
                e.currentTarget.value = '';
              }}
            />
            <Button
              variant="secondary"
              size="sm"
              disabled={isRestoring || isExporting}
              onclick={() => fileInputRef?.click()}
            >
              <Upload class="w-4 h-4" />
              {$t('backup.restore')}
            </Button>
          </div>

          <!-- Restore result message -->
          {#if restoreResult}<div
              class={`p-3 rounded-lg ${restoreResult.success ? 'bg-green-50 dark:bg-green-500/10 border border-green-300 dark:border-green-500/30' : 'bg-red-50 dark:bg-red-500/10 border border-red-300 dark:border-red-500/30'}`}
            >
              <div class="flex items-start gap-2 text-sm">
                {#if restoreResult.success}<CheckCircle
                    class="w-4 h-4 text-green-600 dark:text-green-400 mt-0.5 flex-shrink-0"
                  />{:else}<XCircle
                    class="w-4 h-4 text-red-600 dark:text-red-400 mt-0.5 flex-shrink-0"
                  />{/if}
                <div
                  class={restoreResult.success
                    ? 'text-green-800 dark:text-green-200'
                    : 'text-red-800 dark:text-red-200'}
                >
                  {restoreResult.message}
                  {#if restoreResult.success}<div class="mt-2">
                      <Button size="sm" onclick={() => window.location.reload()}>
                        <RotateCcw class="w-3 h-3" />
                        {$t('backup.reloadNow')}
                      </Button>
                    </div>{/if}
                </div>
              </div>
            </div>{/if}

          <!-- Warning -->
          <div
            class="p-3 rounded-lg bg-yellow-50 dark:bg-yellow-500/10 border border-yellow-300 dark:border-yellow-500/30"
          >
            <div class="flex items-start gap-2 text-sm">
              <AlertTriangle class="w-4 h-4 text-yellow-600 dark:text-yellow-400 mt-0.5 flex-shrink-0" />
              <div class="text-yellow-800 dark:text-yellow-200">
                <span class="font-medium">{$t('backup.restoreReplacesAll')}</span>{' '}
                <span class="text-yellow-800/80 dark:text-yellow-200/70">
                  {$t('backup.restoreReplacesAllDetail')}
                </span>
              </div>
            </div>
          </div>
        </CardContent>
      </Card>

      <!-- Scheduled Local Backups -->
      <Card id="card-backup-scheduled">
        <CardHeader>
          <div class="flex items-center justify-between">
            <div class="flex items-center gap-2">
              <FolderArchive class="w-5 h-5 text-gray-400" />
              <h2 class="text-lg font-semibold text-white">{$t('backup.scheduledBackup')}</h2>
            </div>
            <Toggle
              ariaLabel={$t('backup.scheduledBackup')}
              checked={localBackupStatus?.enabled ?? false}
              onChange={async (checked) => {
                try {
                  await api.updateSettings({ local_backup_enabled: checked });
                  queryClient.invalidateQueries({ queryKey: ['settings'] });
                  showToast($t('backup.settingsSaved'));
                } catch (e) {
                  showToast(
                    $t('backup.failedToSave', { message: e instanceof Error ? e.message : 'Unknown error' }),
                    'error',
                  );
                }
                refetchLocalStatus();
              }}
            />
          </div>
        </CardHeader>
        <CardContent className="space-y-4">
          <p class="text-sm text-bambu-gray">
            {$t('backup.scheduledBackupDescription')}
          </p>

          {#if localBackupStatus?.enabled}
            <!-- Schedule + Time + Retention -->
            <div class="grid grid-cols-3 gap-4">
              <div>
                <label for="settings-frequency" class="block text-sm text-bambu-gray mb-1">
                  {$t('backup.frequency')}
                </label>
                <select
                  id="settings-frequency"
                  value={localBackupStatus?.schedule ?? 'daily'}
                  class="w-full h-10 px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none"
                  onchange={async (e) => {
                    try {
                      await api.updateSettings({ local_backup_schedule: e.currentTarget.value });
                      showToast($t('backup.settingsSaved'));
                    } catch (e) {
                      showToast(
                        $t('backup.failedToSave', {
                          message: e instanceof Error ? e.message : 'Unknown error',
                        }),
                        'error',
                      );
                    }
                    refetchLocalStatus();
                  }}
                >
                  <option value="hourly">{$t('backup.hourly')}</option>
                  <option value="daily">{$t('backup.daily')}</option>
                  <option value="weekly">{$t('backup.weekly')}</option>
                </select>
              </div>
              {#if (localBackupStatus?.schedule ?? 'daily') !== 'hourly'}<div>
                  <label for="settings-backup-time" class="block text-sm text-bambu-gray mb-1">
                    {$t('backup.backupTime')}
                  </label>
                  <input
                    id="settings-backup-time"
                    type="time"
                    value={localBackupStatus?.time ?? '03:00'}
                    class="w-full h-10 px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none [color-scheme:dark]"
                    oninput={async (e) => {
                      try {
                        await api.updateSettings({ local_backup_time: e.currentTarget.value });
                        showToast($t('backup.settingsSaved'));
                      } catch (err) {
                        showToast(
                          $t('backup.failedToSave', {
                            message: err instanceof Error ? err.message : 'Unknown error',
                          }),
                          'error',
                        );
                      }
                      refetchLocalStatus();
                    }}
                  />
                  <p class="text-xs text-bambu-gray-light mt-1">
                    {$t('backup.localTimeHint', { tz: localBackupStatus?.timezone || 'UTC' })}
                  </p>
                </div>{/if}
              <div>
                <label for="settings-retention" class="block text-sm text-bambu-gray mb-1">
                  {$t('backup.retention')}
                </label>
                <input
                  id="settings-retention"
                  type="number"
                  min={1}
                  max={100}
                  value={localBackupStatus?.retention ?? 5}
                  class="w-full h-10 px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none"
                  oninput={async (e) => {
                    const val = Math.max(1, Math.min(100, parseInt(e.currentTarget.value) || 5));
                    try {
                      await api.updateSettings({ local_backup_retention: val });
                      showToast($t('backup.settingsSaved'));
                    } catch (e) {
                      showToast(
                        $t('backup.failedToSave', {
                          message: e instanceof Error ? e.message : 'Unknown error',
                        }),
                        'error',
                      );
                    }
                    refetchLocalStatus();
                  }}
                />
                <p class="text-xs text-bambu-gray-light mt-1">{$t('backup.retentionDescription')}</p>
              </div>
            </div>

            <!-- Output Path -->
            <div>
              <label for="settings-output-path" class="block text-sm text-bambu-gray mb-1">
                {$t('backup.outputPath')}
              </label>
              <input
                id="settings-output-path"
                type="text"
                value={localBackupPath}
                oninput={(e) => (localBackupPath = e.currentTarget.value)}
                class="w-full h-10 px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none"
                onblur={async () => {
                  try {
                    await api.updateSettings({ local_backup_path: localBackupPath });
                    showToast($t('backup.settingsSaved'));
                  } catch (err) {
                    showToast(
                      $t('backup.failedToSave', {
                        message: err instanceof Error ? err.message : 'Unknown error',
                      }),
                      'error',
                    );
                  }
                  refetchLocalStatus();
                  refetchLocalBackups();
                }}
                onkeydown={(e) => {
                  if (e.key === 'Enter') (e.target as HTMLInputElement).blur();
                }}
              />
              <p class="text-xs text-bambu-gray-light mt-1">
                {#if localBackupPath}{$t('backup.outputPathDescription')}{:else}{$t(
                    'backup.defaultPathLabel',
                  )} <code class="text-bambu-gray">{localBackupStatus?.default_path || '...'}</code>{/if}
              </p>
            </div>

            <!-- Status + Run Now -->
            <div class="flex items-center justify-between py-3 border-t border-bambu-dark-tertiary">
              <div class="text-sm">
                {#if localBackupStatus?.last_backup_at}<div class="flex items-center gap-2 text-bambu-gray">
                    <span>{$t('backup.lastBackup')}:</span>
                    <StatusBadge status={localBackupStatus.last_status} />
                    <span>{formatRelativeTime(localBackupStatus.last_backup_at)}</span>
                  </div>{/if}
                {#if localBackupStatus?.next_run}<div class="text-bambu-gray mt-1">
                    <span>{$t('backup.nextBackup')}: </span>
                    <span>{formatDateTime(localBackupStatus.next_run)}</span>
                  </div>{/if}
              </div>
              <Button
                variant="secondary"
                size="sm"
                disabled={localBackupStatus?.is_running || triggerLocalBackupMutation.isPending}
                onclick={() => triggerLocalBackupMutation.mutate()}
              >
                {#if localBackupStatus?.is_running || triggerLocalBackupMutation.isPending}<Loader2
                    class="w-4 h-4 animate-spin"
                  />{:else}<Play class="w-4 h-4" />{/if}
                {localBackupStatus?.is_running ? $t('backup.backupRunning') : $t('backup.runNow')}
              </Button>
            </div>

            <!-- Backup Files List -->
            {#if localBackups && localBackups.length > 0}<div
                class="border-t border-bambu-dark-tertiary pt-3"
              >
                <h3 class="text-sm font-medium text-white mb-2">{$t('backup.backupFiles')}</h3>
                <div class="space-y-1">
                  {#each localBackups as file (file.filename)}
                    <div
                      class="flex items-center justify-between py-1.5 px-2 rounded hover:bg-bambu-dark-tertiary/50 text-sm"
                    >
                      <div class="flex-1 min-w-0">
                        <span class="text-white truncate block">{file.filename}</span>
                        <span class="text-bambu-gray text-xs">
                          {(file.size / 1024 / 1024).toFixed(1)} MB &middot; {formatDateTime(file.created_at)}
                        </span>
                      </div>
                      <div class="flex items-center gap-1 flex-shrink-0">
                        <button
                          class="text-bambu-gray hover:text-bambu-green p-1"
                          title={$t('backup.download')}
                          onclick={async () => {
                            try {
                              const { blob, filename: fname } = await api.downloadLocalBackup(file.filename);
                              const url = URL.createObjectURL(blob);
                              const a = document.createElement('a');
                              a.href = url;
                              a.download = fname;
                              a.click();
                              URL.revokeObjectURL(url);
                            } catch {
                              showToast($t('backup.scheduledBackupFailed'), 'error');
                            }
                          }}
                        >
                          <Download class="w-3.5 h-3.5" />
                        </button>
                        <button
                          class="text-bambu-gray hover:text-yellow-600 dark:hover:text-yellow-400 p-1"
                          title={$t('backup.restore')}
                          onclick={() => (restoreConfirmFile = file.filename)}
                        >
                          <RotateCcw class="w-3.5 h-3.5" />
                        </button>
                        <button
                          class="text-bambu-gray hover:text-red-600 dark:hover:text-red-400 p-1"
                          onclick={() => (deleteConfirmFile = file.filename)}
                          title={$t('backup.deleteBackup')}
                        >
                          <Trash2 class="w-3.5 h-3.5" />
                        </button>
                      </div>
                    </div>
                  {/each}
                </div>
              </div>{/if}
            {#if localBackups && localBackups.length === 0}<p
                class="text-sm text-bambu-gray text-center py-3 border-t border-bambu-dark-tertiary"
              >
                {$t('backup.noScheduledBackups')}
              </p>{/if}
          {/if}
        </CardContent>
      </Card>
    </div>

    <!-- Delete Backup Confirmation Modal -->
    {#if deleteConfirmFile}<ConfirmModal
        title={$t('backup.deleteBackup')}
        message={$t('backup.deleteBackupConfirm')}
        confirmText={$t('backup.deleteBackup')}
        variant="danger"
        onConfirm={() => deleteConfirmFile && deleteLocalBackupMutation.mutate(deleteConfirmFile)}
        onCancel={() => (deleteConfirmFile = null)}
      />{/if}

    <!-- Restore from Scheduled Backup Confirmation Modal -->
    {#if restoreConfirmFile}<ConfirmModal
        title={$t('backup.restoreConfirmTitle')}
        message={$t('backup.restoreConfirmMessage', { filename: restoreConfirmFile })}
        confirmText={$t('backup.restoreConfirmButton')}
        variant="danger"
        onConfirm={() => restoreConfirmFile && restoreLocalBackupMutation.mutate(restoreConfirmFile)}
        onCancel={() => (restoreConfirmFile = null)}
      />{/if}

    <!-- Restore Confirmation Modal -->
    {#if showRestoreConfirm && restoreFile}<ConfirmModal
        title={$t('backup.restoreConfirmTitle')}
        message={$t('backup.restoreConfirmMessage', { filename: restoreFile.name })}
        confirmText={$t('backup.restoreConfirmButton')}
        variant="danger"
        onConfirm={async () => {
          showRestoreConfirm = false;
          isRestoring = true;
          restoreResult = null;
          try {
            operationStatus = $t('backup.uploadingFile');
            if (!restoreFile) return;
            const result = await api.importBackup(restoreFile);
            restoreResult = result;
            if (result.success) {
              showToast($t('backup.restoreComplete'), 'success');
            } else {
              showToast(result.message, 'error');
            }
          } catch (e) {
            const message = e instanceof Error ? e.message : $t('backup.failedToRestore');
            restoreResult = { success: false, message };
            showToast(message, 'error');
          } finally {
            isRestoring = false;
            operationStatus = '';
            restoreFile = null;
          }
        }}
        onCancel={() => {
          showRestoreConfirm = false;
          restoreFile = null;
        }}
      />{/if}

    <!-- Blocking overlay during backup/restore operations -->
    {#if isExporting || isRestoring}<div
        class="fixed inset-0 bg-black/80 flex items-center justify-center z-[100]"
      >
        <div
          class="bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-xl p-8 max-w-md w-full mx-4 text-center"
        >
          <div class="flex justify-center mb-4">
            <div class="relative">
              <div class="w-16 h-16 border-4 border-bambu-dark-tertiary rounded-full"></div>
              <div
                class="w-16 h-16 border-4 border-bambu-green border-t-transparent rounded-full absolute inset-0 animate-spin"
              ></div>
            </div>
          </div>
          <h3 class="text-xl font-semibold text-white mb-2">
            {isExporting ? $t('backup.creatingBackup') : $t('backup.restoringBackup')}
          </h3>
          <p class="text-bambu-gray mb-4">
            {operationStatus || (isExporting ? $t('backup.preparing') : $t('backup.processing'))}
          </p>
          <div
            class="p-3 rounded-lg bg-yellow-50 dark:bg-yellow-500/10 border border-yellow-300 dark:border-yellow-500/30"
          >
            <div class="flex items-start gap-2 text-sm">
              <AlertTriangle class="w-4 h-4 text-yellow-600 dark:text-yellow-400 mt-0.5 flex-shrink-0" />
              <p class="text-yellow-800 dark:text-yellow-200 text-left">
                {$t('backup.doNotClosePage')}
              </p>
            </div>
          </div>
        </div>
      </div>{/if}
  </div>
{/if}
