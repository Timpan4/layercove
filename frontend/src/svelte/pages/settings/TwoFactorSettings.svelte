<script lang="ts">
  import {
    ShieldCheck,
    ShieldOff,
    Mail,
    Smartphone,
    Key,
    RefreshCw,
    Trash2,
    X,
    Eye,
    EyeOff,
  } from '@lucide/svelte';
  import { api } from '../../../api/client';
  import Card from './Card.svelte';
  import CardContent from './CardContent.svelte';
  import CardHeader from './CardHeader.svelte';
  import Button from '../../Button.svelte';
  import CodeInput from './CodeInput.svelte';
  import BackupCodesDisplay from './BackupCodesDisplay.svelte';
  import TOTPSetupWizard from './TOTPSetupWizard.svelte';
  import { t } from '../../i18n';
  import { showToast } from '../../toast.svelte';
  import { auth } from '../../auth.svelte';
  import { queryClient, createQuery, createMutation as mutation } from '../inventory/query.svelte';

  const user = $derived(auth.user);

  let showTOTPSetup = $state(false);

  let showDisableTOTP = $state(false);

  let showRegenBackup = $state(false);

  let disableCode = $state('');

  let regenCode = $state('');

  let newBackupCodes = $state.raw<string[] | null>(null);

  // Email OTP enable: two-step proof-of-possession flow
  let emailSetupToken = $state.raw<string | null>(null);

  let emailSetupCode = $state('');

  // Email OTP disable: requires account password
  let showDisableEmail = $state(false);

  let emailDisablePassword = $state('');

  let showEmailDisablePassword = $state(false);

  const statusRequest = createQuery(() => ({
    queryKey: ['2fa-status', user?.id],
    queryFn: () => api.get2FAStatus(),
  }));
  const { data: status, isLoading } = $derived(statusRequest.current);

  const oidcLinksRequest = createQuery(() => ({
    queryKey: ['oidc-links'],
    queryFn: () => api.getOIDCLinks(),
  }));
  const { data: oidcLinks } = $derived(oidcLinksRequest.current);

  // Step 1: request verification code (proof of possession)
  const enableEmailRequestMutation = mutation({
    mutationFn: () => api.enableEmailOTP(),
    onSuccess: (data: { message: string; setup_token: string }) => {
      emailSetupToken = data.setup_token;
      showToast(data.message, 'success');
    },
    onError: (e: Error) => {
      const msg = e.message ?? '';
      if (msg.toLowerCase().includes('smtp')) {
        showToast($t('settings.twoFa.smtpRequired'), 'error');
      } else {
        showToast(msg, 'error');
      }
    },
  });

  // Step 2: confirm with the code received by email
  const enableEmailConfirmMutation = mutation({
    mutationFn: () => api.confirmEnableEmailOTP(emailSetupToken!, emailSetupCode),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['2fa-status'] });
      emailSetupToken = null;
      emailSetupCode = '';
      showToast($t('settings.twoFa.emailOtpEnabled'), 'success');
    },
    onError: (e: Error) => showToast(e.message, 'error'),
  });

  const disableEmailMutation = mutation({
    mutationFn: (password: string) => api.disableEmailOTP(password),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['2fa-status'] });
      showDisableEmail = false;
      emailDisablePassword = '';
      showToast($t('settings.twoFa.emailOtpDisabled'), 'success');
    },
    onError: (e: Error) => showToast(e.message, 'error'),
  });

  const disableTOTPMutation = mutation({
    mutationFn: (code: string) => api.disableTOTP(code),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['2fa-status'] });
      showDisableTOTP = false;
      disableCode = '';
      showToast($t('settings.twoFa.totpDisabled'), 'success');
    },
    onError: () => showToast($t('settings.twoFa.invalidCode'), 'error'),
  });

  const regenMutation = mutation({
    mutationFn: (code: string) => api.regenerateBackupCodes(code),
    onSuccess: (data) => {
      queryClient.invalidateQueries({ queryKey: ['2fa-status'] });
      showRegenBackup = false;
      regenCode = '';
      newBackupCodes = data.backup_codes;
    },
    onError: () => showToast($t('settings.twoFa.invalidCode'), 'error'),
  });

  const unlinkOIDCMutation = mutation({
    mutationFn: (providerId: number) => api.deleteOIDCLink(providerId),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['oidc-links'] });
      showToast($t('settings.twoFa.oidcUnlinked'), 'success');
    },
    onError: (e: Error) => showToast(e.message, 'error'),
  });

  let activating = $state(false);
  const hasEmail = $derived(!!user?.email);
</script>

{#if statusRequest.current.isError && !statusRequest.current.data}
  <div role="alert" class="p-3 text-sm">
    {statusRequest.current.error.message}
    <button class="ml-2 underline" onclick={() => statusRequest.current.refetch()}>{$t('common.retry')}</button>
  </div>
{:else if isLoading}
  <div class="flex items-center justify-center py-12">
    <RefreshCw class="w-6 h-6 animate-spin text-bambu-green" />
  </div>
{:else}
  <div class="space-y-6">
    <!-- ── TOTP ─────────────────────────────────────────────────────────── -->
    <Card id="card-2fa-totp">
      <CardHeader>
        <div class="flex items-center gap-3">
          <div
            class={`w-10 h-10 rounded-full flex items-center justify-center ${status?.totp_enabled ? 'bg-green-100 dark:bg-green-500/20' : 'bg-gray-500/20'}`}
          >
            <Smartphone
              class={`w-5 h-5 ${status?.totp_enabled ? 'text-green-600 dark:text-green-400' : 'text-gray-400'}`}
            />
          </div>
          <div>
            <h3 class="text-white font-semibold">{$t('settings.twoFa.totpTitle')}</h3>
            <p class="text-bambu-gray text-sm">{$t('settings.twoFa.totpDesc')}</p>
          </div>
          <div class="ml-auto">
            {#if status?.totp_enabled}<span
                class="flex items-center gap-1 text-green-700 dark:text-green-400 text-sm font-medium"
              >
                <ShieldCheck class="w-4 h-4" />
                {$t('common.enabled')}
              </span>{:else}<span class="flex items-center gap-1 text-bambu-gray text-sm">
                <ShieldOff class="w-4 h-4" />
                {$t('common.disabled')}
              </span>{/if}
          </div>
        </div>
      </CardHeader>
      <CardContent>
        <!-- TOTP Setup wizard -->
        {#if showTOTPSetup}<div class="space-y-4">
            <div class="flex items-center justify-between mb-2">
              <h4 class="text-white font-medium">{$t('settings.twoFa.setupAuthApp')}</h4>
              <button
                disabled={activating}
                onclick={() => (showTOTPSetup = false)}
                class="text-bambu-gray hover:text-white"
              >
                <X class="w-5 h-5" />
              </button>
            </div>
            <TOTPSetupWizard bind:activating onDone={() => (showTOTPSetup = false)} />
          </div>{:else}{#if showDisableTOTP}<div class="space-y-4">
              <p class="text-bambu-gray-light text-sm">{$t('settings.twoFa.disableConfirmHint')}</p>
              <CodeInput
                value={disableCode}
                onChange={(value) => {
                  disableCode = value;
                }}
                placeholder="000000 or XXXXXXXX"
                maxLength={8}
              />
              <div class="flex gap-3">
                <Button
                  variant="secondary"
                  onclick={() => {
                    showDisableTOTP = false;
                    disableCode = '';
                  }}
                  class="flex-1"
                >
                  {$t('common.cancel')}
                </Button>
                <Button
                  variant="danger"
                  class="flex-1"
                  disabled={disableCode.length < 6 || disableTOTPMutation.isPending}
                  onclick={() => disableTOTPMutation.mutate(disableCode)}
                >
                  {disableTOTPMutation.isPending ? $t('common.saving') : $t('settings.twoFa.disableTotp')}
                </Button>
              </div>
            </div>{:else}{#if showRegenBackup}<div class="space-y-4">
                <p class="text-bambu-gray-light text-sm">{$t('settings.twoFa.regenBackupHint')}</p>
                <CodeInput
                  value={regenCode}
                  onChange={(value) => {
                    regenCode = value;
                  }}
                  placeholder="000000 or XXXXXXXX"
                  maxLength={8}
                />
                <div class="flex gap-3">
                  <Button
                    variant="secondary"
                    onclick={() => {
                      showRegenBackup = false;
                      regenCode = '';
                    }}
                    class="flex-1"
                  >
                    {$t('common.cancel')}
                  </Button>
                  <Button
                    variant="primary"
                    class="flex-1"
                    disabled={regenCode.length < 6 || regenMutation.isPending}
                    onclick={() => regenMutation.mutate(regenCode)}
                  >
                    {regenMutation.isPending ? $t('common.saving') : $t('settings.twoFa.regenBackup')}
                  </Button>
                </div>
              </div>{:else}{#if newBackupCodes}<div class="space-y-4">
                  <h4 class="text-white font-medium">{$t('settings.twoFa.newBackupCodes')}</h4>
                  <BackupCodesDisplay codes={newBackupCodes} onDone={() => (newBackupCodes = null)} />
                </div>{:else}<div class="space-y-3">
                  {#if !status?.totp_enabled}<Button
                      variant="primary"
                      onclick={() => (showTOTPSetup = true)}
                      class="flex items-center gap-2"
                    >
                      <Smartphone class="w-4 h-4" />
                      {$t('settings.twoFa.setupTotp')}
                    </Button>{:else}<div class="flex flex-wrap gap-3">
                      <div class="flex items-center gap-2 text-sm text-bambu-gray-light">
                        <Key class="w-4 h-4" />
                        {$t('settings.twoFa.backupCodesRemaining', { count: status.backup_codes_remaining })}
                      </div>
                      <Button
                        variant="secondary"
                        size="sm"
                        onclick={() => (showRegenBackup = true)}
                        class="flex items-center gap-2"
                      >
                        <RefreshCw class="w-4 h-4" />
                        {$t('settings.twoFa.regenBackup')}
                      </Button>
                      <Button
                        variant="danger"
                        size="sm"
                        onclick={() => (showDisableTOTP = true)}
                        class="flex items-center gap-2"
                      >
                        <Trash2 class="w-4 h-4" />
                        {$t('settings.twoFa.disableTotp')}
                      </Button>
                    </div>{/if}
                </div>{/if}{/if}{/if}{/if}
      </CardContent>
    </Card>

    <!-- ── Email OTP ─────────────────────────────────────────────────────── -->
    <Card id="card-2fa-emailotp">
      <CardHeader>
        <div class="flex items-center gap-3">
          <div
            class={`w-10 h-10 rounded-full flex items-center justify-center ${status?.email_otp_enabled ? 'bg-green-100 dark:bg-green-500/20' : 'bg-gray-500/20'}`}
          >
            <Mail
              class={`w-5 h-5 ${status?.email_otp_enabled ? 'text-green-600 dark:text-green-400' : 'text-gray-400'}`}
            />
          </div>
          <div class="flex-1">
            <h3 class="text-white font-semibold">{$t('settings.twoFa.emailOtpTitle')}</h3>
            <p class="text-bambu-gray text-sm">
              {hasEmail
                ? $t('settings.twoFa.emailOtpDesc', { email: user?.email })
                : $t('settings.twoFa.emailOtpNoEmail')}
            </p>
          </div>
          <!-- Show status badge; enable/disable handled in CardContent -->
          <div class="ml-auto">
            {#if status?.email_otp_enabled}<span
                class="flex items-center gap-1 text-green-700 dark:text-green-400 text-sm font-medium"
              >
                <ShieldCheck class="w-4 h-4" />
                {$t('common.enabled')}
              </span>{:else}<span class="flex items-center gap-1 text-bambu-gray text-sm">
                <ShieldOff class="w-4 h-4" />
                {$t('common.disabled')}
              </span>{/if}
          </div>
        </div>
      </CardHeader>
      <CardContent>
        {#if !hasEmail}<p class="text-amber-700 dark:text-amber-400 text-sm">
            {$t('settings.twoFa.addEmailFirst')}
          </p>{:else}{#if emailSetupToken}<div class="space-y-4">
              <p class="text-bambu-gray-light text-sm">{$t('settings.twoFa.emailSetupEnterCode')}</p>
              <CodeInput
                value={emailSetupCode}
                onChange={(value) => {
                  emailSetupCode = value;
                }}
                placeholder="000000"
              />
              <div class="flex gap-3">
                <Button
                  variant="secondary"
                  onclick={() => {
                    emailSetupToken = null;
                    emailSetupCode = '';
                  }}
                  class="flex-1"
                >
                  {$t('common.cancel')}
                </Button>
                <Button
                  variant="primary"
                  class="flex-1"
                  disabled={emailSetupCode.length !== 6 || enableEmailConfirmMutation.isPending}
                  onclick={() => enableEmailConfirmMutation.mutate()}
                >
                  {enableEmailConfirmMutation.isPending
                    ? $t('common.saving')
                    : $t('settings.twoFa.verifyAndEnable')}
                </Button>
              </div>
            </div>{:else}{#if showDisableEmail}<div class="space-y-4">
                <p class="text-bambu-gray-light text-sm">{$t('settings.twoFa.emailDisablePasswordHint')}</p>
                <div class="relative">
                  <input
                    type={showEmailDisablePassword ? 'text' : 'password'}
                    value={emailDisablePassword}
                    oninput={(e) => (emailDisablePassword = e.currentTarget.value)}
                    placeholder={$t('settings.twoFa.passwordPlaceholder')}
                    class="w-full px-4 py-3 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg text-white placeholder-bambu-gray focus:outline-none focus:ring-2 focus:ring-bambu-green/50 focus:border-bambu-green transition-colors"
                  />
                  <button
                    type="button"
                    onclick={() => (showEmailDisablePassword = !showEmailDisablePassword)}
                    class="absolute right-3 top-1/2 -translate-y-1/2 text-bambu-gray hover:text-white"
                  >
                    {#if showEmailDisablePassword}<EyeOff class="w-5 h-5" />{:else}<Eye
                        class="w-5 h-5"
                      />{/if}
                  </button>
                </div>
                <div class="flex gap-3">
                  <Button
                    variant="secondary"
                    onclick={() => {
                      showDisableEmail = false;
                      emailDisablePassword = '';
                    }}
                    class="flex-1"
                  >
                    {$t('common.cancel')}
                  </Button>
                  <Button
                    variant="danger"
                    class="flex-1"
                    disabled={!emailDisablePassword || disableEmailMutation.isPending}
                    onclick={() => disableEmailMutation.mutate(emailDisablePassword)}
                  >
                    {disableEmailMutation.isPending
                      ? $t('common.saving')
                      : $t('settings.twoFa.disableEmailOtp')}
                  </Button>
                </div>
              </div>{:else}<div class="flex gap-3">
                {#if !status?.email_otp_enabled}<Button
                    variant="primary"
                    disabled={!hasEmail || enableEmailRequestMutation.isPending}
                    onclick={() => enableEmailRequestMutation.mutate()}
                    class="flex items-center gap-2"
                  >
                    <Mail class="w-4 h-4" />
                    {enableEmailRequestMutation.isPending
                      ? $t('common.saving')
                      : $t('settings.twoFa.enableEmailOtp')}
                  </Button>{:else}<Button
                    variant="danger"
                    size="sm"
                    onclick={() => (showDisableEmail = true)}
                    class="flex items-center gap-2"
                  >
                    <Trash2 class="w-4 h-4" />
                    {$t('settings.twoFa.disableEmailOtp')}
                  </Button>{/if}
              </div>{/if}{/if}{/if}
      </CardContent>
    </Card>

    <!-- ── Linked SSO accounts ───────────────────────────────────────────── -->
    {#if oidcLinks && oidcLinks.length > 0}<Card id="card-2fa-linked">
        <CardHeader>
          <h3 class="text-white font-semibold">{$t('settings.twoFa.linkedAccounts')}</h3>
          <p class="text-bambu-gray text-sm">{$t('settings.twoFa.linkedAccountsDesc')}</p>
        </CardHeader>
        <CardContent>
          <div class="space-y-3">
            {#each oidcLinks as link (link.id)}
              <div
                class="flex items-center justify-between py-2 border-b border-bambu-dark-tertiary last:border-0"
              >
                <div>
                  <p class="text-white text-sm font-medium">{link.provider_name}</p>
                  {#if link.provider_email}<p class="text-bambu-gray text-xs">{link.provider_email}</p>{/if}
                </div>
                <Button
                  variant="danger"
                  size="sm"
                  onclick={() => unlinkOIDCMutation.mutate(link.provider_id)}
                  disabled={unlinkOIDCMutation.isPending}
                >
                  <Trash2 class="w-4 h-4" />
                </Button>
              </div>
            {/each}
          </div>
        </CardContent>
      </Card>{/if}
  </div>
{/if}
