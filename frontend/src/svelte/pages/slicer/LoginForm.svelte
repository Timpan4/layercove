<script lang="ts">
  import { Cloud, LogIn, Loader2, Key } from '@lucide/svelte';
  import { api } from '../../../api/client';
  import { showToast } from '../../toast.svelte';
  import { createMutation } from '../inventory/query.svelte';
  import { type TFunction, type LoginStep } from './profiles';
  import Button from '../../Button.svelte';
  import Card from './Card.svelte';
  import CardContent from './CardContent.svelte';
  let { onSuccess, t }: { onSuccess: () => void; t: TFunction } = $props();
  const formId = $props.id();
  let step = $state<LoginStep>('email');
  let email = $state('');
  let password = $state('');
  let code = $state('');
  let token = $state('');
  let region = $state('global');
  let verificationType = $state<'email' | 'totp' | null>(null);
  let tfaKey = $state<string | null>(null);
  const loginMutation = createMutation({
    mutationFn: () => api.cloudLogin(email, password, region),
    onSuccess: (result) => {
      if (result.success) {
        showToast(t('profiles.login.toast.loggedIn'));
        onSuccess();
      } else if (result.needs_verification) {
        verificationType = result.verification_type || 'email';
        tfaKey = result.tfa_key || null;
        if (result.verification_type === 'totp') {
          showToast(t('profiles.login.toast.enterTotp'));
        } else {
          showToast(t('profiles.login.toast.codeSent'));
        }
        step = 'code';
      } else {
        showToast(result.message, 'error');
      }
    },
    onError: (error: Error) => showToast(error.message, 'error'),
  });
  const verifyMutation = createMutation({
    mutationFn: () => api.cloudVerify(email, code, tfaKey || undefined, region),
    onSuccess: (result) => {
      if (result.success) {
        showToast(t('profiles.login.toast.loggedIn'));
        onSuccess();
      } else {
        showToast(result.message, 'error');
      }
    },
    onError: (error: Error) => showToast(error.message, 'error'),
  });
  const tokenMutation = createMutation({
    mutationFn: () => api.cloudSetToken(token, region),
    onSuccess: () => {
      showToast(t('profiles.login.toast.tokenSet'));
      onSuccess();
    },
    onError: (error: Error) => showToast(error.message, 'error'),
  });
  const handleSubmit = (e: SubmitEvent) => {
    e.preventDefault();
    if (step === 'email') loginMutation.mutate();
    else if (step === 'code') verifyMutation.mutate();
    else if (step === 'token') tokenMutation.mutate();
  };
  const isPending = $derived(loginMutation.isPending || verifyMutation.isPending || tokenMutation.isPending);
</script>

<Card className="max-w-md mx-auto">
  <CardContent>
    <div class="text-center mb-6">
      <div class="inline-flex items-center justify-center w-12 h-12 rounded-xl bg-bambu-green/20 mb-3">
        <Cloud class="w-6 h-6 text-bambu-green" />
      </div>
      <h2 class="text-xl font-semibold text-white">{t('profiles.login.title')}</h2>
      <p class="text-sm text-bambu-gray mt-1">{t('profiles.login.subtitle')}</p>
    </div>
    <form onsubmit={handleSubmit} class="space-y-4">
      {#if step === 'email'}
        <div>
          <label for={`${formId}-email`} class="block text-sm text-bambu-gray mb-1">
            {t('profiles.login.email')}
          </label>
          <input
            id={`${formId}-email`}
            type="email"
            value={email}
            oninput={(e) => (email = e.currentTarget.value)}
            class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white placeholder-bambu-gray-dark focus:border-bambu-green focus:outline-none"
            placeholder="your@email.com"
            required
          />
        </div>
        <div>
          <label for={`${formId}-password`} class="block text-sm text-bambu-gray mb-1">
            {t('profiles.login.password')}
          </label>
          <input
            id={`${formId}-password`}
            type="password"
            value={password}
            oninput={(e) => (password = e.currentTarget.value)}
            class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white placeholder-bambu-gray-dark focus:border-bambu-green focus:outline-none"
            placeholder="••••••••"
            required
          />
        </div>
        <div>
          <label for={`${formId}-region`} class="block text-sm text-bambu-gray mb-1">
            {t('profiles.login.region')}
          </label>
          <select
            id={`${formId}-region`}
            value={region}
            onchange={(e) => (region = e.currentTarget.value)}
            class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none"
          >
            <option value="global">{t('profiles.login.regionGlobal')}</option>
            <option value="china">{t('profiles.login.regionChina')}</option>
          </select>
        </div>
      {/if}
      {#if step === 'code'}
        <div>
          <label for={formId + '-code'} class="block text-sm text-bambu-gray mb-1">
            {verificationType === 'totp'
              ? t('profiles.login.totpCode')
              : t('profiles.login.verificationCode')}
          </label>
          <p class="text-xs text-bambu-gray mb-2">
            {verificationType === 'totp'
              ? t('profiles.login.enterTotpHint')
              : t('profiles.login.checkEmail', { email })}
          </p>
          <input
            type="text"
            id={formId + '-code'}
            value={code}
            oninput={(e) => (code = e.currentTarget.value.replace(/\D/g, '').slice(0, 6))}
            class="w-full px-3 py-3 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white text-center text-2xl tracking-widest font-mono focus:border-bambu-green focus:outline-none"
            placeholder="000000"
            maxlength={6}
            required
          />
        </div>
      {/if}
      {#if step === 'token'}
        <div>
          <label for={`${formId}-token`} class="block text-sm text-bambu-gray mb-1">
            {t('profiles.login.accessToken')}
          </label>
          <p class="text-xs text-bambu-gray mb-2">{t('profiles.login.accessTokenHint')}</p>
          <textarea
            id={`${formId}-token`}
            value={token}
            oninput={(e) => (token = e.currentTarget.value)}
            class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white text-xs font-mono placeholder-bambu-gray-dark focus:border-bambu-green focus:outline-none resize-none"
            placeholder="eyJ..."
            rows={4}
            required></textarea>
        </div>
        <div>
          <label for={`${formId}-region`} class="block text-sm text-bambu-gray mb-1">
            {t('profiles.login.region')}
          </label>
          <select
            id={`${formId}-region`}
            value={region}
            onchange={(e) => (region = e.currentTarget.value)}
            class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none"
          >
            <option value="global">{t('profiles.login.regionGlobal')}</option>
            <option value="china">{t('profiles.login.regionChina')}</option>
          </select>
        </div>
      {/if}
      <div class="flex gap-2 max-[550px]:flex-wrap max-[550px]:items-center">
        {#if step === 'code'}
          <Button type="button" variant="secondary" onclick={() => (step = 'email')} class="flex-1">
            {t('profiles.login.back')}
          </Button>
        {/if}
        <Button type="submit" disabled={isPending} class="flex-1">
          {#if isPending}
            <Loader2 class="w-4 h-4 animate-spin" />
          {:else}
            <LogIn class="w-4 h-4" />
          {/if}
          {step === 'email'
            ? t('profiles.login.loginButton')
            : step === 'code'
              ? t('profiles.login.verifyButton')
              : t('profiles.login.setTokenButton')}
        </Button>
      </div>
      {#if step === 'email'}
        <div class="pt-4 border-t border-bambu-dark-tertiary">
          <button
            type="button"
            onclick={() => (step = 'token')}
            class="text-sm text-bambu-gray hover:text-white flex items-center gap-2 transition-colors"
          >
            <Key class="w-4 h-4" />
            {t('profiles.login.useToken')}
          </button>
        </div>
      {/if}
      {#if step === 'token'}
        <div class="pt-4 border-t border-bambu-dark-tertiary">
          <button
            type="button"
            onclick={() => (step = 'email')}
            class="text-sm text-bambu-gray hover:text-white flex items-center gap-2 transition-colors"
          >
            <LogIn class="w-4 h-4" />
            {t('profiles.login.useEmail')}
          </button>
        </div>
      {/if}
    </form>
  </CardContent>
</Card>
