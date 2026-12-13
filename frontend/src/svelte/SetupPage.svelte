<script lang="ts">
  import { Info } from '@lucide/svelte';
  import { checkPasswordComplexity } from '../utils/password';
  import { api } from '../api/client';
  import { t } from './i18n';
  import { refreshAuth } from './auth.svelte';
  import { showToast } from './toast.svelte';
  import { theme } from './theme.svelte';
  import { navigate } from './router';

  let saving = $state(false);
  let authEnabled = $state(false);
  let adminUsername = $state('');
  let adminPassword = $state('');
  let confirmPassword = $state('');

  async function handleSubmit(event: SubmitEvent) {
    event.preventDefault();
    if (saving) return;
    if (authEnabled && (adminUsername || adminPassword)) {
      if (!adminUsername || !adminPassword) return showToast($t('setup.toast.enterBothCredentials'), 'error');
      if (adminPassword !== confirmPassword) return showToast($t('setup.toast.passwordsDoNotMatch'), 'error');
      if (checkPasswordComplexity(adminPassword)) return showToast($t('settings.passwordRequirements'), 'error');
    }
    saving = true;
    try {
      const result = await api.setupAuth({
        auth_enabled: authEnabled,
        admin_username: authEnabled ? adminUsername : undefined,
        admin_password: authEnabled ? adminPassword : undefined,
      });
      await refreshAuth();
      const message = result.auth_enabled
        ? result.admin_created
          ? 'setup.toast.authEnabledAdminCreated'
          : 'setup.toast.authEnabledExistingAdmins'
        : 'setup.toast.setupCompleted';
      showToast($t(message));
      navigate(result.auth_enabled ? '/login' : '/', true);
    } catch (error) {
      showToast(error instanceof Error ? error.message : $t('common.errorLoading'), 'error');
    } finally {
      saving = false;
    }
  }
</script>

<div class="min-h-screen flex items-center justify-center bg-bambu-dark p-4">
  <div
    class="max-w-md w-full space-y-8 p-8 bg-gradient-to-br from-bambu-card to-bambu-dark-secondary rounded-xl border border-bambu-dark-tertiary shadow-lg"
  >
    <div class="text-center">
      <div class="flex items-center justify-center mb-6">
        <img src={theme.wordmark} alt="LayerCove" class="h-16" />
      </div>
      <h2 class="text-3xl font-bold text-white">
        {$t('setup.title')}
      </h2>
      <p class="mt-2 text-sm text-bambu-gray">
        {$t('setup.subtitle')}
      </p>
    </div>

    <form class="mt-8 space-y-6" onsubmit={handleSubmit}>
      <div class="space-y-4">
        <div
          class="flex items-center p-4 bg-bambu-dark-secondary/50 rounded-lg border border-bambu-dark-tertiary"
        >
          <input
            id="auth-enabled"
            type="checkbox"
            bind:checked={authEnabled}
            class="h-4 w-4 text-bambu-green focus:ring-bambu-green border-bambu-dark-tertiary rounded bg-bambu-dark-secondary"
          />
          <label for="auth-enabled" class="ml-3 block text-sm font-medium text-white">
            {$t('setup.enableAuth')}
          </label>
        </div>

        {#if authEnabled}
          <div class="space-y-4 mt-4">
            <div class="p-3 bg-bambu-dark-secondary/50 border border-bambu-dark-tertiary rounded-lg">
              <div class="flex items-start gap-2">
                <Info class="w-4 h-4 text-bambu-green mt-0.5 flex-shrink-0" />
                <div class="text-sm text-bambu-gray">
                  <p class="text-white font-medium mb-1">{$t('setup.adminAccount')}</p>
                  <p>
                    {$t('setup.adminAccountDesc')}
                  </p>
                </div>
              </div>
            </div>

            <div>
              <label for="admin-username" class="block text-sm font-medium text-white mb-2">
                {$t('setup.adminUsername')}
                <span class="text-bambu-gray text-xs">{$t('setup.optionalIfAdminExists')}</span>
              </label>
              <input
                id="admin-username"
                type="text"
                bind:value={adminUsername}
                class="block w-full px-4 py-3 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg text-white placeholder-bambu-gray focus:outline-none focus:ring-2 focus:ring-bambu-green/50 focus:border-bambu-green transition-colors"
                placeholder={$t('setup.adminUsernamePlaceholder')}
                autocomplete="username"
              />
            </div>

            <div>
              <label for="admin-password" class="block text-sm font-medium text-white mb-2">
                {$t('setup.adminPassword')}
                <span class="text-bambu-gray text-xs">{$t('setup.optionalIfAdminExists')}</span>
              </label>
              <input
                id="admin-password"
                type="password"
                bind:value={adminPassword}
                class="block w-full px-4 py-3 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg text-white placeholder-bambu-gray focus:outline-none focus:ring-2 focus:ring-bambu-green/50 focus:border-bambu-green transition-colors"
                placeholder={$t('setup.adminPasswordPlaceholder')}
                minlength={8}
                autocomplete="new-password"
              />
            </div>

            <p class="text-xs text-bambu-gray">{$t('settings.passwordRequirements')}</p>
            {#if adminPassword}
              <div>
                <label for="confirm-password" class="block text-sm font-medium text-white mb-2">
                  {$t('setup.confirmPassword')}
                </label>
                <input
                  id="confirm-password"
                  type="password"
                  bind:value={confirmPassword}
                  class="block w-full px-4 py-3 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg text-white placeholder-bambu-gray focus:outline-none focus:ring-2 focus:ring-bambu-green/50 focus:border-bambu-green transition-colors"
                  placeholder={$t('setup.confirmPasswordPlaceholder')}
                  minlength={8}
                  autocomplete="new-password"
                />
              </div>
            {/if}
          </div>
        {/if}
      </div>

      <div>
        <button
          type="submit"
          disabled={saving}
          class="w-full flex justify-center py-3 px-4 bg-bambu-green hover:bg-bambu-green-light text-white font-medium rounded-lg shadow-lg shadow-bambu-green/20 hover:shadow-bambu-green/30 focus:outline-none focus:ring-2 focus:ring-bambu-green/50 focus:ring-offset-2 focus:ring-offset-bambu-dark-secondary transition-all disabled:opacity-50 disabled:cursor-not-allowed disabled:hover:bg-bambu-green"
        >
          {saving ? $t('setup.settingUp') : $t('setup.completeSetup')}
        </button>
      </div>
    </form>
  </div>
</div>
