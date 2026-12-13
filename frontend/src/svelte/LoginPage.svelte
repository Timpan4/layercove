<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { X, Mail, Shield, Smartphone, Key } from '@lucide/svelte';
  import { api, type AdvancedAuthStatus, type LoginResponse, type OIDCProvider } from '../api/client';
  import { loginWithToken } from './auth.svelte';
  import { showToast } from './toast.svelte';
  import { internalPath, navigate } from './router';
  import { theme } from './theme.svelte';
  import { t } from './i18n';
  import Button from './Button.svelte';
  import Modal from './Modal.svelte';

  const rememberKey = 'auth_remember_me';
  const preferenceKey = 'auth_remember_me_preference';
  const redirectKey = 'auth_post_login_redirect';

  let step = $state<'credentials' | '2fa' | 'reset-password'>('credentials');
  let busy = $state('');
  let username = $state('');
  let password = $state('');
  let forgotEmail = $state('');
  let showForgotPassword = $state(false);
  let resetToken = $state('');
  let newPassword = $state('');
  let confirmPassword = $state('');
  let twoFAMethods = $state<string[]>([]);
  let twoFAMethod = $state<'totp' | 'email' | 'backup'>('totp');
  let twoFACode = $state('');
  let twoFAInput = $state<HTMLInputElement>();
  let preAuthToken = $state('');
  let emailOTPSent = $state(false);
  let advancedAuthStatus = $state<AdvancedAuthStatus>();
  let oidcProviders = $state<OIDCProvider[]>([]);
  let failedIcons = $state<Record<number, boolean>>({});
  let rememberMe = $state(false);
  let showAutologinBanner = $state(false);
  let localLoginEnabled = $derived(advancedAuthStatus?.local_login_enabled !== false);
  let active = true;
  let timeout: number | undefined;

  function consume(key: string) {
    try {
      const value = sessionStorage.getItem(key);
      sessionStorage.removeItem(key);
      return value;
    } catch {
      return null;
    }
  }

  function savePreference(remember: boolean) {
    rememberMe = remember;
    try {
      localStorage.setItem(preferenceKey, remember ? '1' : '0');
    } catch {
      // The choice still applies to this login.
    }
  }

  function complete(response: LoginResponse, remember: boolean) {
    if (!active) return;
    if (response.requires_2fa && response.pre_auth_token) {
      rememberMe = remember;
      preAuthToken = response.pre_auth_token;
      twoFAMethods = response.two_fa_methods ?? [];
      twoFAMethod = twoFAMethods.includes('totp')
        ? 'totp'
        : twoFAMethods.includes('email')
          ? 'email'
          : 'backup';
      step = '2fa';
      password = '';
      return;
    }
    if (!response.access_token || typeof response.user?.id !== 'number')
      throw new Error($t('login.loginFailed'));
    const saved = consume(redirectKey);
    const destination = internalPath(history.state?.from) ?? internalPath(saved) ?? '/';
    loginWithToken(response.access_token, response.user, remember ? 'persistent' : 'session');
    showToast($t('login.loginSuccess'));
    navigate(destination, true);
  }

  async function submit(action: string, operation: () => Promise<void>, fallback = 'login.loginFailed') {
    if (busy) return;
    busy = action;
    try {
      await operation();
    } catch (error) {
      if (!active) return;
      if (action === 'verify2FA') twoFACode = '';
      showToast(error instanceof Error && error.message ? error.message : $t(fallback), 'error');
    } finally {
      busy = '';
    }
  }

  async function authorize(id: number, automatic = false) {
    if (busy) return;
    const remember = rememberMe;
    busy = 'authorize';
    try {
      const request = api.getOIDCAuthorizeUrl(id);
      const result = automatic
        ? await Promise.race([
            request,
            new Promise<never>((_, reject) => {
              timeout = window.setTimeout(() => reject(new Error('SSO timeout')), 5000);
            }),
          ])
        : await request;
      if (!active) return;
      const target = new URL(result.auth_url, location.origin);
      if (!['http:', 'https:'].includes(target.protocol)) throw new Error($t('login.oidcLoginFailed'));
      try {
        sessionStorage.setItem(rememberKey, remember ? '1' : '0');
        const from = internalPath(history.state?.from);
        if (from) sessionStorage.setItem(redirectKey, from);
      } catch {
        // A provider round trip can still succeed without a stored preference.
      }
      location.assign(target);
    } catch (error) {
      if (automatic) showAutologinBanner = true;
      else showToast(error instanceof Error ? error.message : $t('login.oidcLoginFailed'), 'error');
    } finally {
      clearTimeout(timeout);
      busy = '';
    }
  }

  function callback() {
    const params = new URLSearchParams(location.search);
    const hash = new URLSearchParams(location.hash.slice(1));
    const reset = hash.get('reset_token');
    const exchange = hash.get('oidc_token');
    const oidcError = params.get('oidc_error');
    if (!exchange && !reset && !oidcError) return params.get('fallback') !== 'local';
    navigate('/login', true, history.state);
    if (reset) {
      resetToken = reset;
      step = 'reset-password';
      return false;
    }
    const remember = consume(rememberKey) === '1';
    if (oidcError) {
      const KNOWN_OIDC_ERRORS: Record<string, string> = {
        oidc_provider_error: $t('login.oidcErrors.providerError'),
        missing_parameters: $t('login.oidcErrors.missingParameters'),
        invalid_state: $t('login.oidcErrors.invalidState'),
        state_expired: $t('login.oidcErrors.stateExpired'),
        provider_not_found: $t('login.oidcErrors.providerNotFound'),
        discovery_failed: $t('login.oidcErrors.discoveryFailed'),
        invalid_discovery_document: $t('login.oidcErrors.invalidDiscovery'),
        token_exchange_network_error: $t('login.oidcErrors.networkError'),
        token_exchange_bad_response: $t('login.oidcErrors.badResponse'),
        no_id_token: $t('login.oidcErrors.noIdToken'),
        token_validation_failed: $t('login.oidcErrors.validationFailed'),
        nonce_mismatch: $t('login.oidcErrors.nonceMismatch'),
        missing_sub_claim: $t('login.oidcErrors.missingSubClaim'),
        no_linked_account: $t('login.oidcErrors.noLinkedAccount'),
        account_inactive: $t('login.oidcErrors.accountInactive'),
        user_resolution_failed: $t('login.oidcErrors.userResolutionFailed'),
        internal_error: $t('login.oidcErrors.internalError'),
      };
      const message = Object.hasOwn(KNOWN_OIDC_ERRORS, oidcError)
        ? KNOWN_OIDC_ERRORS[oidcError]
        : oidcError.startsWith('token_exchange_')
          ? $t('login.oidcErrors.tokenExchangeFailed')
          : $t('login.oidcLoginFailed');
      showToast(message, 'error');
    } else if (exchange) {
      void submit('exchange', async () => {
        try {
          complete(await api.exchangeOIDCToken(exchange), remember);
        } catch {
          showToast($t('login.oidcLoginFailed'), 'error');
        }
      });
    }
    return false;
  }

  onMount(() => {
    try {
      rememberMe = localStorage.getItem(preferenceKey) === '1';
    } catch {
      rememberMe = false;
    }
    const automatic = callback();
    void api
      .getAdvancedAuthStatus()
      .then((status) => {
        advancedAuthStatus = status;
        if (active && automatic && status.autologin_provider_id)
          return authorize(status.autologin_provider_id, true);
      })
      .catch(() => {
        showAutologinBanner = automatic;
      });
    void api
      .getOIDCProviders()
      .then((providers) => {
        if (Array.isArray(providers)) oidcProviders = providers;
      })
      .catch(() => {
        oidcProviders = [];
      });
    return () => {
      active = false;
      clearTimeout(timeout);
    };
  });

  function handleSubmit(event: SubmitEvent) {
    event.preventDefault();
    if (!username || !password) return showToast($t('login.enterCredentials'), 'error');
    const remember = rememberMe;
    return submit('login', async () => complete(await api.login({ username, password }), remember));
  }

  function handle2FASubmit(event: SubmitEvent) {
    event.preventDefault();
    if (!twoFACode.trim()) return showToast($t('login.twoFA.enterCode'), 'error');
    return submit(
      'verify2FA',
      async () =>
        complete(
          await api.verify2FA({
            pre_auth_token: preAuthToken,
            code: twoFACode.trim(),
            method: twoFAMethod,
          }),
          rememberMe,
        ),
      'login.twoFA.invalidCode',
    );
  }

  function sendEmailOTP() {
    return submit(
      'sendEmailOTP',
      async () => {
        const result = await api.sendEmailOTP(preAuthToken);
        if (result.pre_auth_token) preAuthToken = result.pre_auth_token;
        emailOTPSent = true;
        showToast(result.message);
        await tick();
        twoFAInput?.focus();
      },
      'login.twoFA.sendCodeFailed',
    );
  }

  function handleResetSubmit(event: SubmitEvent) {
    event.preventDefault();
    if (newPassword !== confirmPassword)
      return showToast($t('login.resetPassword.passwordsDoNotMatch'), 'error');
    if (newPassword.length < 8) return showToast($t('login.resetPassword.passwordTooShort'), 'error');
    return submit(
      'resetPassword',
      async () => {
        const result = await api.forgotPasswordConfirm(resetToken, newPassword);
        showToast(result.message);
        step = 'credentials';
        resetToken = newPassword = confirmPassword = '';
      },
      'login.resetPassword.resetFailed',
    );
  }

  function closeForgot() {
    showForgotPassword = false;
    forgotEmail = '';
  }

  function handleForgotPassword(event: SubmitEvent) {
    event.preventDefault();
    if (!forgotEmail) return showToast($t('login.enterEmail'), 'error');
    return submit('forgotPassword', async () => {
      const result = await api.forgotPassword({ email: forgotEmail });
      showToast(result.message);
      closeForgot();
    });
  }

  function focusInput(input: HTMLInputElement) {
    input.focus();
  }

  async function handleMethodChange(method: 'totp' | 'email' | 'backup') {
    twoFAMethod = method;
    twoFACode = '';
    emailOTPSent = false;
    await tick();
    twoFAInput?.focus();
  }
</script>

{#if step === 'reset-password'}
  <div class="min-h-screen flex items-center justify-center bg-bambu-dark p-4">
    <div
      class="max-w-md w-full space-y-8 p-8 bg-gradient-to-br from-bambu-card to-bambu-dark-secondary rounded-xl border border-bambu-dark-tertiary shadow-lg"
    >
      <div class="text-center">
        <div class="flex items-center justify-center mb-4">
          <div class="w-14 h-14 rounded-full bg-bambu-green/20 flex items-center justify-center">
            <Key class="w-7 h-7 text-bambu-green" />
          </div>
        </div>
        <h2 class="text-2xl font-bold text-white">{$t('login.resetPassword.title')}</h2>
        <p class="mt-2 text-sm text-bambu-gray">{$t('login.resetPassword.subtitle')}</p>
      </div>

      <form onsubmit={handleResetSubmit} class="space-y-4">
        <div>
          <label for="new-password" class="block text-sm font-medium text-white mb-2">
            {$t('login.resetPassword.newPassword')}
          </label>
          <input
            id="new-password"
            type="password"
            required
            bind:value={newPassword}
            class="block w-full px-4 py-3 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg text-white placeholder-bambu-gray focus:outline-none focus:ring-2 focus:ring-bambu-green/50 focus:border-bambu-green transition-colors"
            placeholder={$t('login.resetPassword.newPasswordPlaceholder')}
            use:focusInput
            autocomplete="new-password"
            minlength={8}
          />
        </div>

        <div>
          <label for="confirm-password" class="block text-sm font-medium text-white mb-2">
            {$t('login.resetPassword.confirmPassword')}
          </label>
          <input
            id="confirm-password"
            type="password"
            required
            bind:value={confirmPassword}
            class="block w-full px-4 py-3 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg text-white placeholder-bambu-gray focus:outline-none focus:ring-2 focus:ring-bambu-green/50 focus:border-bambu-green transition-colors"
            placeholder={$t('login.resetPassword.confirmPasswordPlaceholder')}
            autocomplete="new-password"
          />
        </div>

        <button
          type="submit"
          disabled={busy === 'resetPassword' || !newPassword || !confirmPassword}
          class="w-full flex justify-center py-3 px-4 bg-bambu-green hover:bg-bambu-green-light text-white font-medium rounded-lg shadow-lg shadow-bambu-green/20 hover:shadow-bambu-green/30 focus:outline-none focus:ring-2 focus:ring-bambu-green/50 focus:ring-offset-2 focus:ring-offset-bambu-dark-secondary transition-all disabled:opacity-50 disabled:cursor-not-allowed"
        >
          {busy === 'resetPassword' ? $t('login.resetPassword.saving') : $t('login.resetPassword.submit')}
        </button>
      </form>

      <div class="text-center">
        <button
          type="button"
          onclick={() => {
            step = 'credentials';
            resetToken = '';
            newPassword = '';
            confirmPassword = '';
          }}
          class="text-sm text-bambu-gray hover:text-bambu-green transition-colors"
        >
          {$t('login.resetPassword.backToLogin')}
        </button>
      </div>
    </div>
  </div>
{:else if step === '2fa'}
  <div class="min-h-screen flex items-center justify-center bg-bambu-dark p-4">
    <div
      class="max-w-md w-full space-y-8 p-8 bg-gradient-to-br from-bambu-card to-bambu-dark-secondary rounded-xl border border-bambu-dark-tertiary shadow-lg"
    >
      <div class="text-center">
        <div class="flex items-center justify-center mb-4">
          <div class="w-14 h-14 rounded-full bg-bambu-green/20 flex items-center justify-center">
            <Shield class="w-7 h-7 text-bambu-green" />
          </div>
        </div>
        <h2 class="text-2xl font-bold text-white">{$t('login.twoFA.title')}</h2>
        <p class="mt-2 text-sm text-bambu-gray">{$t('login.twoFA.subtitle')}</p>
      </div>

      {#if twoFAMethods.length > 1}
        <div class="flex gap-2">
          {#if twoFAMethods.includes('totp')}
            <button
              type="button"
              onclick={() => handleMethodChange('totp')}
              class={`flex-1 flex flex-col items-center gap-1 py-2 px-3 rounded-lg border text-xs font-medium transition-colors ${
                twoFAMethod === 'totp'
                  ? 'border-bambu-green bg-bambu-green/10 text-bambu-green'
                  : 'border-bambu-dark-tertiary text-bambu-gray hover:border-bambu-green/50'
              }`}
            >
              <Smartphone class="w-4 h-4" />
              {$t('login.twoFA.methodAuthenticator')}
            </button>
          {/if}
          {#if twoFAMethods.includes('email')}
            <button
              type="button"
              onclick={() => handleMethodChange('email')}
              class={`flex-1 flex flex-col items-center gap-1 py-2 px-3 rounded-lg border text-xs font-medium transition-colors ${
                twoFAMethod === 'email'
                  ? 'border-bambu-green bg-bambu-green/10 text-bambu-green'
                  : 'border-bambu-dark-tertiary text-bambu-gray hover:border-bambu-green/50'
              }`}
            >
              <Mail class="w-4 h-4" />
              {$t('login.twoFA.methodEmail')}
            </button>
          {/if}
          {#if twoFAMethods.includes('backup')}
            <button
              type="button"
              onclick={() => handleMethodChange('backup')}
              class={`flex-1 flex flex-col items-center gap-1 py-2 px-3 rounded-lg border text-xs font-medium transition-colors ${
                twoFAMethod === 'backup'
                  ? 'border-bambu-green bg-bambu-green/10 text-bambu-green'
                  : 'border-bambu-dark-tertiary text-bambu-gray hover:border-bambu-green/50'
              }`}
            >
              <Key class="w-4 h-4" />
              {$t('login.twoFA.methodBackup')}
            </button>
          {/if}
        </div>
      {/if}

      <form onsubmit={handle2FASubmit} class="space-y-4">
        {#if twoFAMethod === 'totp'}
          <p class="text-sm text-bambu-gray">{$t('login.twoFA.instructionsTotp')}</p>
        {/if}
        {#if twoFAMethod === 'email'}
          <div class="space-y-3">
            <p class="text-sm text-bambu-gray">
              {emailOTPSent
                ? $t('login.twoFA.instructionsEmail')
                : $t('login.twoFA.instructionsEmailNotSent')}
            </p>
            {#if !emailOTPSent}
              <Button
                type="button"
                variant="secondary"
                class="w-full"
                onclick={() => sendEmailOTP()}
                disabled={busy === 'sendEmailOTP'}
              >
                {busy === 'sendEmailOTP' ? $t('login.twoFA.sendingCode') : $t('login.twoFA.sendCodeButton')}
              </Button>
            {/if}
            {#if emailOTPSent}
              <button
                type="button"
                onclick={() => {
                  emailOTPSent = false;
                  sendEmailOTP();
                }}
                class="text-xs text-bambu-gray hover:text-bambu-green transition-colors"
              >
                {$t('login.twoFA.resendCode')}
              </button>
            {/if}
          </div>
        {/if}
        {#if twoFAMethod === 'backup'}
          <p class="text-sm text-bambu-gray">{$t('login.twoFA.instructionsBackup')}</p>
        {/if}

        <div>
          <label for="twofa-code" class="block text-sm font-medium text-white mb-2">
            {twoFAMethod === 'backup' ? $t('login.twoFA.backupCodeLabel') : $t('login.twoFA.codeLabel')}
          </label>
          <input
            bind:this={twoFAInput}
            id="twofa-code"
            type="text"
            inputmode={twoFAMethod === 'backup' ? 'text' : 'numeric'}
            autocomplete="one-time-code"
            bind:value={twoFACode}
            disabled={twoFAMethod === 'email' && !emailOTPSent}
            class="block w-full px-4 py-3 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg text-white placeholder-bambu-gray text-center tracking-widest text-xl font-mono focus:outline-none focus:ring-2 focus:ring-bambu-green/50 focus:border-bambu-green transition-colors disabled:opacity-40"
            placeholder={twoFAMethod === 'backup'
              ? $t('login.twoFA.backupCodePlaceholder')
              : $t('login.twoFA.codePlaceholder')}
            maxlength={twoFAMethod === 'backup' ? 8 : 6}
            use:focusInput
          />
        </div>

        <button
          type="submit"
          disabled={busy === 'verify2FA' || !twoFACode.trim() || (twoFAMethod === 'email' && !emailOTPSent)}
          class="w-full flex justify-center py-3 px-4 bg-bambu-green hover:bg-bambu-green-light text-white font-medium rounded-lg shadow-lg shadow-bambu-green/20 hover:shadow-bambu-green/30 focus:outline-none focus:ring-2 focus:ring-bambu-green/50 focus:ring-offset-2 focus:ring-offset-bambu-dark-secondary transition-all disabled:opacity-50 disabled:cursor-not-allowed"
        >
          {busy === 'verify2FA' ? $t('login.twoFA.verifyingButton') : $t('login.twoFA.verifyButton')}
        </button>
      </form>

      <div class="text-center">
        <button
          type="button"
          disabled={!!busy}
          onclick={() => {
            step = 'credentials';
            preAuthToken = '';
            twoFACode = '';
            emailOTPSent = false;
          }}
          class="text-sm text-bambu-gray hover:text-bambu-green transition-colors"
        >
          {$t('login.twoFA.backToLogin')}
        </button>
      </div>
    </div>
  </div>
{:else}
  <div class="min-h-screen flex items-center justify-center bg-bambu-dark p-4">
    <div
      class="max-w-md w-full space-y-8 p-8 bg-gradient-to-br from-bambu-card to-bambu-dark-secondary rounded-xl border border-bambu-dark-tertiary shadow-lg"
    >
      <div class="text-center">
        <div class="flex items-center justify-center mb-6">
          <img src={theme.wordmark} alt="LayerCove" class="h-16" />
        </div>
        <h2 class="text-3xl font-bold text-white">
          {$t('login.title')}
        </h2>
        <p class="mt-2 text-sm text-bambu-gray">
          {$t('login.subtitle')}
        </p>
      </div>

      {#if showAutologinBanner}
        <div
          class="mt-6 rounded-lg border border-amber-300 dark:border-amber-500/40 bg-amber-50 dark:bg-amber-500/10 px-4 py-3 text-sm text-amber-800 dark:text-amber-200"
        >
          {$t('login.autologinFailed')}
        </div>
      {/if}

      {#if !localLoginEnabled}
        <div
          class="mt-6 rounded-lg border border-bambu-dark-tertiary bg-bambu-dark/40 px-4 py-3 text-sm text-bambu-gray"
        >
          {$t('login.localDisabledNotice')}
        </div>
      {/if}

      {#if localLoginEnabled}
        <form class="mt-8 space-y-6" onsubmit={handleSubmit}>
          <div class="space-y-4">
            <div>
              <label for="username" class="block text-sm font-medium text-white mb-2">
                {advancedAuthStatus?.advanced_auth_enabled
                  ? $t('login.usernameOrEmail')
                  : $t('login.username')}
              </label>
              <input
                id="username"
                type="text"
                required
                bind:value={username}
                class="block w-full px-4 py-3 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg text-white placeholder-bambu-gray focus:outline-none focus:ring-2 focus:ring-bambu-green/50 focus:border-bambu-green transition-colors"
                placeholder={advancedAuthStatus?.advanced_auth_enabled
                  ? $t('login.usernameOrEmailPlaceholder')
                  : $t('login.usernamePlaceholder')}
                autocomplete="username"
              />
            </div>

            <div>
              <label for="password" class="block text-sm font-medium text-white mb-2">
                {$t('login.password') || 'Password'}
              </label>
              <input
                id="password"
                type="password"
                required
                bind:value={password}
                class="block w-full px-4 py-3 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg text-white placeholder-bambu-gray focus:outline-none focus:ring-2 focus:ring-bambu-green/50 focus:border-bambu-green transition-colors"
                placeholder={$t('login.passwordPlaceholder')}
                autocomplete="current-password"
              />
            </div>
          </div>

          <div class="flex items-center gap-2">
            <input
              id="remember-me"
              type="checkbox"
              checked={rememberMe}
              onchange={(event) => savePreference(event.currentTarget.checked)}
              class="h-4 w-4 rounded border-bambu-dark-tertiary bg-bambu-dark-secondary text-bambu-green focus:ring-bambu-green/50 cursor-pointer"
            />
            <label for="remember-me" class="text-sm text-bambu-gray cursor-pointer">
              {$t('login.rememberMe')}
            </label>
          </div>

          <div>
            <button
              type="submit"
              disabled={!!busy}
              class="w-full flex justify-center py-3 px-4 bg-bambu-green hover:bg-bambu-green-light text-white font-medium rounded-lg shadow-lg shadow-bambu-green/20 hover:shadow-bambu-green/30 focus:outline-none focus:ring-2 focus:ring-bambu-green/50 focus:ring-offset-2 focus:ring-offset-bambu-dark-secondary transition-all disabled:opacity-50 disabled:cursor-not-allowed disabled:hover:bg-bambu-green"
            >
              {busy === 'login' ? $t('login.signingIn') : $t('login.signIn')}
            </button>
          </div>

          <div class="text-center">
            <button
              type="button"
              onclick={() => (showForgotPassword = true)}
              class="text-sm text-bambu-gray hover:text-bambu-green transition-colors"
            >
              {$t('login.forgotPassword')}
            </button>
          </div>
        </form>
      {/if}

      {#if oidcProviders && oidcProviders.length > 0}
        <div class="space-y-3">
          <div class="relative">
            <div class="absolute inset-0 flex items-center">
              <div class="w-full border-t border-bambu-dark-tertiary"></div>
            </div>
            <div class="relative flex justify-center text-sm">
              <span class="px-2 bg-bambu-dark-secondary text-bambu-gray">
                {$t('login.twoFA.orContinueWith')}
              </span>
            </div>
          </div>

          <div class="space-y-2">
            {#each oidcProviders as provider (provider.id)}
              <button
                type="button"
                onclick={() => authorize(provider.id)}
                disabled={!!busy}
                class="w-full flex items-center justify-center gap-3 py-3 px-4 bg-bambu-dark-secondary border border-bambu-dark-tertiary hover:border-bambu-green/50 rounded-lg text-white font-medium transition-colors disabled:opacity-50"
              >
                {#if provider.has_icon && !failedIcons[provider.id]}
                  <img
                    src={api.oidcProviderIconUrl(provider.id)}
                    alt=""
                    class="w-5 h-5 object-contain"
                    onerror={() => {
                      failedIcons[provider.id] = true;
                    }}
                  />
                {:else}
                  <Shield class="w-5 h-5 text-bambu-green" />
                {/if}
                {$t('login.twoFA.signInWith', { provider: provider.name })}
              </button>
            {/each}
          </div>
        </div>
      {/if}
    </div>

    {#if showForgotPassword}
      <Modal label={$t('login.forgotPasswordTitle')} close={closeForgot}>
        <div class="px-6 py-4 border-b border-bambu-dark-tertiary">
          <div class="flex items-center justify-between">
            <div class="flex items-center gap-2">
              <Mail class="w-5 h-5 text-bambu-green" />
              <h2 class="text-lg font-semibold text-white">{$t('login.forgotPasswordTitle')}</h2>
            </div>
            <Button variant="ghost" aria-label={$t('common.close')} size="sm" onclick={closeForgot}>
              <X class="w-5 h-5" />
            </Button>
          </div>
        </div>
        <div class="p-6">
          {#if advancedAuthStatus?.advanced_auth_enabled}
            <form onsubmit={handleForgotPassword} class="space-y-4">
              <p class="text-bambu-gray text-sm">
                {$t('login.forgotPasswordEmailMessage')}
              </p>

              <div>
                <label for="forgot-email" class="block text-sm font-medium text-white mb-2">
                  {$t('login.emailAddress')}
                </label>
                <input
                  id="forgot-email"
                  type="email"
                  required
                  bind:value={forgotEmail}
                  class="block w-full px-4 py-3 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg text-white placeholder-bambu-gray focus:outline-none focus:ring-2 focus:ring-bambu-green/50 focus:border-bambu-green transition-colors"
                  placeholder={$t('login.emailPlaceholder')}
                />
              </div>

              <div class="flex gap-2">
                <Button type="button" variant="secondary" class="flex-1" onclick={closeForgot}>
                  {$t('login.cancel')}
                </Button>
                <Button type="submit" class="flex-1" disabled={busy === 'forgotPassword'}>
                  {busy === 'forgotPassword' ? $t('login.sending') : $t('login.sendResetEmail')}
                </Button>
              </div>
            </form>
          {:else}
            <div class="space-y-4">
              <p class="text-bambu-gray">
                {$t('login.forgotPasswordMessage')}
              </p>

              <div class="bg-bambu-dark rounded-lg p-4 space-y-2">
                <p class="text-sm text-white font-medium">{$t('login.howToReset')}</p>
                <ol class="text-sm text-bambu-gray space-y-1 list-decimal list-inside">
                  <li>{$t('login.resetStep1')}</li>
                  <li>{$t('login.resetStep2')}</li>
                  <li>{$t('login.resetStep3')}</li>
                  <li>{$t('login.resetStep4')}</li>
                </ol>
              </div>

              <Button variant="secondary" class="w-full" onclick={() => (showForgotPassword = false)}>
                {$t('login.gotIt')}
              </Button>
            </div>
          {/if}
        </div>
      </Modal>
    {/if}
  </div>
{/if}
