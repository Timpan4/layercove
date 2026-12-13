<script lang="ts">
  import { Bell, CheckCircle2, Loader2, Mail, Save } from '@lucide/svelte';
  import { api } from '../../api/client';
  import Button from '../Button.svelte';
  import Card from './settings/Card.svelte';
  import CardContent from './settings/CardContent.svelte';
  import CardHeader from './settings/CardHeader.svelte';
  import { t } from '../i18n';
  import { showToast } from '../toast.svelte';
  import { navigate } from '../router';
  import { auth } from '../auth.svelte';
  import { queryClient, createQuery, createMutation as mutation } from './inventory/query.svelte';

  const user = $derived(auth.user);

  let notifyPrintStart = $state(true);

  let notifyPrintComplete = $state(true);

  let notifyPrintFailed = $state(true);

  let notifyPrintStopped = $state(true);

  let isDirty = $state(false);

  // Check advanced auth status - redirect if disabled
  const advancedAuthStatusRequest = createQuery(() => ({
    queryKey: ['advancedAuthStatus'],
    queryFn: api.getAdvancedAuthStatus,
    staleTime: 5 * 60 * 1000, // 5 minutes
  }));
  const { data: advancedAuthStatus, isLoading: isAdvancedAuthLoading } = $derived(
    advancedAuthStatusRequest.current,
  );

  const settingsRequest = createQuery(() => ({
    queryKey: ['settings'],
    queryFn: api.getSettings,
    staleTime: 5 * 60 * 1000,
  }));
  const { data: settings, isLoading: isSettingsLoading } = $derived(settingsRequest.current);

  // Fetch current preferences
  const preferencesRequest = createQuery(() => ({
    queryKey: ['user-email-preferences'],
    queryFn: () => api.getUserEmailPreferences(),
  }));
  const { data: preferences, isLoading } = $derived(preferencesRequest.current);

  // Redirect to settings if Advanced Auth is disabled
  $effect(() => {
    if (
      (advancedAuthStatus && !advancedAuthStatus.advanced_auth_enabled) ||
      (settings && !settings.user_notifications_enabled)
    ) {
      navigate('/settings', true);
    }
  });

  // Populate form when preferences load
  $effect(() => {
    if (preferences && !isDirty) {
      notifyPrintStart = preferences.notify_print_start;
      notifyPrintComplete = preferences.notify_print_complete;
      notifyPrintFailed = preferences.notify_print_failed;
      notifyPrintStopped = preferences.notify_print_stopped;
    }
  });

  // Save preferences
  const saveMutation = mutation({
    mutationFn: () =>
      api.updateUserEmailPreferences({
        notify_print_start: notifyPrintStart,
        notify_print_complete: notifyPrintComplete,
        notify_print_failed: notifyPrintFailed,
        notify_print_stopped: notifyPrintStopped,
      }),
    onSuccess: (saved) => {
      queryClient.setQueryData(['user-email-preferences'], saved);
      queryClient.invalidateQueries({ queryKey: ['user-email-preferences'] });
      isDirty = false;
      showToast($t('notifications.userEmail.saveSuccess'), 'success');
    },
    onError: (err: Error) => {
      showToast(err.message || $t('notifications.userEmail.saveError'), 'error');
    },
  });
</script>

{#if preferencesRequest.current.isError && !preferencesRequest.current.data}
  <div role="alert" class="p-3 text-sm">
    {preferencesRequest.current.error.message}
    <button class="ml-2 underline" onclick={() => preferencesRequest.current.refetch()}>{$t('common.retry')}</button>
  </div>
{:else if isLoading || isAdvancedAuthLoading || isSettingsLoading}
  <div class="flex items-center justify-center h-64">
    <Loader2 class="w-8 h-8 animate-spin text-bambu-green" />
  </div>
{:else}
  <div class="p-4 md:p-6 max-w-2xl mx-auto">
    <div class="flex items-center gap-3 mb-6">
      <Bell class="w-7 h-7 text-bambu-green" />
      <h1 class="text-2xl font-bold text-white">{$t('notifications.userEmail.title')}</h1>
    </div>

    <!-- Info card -->
    <Card className="mb-6 border-blue-300 bg-blue-50 dark:border-blue-500/30 dark:bg-blue-500/5">
      <CardContent className="py-4">
        <div class="flex items-start gap-3">
          <div
            class="w-10 h-10 rounded-full flex items-center justify-center bg-blue-100 dark:bg-blue-500/20 flex-shrink-0"
          >
            <Mail class="w-5 h-5 text-blue-600 dark:text-blue-400" />
          </div>
          <div>
            <h3 class="text-white font-medium">{$t('notifications.userEmail.emailNotifications')}</h3>
            <p class="text-sm text-bambu-gray mt-1">
              {$t('notifications.userEmail.emailNotificationsDesc')}
            </p>
            {#if user?.email}<p class="text-sm text-blue-700 dark:text-blue-400 mt-2">
                {$t('notifications.userEmail.sendingTo')}: <strong>{user.email}</strong>
              </p>{:else}<p class="text-sm text-yellow-700 dark:text-yellow-400 mt-2">
                {$t('notifications.userEmail.noEmailWarning')}
              </p>{/if}
          </div>
        </div>
      </CardContent>
    </Card>

    <!-- Preferences card -->
    <Card className="mb-6">
      <CardHeader>
        <h2 class="text-lg font-semibold text-white">
          {$t('notifications.userEmail.printJobNotifications')}
        </h2>
        <p class="text-sm text-bambu-gray mt-1">{$t('notifications.userEmail.printJobNotificationsDesc')}</p>
      </CardHeader>
      <CardContent className="space-y-4">
        <!-- Print Job Starts -->
        <div class="flex items-center justify-between p-4 bg-bambu-dark rounded-lg">
          <div class="flex items-center gap-3">
            <div
              class={`w-10 h-10 rounded-full flex items-center justify-center ${notifyPrintStart ? 'bg-bambu-green/20' : 'bg-bambu-dark-tertiary'}`}
            >
              <CheckCircle2 class={`w-5 h-5 ${notifyPrintStart ? 'text-bambu-green' : 'text-bambu-gray'}`} />
            </div>
            <div>
              <p class="text-white font-medium">{$t('notifications.userEmail.printJobStarts')}</p>
              <p class="text-sm text-bambu-gray">{$t('notifications.userEmail.printJobStartsDesc')}</p>
            </div>
          </div>
          <button
            onclick={() => {
              notifyPrintStart = !notifyPrintStart;
              isDirty = true;
            }}
            class={`relative inline-flex h-6 w-11 items-center rounded-full transition-colors focus:outline-none focus:ring-2 focus:ring-bambu-green focus:ring-offset-2 focus:ring-offset-bambu-dark ${
              notifyPrintStart ? 'bg-bambu-green' : 'bg-bambu-dark-tertiary'
            }`}
            role="switch" disabled={saveMutation.isPending}
            aria-label={$t('notifications.userEmail.printJobStarts')}
            aria-checked={notifyPrintStart}
          >
            <span
              class={`inline-block h-4 w-4 transform rounded-full bg-white transition-transform ${
                notifyPrintStart ? 'translate-x-6' : 'translate-x-1'
              }`}
            ></span>
          </button>
        </div>

        <!-- Print Job Finishes -->
        <div class="flex items-center justify-between p-4 bg-bambu-dark rounded-lg">
          <div class="flex items-center gap-3">
            <div
              class={`w-10 h-10 rounded-full flex items-center justify-center ${notifyPrintComplete ? 'bg-bambu-green/20' : 'bg-bambu-dark-tertiary'}`}
            >
              <CheckCircle2
                class={`w-5 h-5 ${notifyPrintComplete ? 'text-bambu-green' : 'text-bambu-gray'}`}
              />
            </div>
            <div>
              <p class="text-white font-medium">{$t('notifications.userEmail.printJobFinishes')}</p>
              <p class="text-sm text-bambu-gray">{$t('notifications.userEmail.printJobFinishesDesc')}</p>
            </div>
          </div>
          <button
            onclick={() => {
              notifyPrintComplete = !notifyPrintComplete;
              isDirty = true;
            }}
            class={`relative inline-flex h-6 w-11 items-center rounded-full transition-colors focus:outline-none focus:ring-2 focus:ring-bambu-green focus:ring-offset-2 focus:ring-offset-bambu-dark ${
              notifyPrintComplete ? 'bg-bambu-green' : 'bg-bambu-dark-tertiary'
            }`}
            role="switch" disabled={saveMutation.isPending}
            aria-label={$t('notifications.userEmail.printJobFinishes')}
            aria-checked={notifyPrintComplete}
          >
            <span
              class={`inline-block h-4 w-4 transform rounded-full bg-white transition-transform ${
                notifyPrintComplete ? 'translate-x-6' : 'translate-x-1'
              }`}
            ></span>
          </button>
        </div>

        <!-- Print Errors -->
        <div class="flex items-center justify-between p-4 bg-bambu-dark rounded-lg">
          <div class="flex items-center gap-3">
            <div
              class={`w-10 h-10 rounded-full flex items-center justify-center ${notifyPrintFailed ? 'bg-bambu-green/20' : 'bg-bambu-dark-tertiary'}`}
            >
              <CheckCircle2 class={`w-5 h-5 ${notifyPrintFailed ? 'text-bambu-green' : 'text-bambu-gray'}`} />
            </div>
            <div>
              <p class="text-white font-medium">{$t('notifications.userEmail.printErrors')}</p>
              <p class="text-sm text-bambu-gray">{$t('notifications.userEmail.printErrorsDesc')}</p>
            </div>
          </div>
          <button
            onclick={() => {
              notifyPrintFailed = !notifyPrintFailed;
              isDirty = true;
            }}
            class={`relative inline-flex h-6 w-11 items-center rounded-full transition-colors focus:outline-none focus:ring-2 focus:ring-bambu-green focus:ring-offset-2 focus:ring-offset-bambu-dark ${
              notifyPrintFailed ? 'bg-bambu-green' : 'bg-bambu-dark-tertiary'
            }`}
            role="switch" disabled={saveMutation.isPending}
            aria-label={$t('notifications.userEmail.printErrors')}
            aria-checked={notifyPrintFailed}
          >
            <span
              class={`inline-block h-4 w-4 transform rounded-full bg-white transition-transform ${
                notifyPrintFailed ? 'translate-x-6' : 'translate-x-1'
              }`}
            ></span>
          </button>
        </div>

        <!-- Print Job Stops -->
        <div class="flex items-center justify-between p-4 bg-bambu-dark rounded-lg">
          <div class="flex items-center gap-3">
            <div
              class={`w-10 h-10 rounded-full flex items-center justify-center ${notifyPrintStopped ? 'bg-bambu-green/20' : 'bg-bambu-dark-tertiary'}`}
            >
              <CheckCircle2
                class={`w-5 h-5 ${notifyPrintStopped ? 'text-bambu-green' : 'text-bambu-gray'}`}
              />
            </div>
            <div>
              <p class="text-white font-medium">{$t('notifications.userEmail.printJobStops')}</p>
              <p class="text-sm text-bambu-gray">{$t('notifications.userEmail.printJobStopsDesc')}</p>
            </div>
          </div>
          <button
            onclick={() => {
              notifyPrintStopped = !notifyPrintStopped;
              isDirty = true;
            }}
            class={`relative inline-flex h-6 w-11 items-center rounded-full transition-colors focus:outline-none focus:ring-2 focus:ring-bambu-green focus:ring-offset-2 focus:ring-offset-bambu-dark ${
              notifyPrintStopped ? 'bg-bambu-green' : 'bg-bambu-dark-tertiary'
            }`}
            role="switch" disabled={saveMutation.isPending}
            aria-label={$t('notifications.userEmail.printJobStops')}
            aria-checked={notifyPrintStopped}
          >
            <span
              class={`inline-block h-4 w-4 transform rounded-full bg-white transition-transform ${
                notifyPrintStopped ? 'translate-x-6' : 'translate-x-1'
              }`}
            ></span>
          </button>
        </div>
      </CardContent>
    </Card>

    <!-- Save button -->
    <div class="flex justify-end">
      <Button
        onclick={() => saveMutation.mutate()}
        disabled={!isDirty || saveMutation.isPending || !user?.email}
      >
        {#if saveMutation.isPending}
          <Loader2 class="w-4 h-4 animate-spin" />
          {$t('common.saving')}
        {:else}
          <Save class="w-4 h-4" />
          {$t('common.save')}
        {/if}
      </Button>
    </div>
  </div>
{/if}
