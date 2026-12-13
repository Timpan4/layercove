<script lang="ts">
  import { Mail, Send, Lock, Unlock, AlertTriangle, CheckCircle, Loader2 } from '@lucide/svelte';
  import { api } from '../../../api/client';
  import { type SMTPSettings, type TestSMTPRequest } from '../../../api/client';
  import Card from './Card.svelte';
  import CardContent from './CardContent.svelte';
  import CardHeader from './CardHeader.svelte';
  import Button from '../../Button.svelte';
  import { t } from '../../i18n';
  import { showToast } from '../../toast.svelte';
  import { auth } from '../../auth.svelte';
  import { queryClient, createQuery, createMutation as mutation } from '../inventory/query.svelte';

  const SECURITY_PORT_MAP: Record<string, number> = {
    starttls: 587,
    ssl: 465,
    none: 25,
  };

  const PORT_SECURITY_MAP: Record<number, string> = {
    587: 'starttls',
    465: 'ssl',
    25: 'none',
  };

  let smtpSettings = $state.raw<SMTPSettings>({
    smtp_host: '',
    smtp_port: 587,
    smtp_username: '',
    smtp_password: '',
    smtp_security: 'starttls',
    smtp_auth_enabled: true,
    smtp_from_email: '',
    smtp_from_name: 'BamBuddy',
  });

  let testEmail = $state('');

  // Fetch SMTP settings
  const existingSettingsRequest = createQuery(() => ({
    queryKey: ['smtpSettings'],
    queryFn: () => api.getSMTPSettings(),
  }));
  const { data: existingSettings, isLoading } = $derived(existingSettingsRequest.current);

  // Fetch global auth status
  const authEnabled = $derived(auth.authEnabled);

  // Fetch advanced auth status
  const advancedAuthStatusRequest = createQuery(() => ({
    queryKey: ['advancedAuthStatus'],
    queryFn: () => api.getAdvancedAuthStatus(),
  }));
  const { data: advancedAuthStatus } = $derived(advancedAuthStatusRequest.current);

  // Load existing settings when fetched
  $effect(() => {
    if (existingSettings) {
      smtpSettings = {
        ...existingSettings,
        smtp_password: '', // Never show password
      };
    }
  });

  const handleSecurityChange = (security: 'starttls' | 'ssl' | 'none') => {
    smtpSettings = {
      ...smtpSettings,
      smtp_security: security,
      smtp_port: SECURITY_PORT_MAP[security],
    };
  };

  const handlePortChange = (port: number) => {
    const matchedSecurity = PORT_SECURITY_MAP[port];
    smtpSettings = {
      ...smtpSettings,
      smtp_port: port,
      ...(matchedSecurity ? { smtp_security: matchedSecurity as 'starttls' | 'ssl' | 'none' } : {}),
    };
  };

  const handleAuthChange = (enabled: boolean) => {
    smtpSettings = {
      ...smtpSettings,
      smtp_auth_enabled: enabled,
      ...(!enabled ? { smtp_username: '', smtp_password: '' } : {}),
    };
  };

  // Save SMTP settings
  const saveMutation = mutation({
    mutationFn: (settings: SMTPSettings) => api.saveSMTPSettings(settings),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['smtpSettings'] });
      queryClient.invalidateQueries({ queryKey: ['advancedAuthStatus'] });
      showToast($t('settings.email.success.settingsSaved'), 'success');
    },
    onError: (error: Error) => {
      showToast(error.message, 'error');
    },
  });

  // Test SMTP connection
  const testMutation = mutation({
    mutationFn: (request: TestSMTPRequest) => api.testSMTP(request),
    onSuccess: (data) => {
      showToast(data.message, data.success ? 'success' : 'error');
    },
    onError: (error: Error) => {
      showToast(error.message, 'error');
    },
  });

  // Toggle advanced auth
  const toggleAdvancedAuthMutation = mutation({
    mutationFn: (enabled: boolean) => (enabled ? api.enableAdvancedAuth() : api.disableAdvancedAuth()),
    onSuccess: (data) => {
      queryClient.invalidateQueries({ queryKey: ['advancedAuthStatus'] });
      showToast(data.message, 'success');
    },
    onError: (error: Error) => {
      showToast(error.message, 'error');
    },
  });

  const handleSave = () => {
    // Validate required fields
    if (!smtpSettings.smtp_host || !smtpSettings.smtp_from_email) {
      showToast($t('settings.email.errors.requiredFields'), 'error');
      return;
    }
    // Validate auth fields when authentication is enabled
    if (smtpSettings.smtp_auth_enabled && !smtpSettings.smtp_username) {
      showToast($t('settings.email.errors.usernameRequired'), 'error');
      return;
    }
    saveMutation.mutate(smtpSettings);
  };

  const canTest = $derived(!!existingSettings && !saveMutation.isPending &&
    JSON.stringify(smtpSettings) === JSON.stringify({ ...existingSettings, smtp_password: '' }));

  const handleTest = () => {
    if (!canTest) return;
    if (!testEmail) {
      showToast($t('settings.email.errors.enterTestEmail'), 'error');
      return;
    }
    testMutation.mutate({
      test_recipient: testEmail,
    });
  };

  const handleToggleAdvancedAuth = () => {
    if (!authEnabled) {
      showToast($t('settings.email.errors.enableAuthFirst'), 'error');
      return;
    }
    if (!advancedAuthStatus?.advanced_auth_enabled && !advancedAuthStatus?.smtp_configured) {
      showToast($t('settings.email.errors.configureSmtpFirst'), 'error');
      return;
    }
    toggleAdvancedAuthMutation.mutate(!advancedAuthStatus?.advanced_auth_enabled);
  };

  const advancedEnabled = $derived(advancedAuthStatus?.advanced_auth_enabled ?? false);

  const inputClasses =
    'w-full px-3 py-2 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg text-white placeholder-bambu-gray focus:outline-none focus:ring-2 focus:ring-bambu-green/50 focus:border-bambu-green transition-colors';

  const disabledInputClasses =
    'w-full px-3 py-2 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg text-white/40 placeholder-bambu-gray/40 cursor-not-allowed';
</script>

{#if isLoading}
  <div class="flex items-center justify-center p-12">
    <Loader2 class="w-8 h-8 animate-spin text-bambu-green" />
  </div>
{:else}
  <div class="space-y-3">
    <!-- Advanced Authentication Toggle - Always visible -->
    <Card id="card-email-advanced-auth">
      <CardHeader>
        <div class="flex items-center justify-between">
          <div class="flex items-center gap-2">
            <Mail class="w-5 h-5 text-bambu-green" />
            <h2 class="text-lg font-semibold text-white">
              {$t('settings.email.advancedAuth') || 'Advanced Authentication'}
            </h2>
          </div>
          <Button
            onclick={handleToggleAdvancedAuth}
            disabled={toggleAdvancedAuthMutation.isPending}
            variant={advancedEnabled ? 'danger' : 'primary'}
          >
            {#if advancedEnabled}
              <Unlock class="w-4 h-4" />
              {$t('settings.email.disable') || 'Disable'}
            {:else}
              <Lock class="w-4 h-4" />
              {$t('settings.email.enable') || 'Enable'}
            {/if}
          </Button>
        </div>
      </CardHeader>
      <CardContent>
        <div class="space-y-3">
          {#if advancedEnabled}<div
              class="bg-green-50 dark:bg-green-500/10 border border-green-300 dark:border-green-500/30 rounded-lg p-4"
            >
              <div class="flex items-start gap-3">
                <CheckCircle class="w-5 h-5 text-green-600 dark:text-green-400 mt-0.5 flex-shrink-0" />
                <div class="space-y-2">
                  <p class="text-white font-medium">
                    {$t('settings.email.advancedAuthEnabled') || 'Advanced Authentication is enabled'}
                  </p>
                  <ul class="text-sm text-green-700 dark:text-green-300 space-y-1 list-disc list-inside">
                    <li>
                      {$t('settings.email.feature1') ||
                        'Passwords are auto-generated and emailed to new users'}
                    </li>
                    <li>{$t('settings.email.feature2') || 'Users can login with username or email'}</li>
                    <li>{$t('settings.email.feature3') || 'Forgot password feature is available'}</li>
                    <li>{$t('settings.email.feature4') || 'Admins can reset user passwords via email'}</li>
                  </ul>
                </div>
              </div>
            </div>{:else}<div
              class="bg-yellow-50 dark:bg-yellow-500/10 border border-yellow-300 dark:border-yellow-500/30 rounded-lg p-4"
            >
              <div class="flex items-start gap-3">
                <AlertTriangle class="w-5 h-5 text-yellow-600 dark:text-yellow-400 mt-0.5 flex-shrink-0" />
                <div class="space-y-2">
                  <p class="text-white font-medium">
                    {$t('settings.email.advancedAuthDisabled') || 'Advanced Authentication is disabled'}
                  </p>
                  <p class="text-sm text-yellow-700 dark:text-yellow-300">
                    {$t('settings.email.advancedAuthDisabledDesc') ||
                      'Enable advanced authentication to activate email-based features for user management.'}
                  </p>
                </div>
              </div>
            </div>{/if}
        </div>
      </CardContent>
    </Card>

    <!-- SMTP Config + Test SMTP side-by-side on lg+ -->
    <div class="grid grid-cols-1 lg:grid-cols-3 gap-4">
      <div class="lg:col-span-2">
        <Card id="card-smtp-config">
          <CardHeader>
            <h2 class="text-lg font-semibold text-white">
              {$t('settings.email.smtpSettings') || 'SMTP Configuration'}
            </h2>
          </CardHeader>
          <CardContent>
            <div class="space-y-3">
              <!-- Authentication - at the top -->
              <div>
                <label for="smtp-auth-enabled" class="block text-sm font-medium text-white mb-1">
                  {$t('settings.email.authentication') || 'Authentication'}
                </label>
                <select
                  id="smtp-auth-enabled"
                  value={smtpSettings.smtp_auth_enabled ? 'true' : 'false'}
                  onchange={(e) => handleAuthChange(e.currentTarget.value === 'true')}
                  class={inputClasses}
                >
                  <option value="true">{$t('settings.email.authOptions.enabled')}</option>
                  <option value="false">{$t('settings.email.authOptions.disabled')}</option>
                </select>
              </div>

              <!-- Username / Password - dimmed when auth disabled -->
              <div
                class={`grid grid-cols-1 md:grid-cols-2 gap-4 transition-opacity ${!smtpSettings.smtp_auth_enabled ? 'opacity-40 pointer-events-none' : ''}`}
              >
                <div>
                  <label for="smtp-username" class="block text-sm font-medium text-white mb-1">
                    {$t('settings.email.username') || 'Username'}
                  </label>
                  <input
                    id="smtp-username"
                    type="text"
                    value={smtpSettings.smtp_username || ''}
                    oninput={(e) =>
                      (smtpSettings = { ...smtpSettings, smtp_username: e.currentTarget.value })}
                    placeholder="your.email@gmail.com"
                    disabled={!smtpSettings.smtp_auth_enabled}
                    class={smtpSettings.smtp_auth_enabled ? inputClasses : disabledInputClasses}
                  />
                </div>
                <div>
                  <label for="smtp-password" class="block text-sm font-medium text-white mb-1">
                    {$t('settings.email.password') || 'Password'}
                  </label>
                  <input
                    id="smtp-password"
                    type="password"
                    value={smtpSettings.smtp_password || ''}
                    oninput={(e) =>
                      (smtpSettings = { ...smtpSettings, smtp_password: e.currentTarget.value })}
                    placeholder={existingSettings ? '••••••••' : 'App password'}
                    disabled={!smtpSettings.smtp_auth_enabled}
                    class={smtpSettings.smtp_auth_enabled ? inputClasses : disabledInputClasses}
                  />
                </div>
              </div>

              <!-- SMTP Server / Port -->
              <div class="grid grid-cols-1 md:grid-cols-2 gap-4">
                <div>
                  <label for="smtp-host" class="block text-sm font-medium text-white mb-1">
                    {$t('settings.email.smtpHost') || 'SMTP Server'} *
                  </label>
                  <input
                    id="smtp-host"
                    type="text"
                    value={smtpSettings.smtp_host}
                    oninput={(e) => (smtpSettings = { ...smtpSettings, smtp_host: e.currentTarget.value })}
                    placeholder="smtp.gmail.com"
                    class={inputClasses}
                  />
                </div>
                <div>
                  <label for="smtp-port" class="block text-sm font-medium text-white mb-1">
                    {$t('settings.email.smtpPort') || 'SMTP Port'}
                  </label>
                  <input
                    id="smtp-port"
                    type="number"
                    value={smtpSettings.smtp_port}
                    oninput={(e) => handlePortChange(parseInt(e.currentTarget.value) || 587)}
                    placeholder="587"
                    class={inputClasses}
                  />
                </div>
              </div>

              <!-- Security -->
              <div>
                <label for="smtp-security" class="block text-sm font-medium text-white mb-1">
                  {$t('settings.email.security') || 'Security'}
                </label>
                <select
                  id="smtp-security"
                  value={smtpSettings.smtp_security}
                  onchange={(e) => handleSecurityChange(e.currentTarget.value as 'starttls' | 'ssl' | 'none')}
                  class={inputClasses}
                >
                  <option value="starttls">{$t('settings.email.securityOptions.starttls')}</option>
                  <option value="ssl">{$t('settings.email.securityOptions.ssl')}</option>
                  <option value="none">{$t('settings.email.securityOptions.none')}</option>
                </select>
              </div>

              <!-- From Email / Name -->
              <div class="grid grid-cols-1 md:grid-cols-2 gap-4">
                <div>
                  <label for="smtp-from-email" class="block text-sm font-medium text-white mb-1">
                    {$t('settings.email.fromEmail') || 'From Email'} *
                  </label>
                  <input
                    id="smtp-from-email"
                    type="email"
                    value={smtpSettings.smtp_from_email}
                    oninput={(e) =>
                      (smtpSettings = { ...smtpSettings, smtp_from_email: e.currentTarget.value })}
                    placeholder="your@email.com"
                    class={inputClasses}
                  />
                </div>
                <div>
                  <label for="smtp-from-name" class="block text-sm font-medium text-white mb-1">
                    {$t('settings.email.fromName') || 'From Name'}
                  </label>
                  <input
                    id="smtp-from-name"
                    type="text"
                    value={smtpSettings.smtp_from_name}
                    oninput={(e) =>
                      (smtpSettings = { ...smtpSettings, smtp_from_name: e.currentTarget.value })}
                    placeholder="BamBuddy"
                    class={inputClasses}
                  />
                </div>
              </div>

              <div class="flex gap-2">
                <Button onclick={handleSave} disabled={saveMutation.isPending} class="flex-1">
                  {#if saveMutation.isPending}
                    <Loader2 class="w-4 h-4 animate-spin" />
                    {$t('settings.email.saving') || 'Saving...'}
                  {:else}{$t('settings.email.save') || 'Save Settings'}{/if}
                </Button>
              </div>
            </div>
          </CardContent>
        </Card>
      </div>

      <!-- Test SMTP -->
      <div>
        <Card id="card-email-test">
          <CardHeader>
            <h2 class="text-lg font-semibold text-white">
              {$t('settings.email.testConnection') || 'Test SMTP Connection'}
            </h2>
          </CardHeader>
          <CardContent>
            <div class="space-y-3">
              <div>
                <label for="smtp-test-recipient" class="block text-sm font-medium text-white mb-1">
                  {$t('settings.email.testRecipient') || 'Test Recipient Email'}
                </label>
                <input
                  id="smtp-test-recipient"
                  type="email"
                  value={testEmail}
                  oninput={(e) => (testEmail = e.currentTarget.value)}
                  placeholder="test@example.com"
                  class={inputClasses}
                />
              </div>
              <Button onclick={handleTest} disabled={!canTest || testMutation.isPending} variant="secondary">
                {#if testMutation.isPending}
                  <Loader2 class="w-4 h-4 animate-spin" />
                  {$t('settings.email.sending') || 'Sending...'}
                {:else}
                  <Send class="w-4 h-4" />
                  {$t('settings.email.testSaved', 'Test saved SMTP settings')}
                {/if}
              </Button>
            </div>
          </CardContent>
        </Card>
      </div>
    </div>
  </div>
{/if}
