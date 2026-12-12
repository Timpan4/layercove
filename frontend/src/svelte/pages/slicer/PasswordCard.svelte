<script lang="ts">
  import { Loader2, AlertCircle, Check, ArrowLeft } from '@lucide/svelte';
  import { type ConnectFlowProps } from './connections';
  import Button from '../../Button.svelte';
  import Card from './Card.svelte';
  import CardContent from './CardContent.svelte';
  let {
    passwordEmail,
    setPasswordEmail,
    passwordValue,
    setPasswordValue,
    passwordError,
    onSubmitPassword,
    onBack,
    isPasswordLoading,
    t,
  }: ConnectFlowProps = $props();
</script>

<Card>
  <CardContent className="p-6 max-w-md mx-auto">
    <button
      type="button"
      onclick={onBack}
      class="text-bambu-gray hover:text-white text-sm flex items-center gap-1 mb-4"
    >
      <ArrowLeft class="w-4 h-4" />
      {t('profiles.orcaCloud.back')}
    </button>
    <h2 class="text-xl font-bold text-white mb-4">{t('profiles.orcaCloud.password.title')}</h2>
    <form onsubmit={onSubmitPassword} class="space-y-4">
      <div>
        <label for="orca-password-email" class="block text-sm text-bambu-gray mb-1">
          {t('profiles.orcaCloud.password.email')}
        </label>
        <input
          id="orca-password-email"
          type="email"
          value={passwordEmail}
          oninput={(e) => setPasswordEmail(e.currentTarget.value)}
          placeholder={t('profiles.orcaCloud.password.emailPlaceholder')}
          class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded text-white text-sm focus:outline-none focus:border-bambu-green"
          disabled={isPasswordLoading}
          autocomplete="email"
        />
      </div>
      <div>
        <label for="orca-password-value" class="block text-sm text-bambu-gray mb-1">
          {t('profiles.orcaCloud.password.password')}
        </label>
        <input
          id="orca-password-value"
          type="password"
          value={passwordValue}
          oninput={(e) => setPasswordValue(e.currentTarget.value)}
          class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded text-white text-sm focus:outline-none focus:border-bambu-green"
          disabled={isPasswordLoading}
          autocomplete="current-password"
        />
      </div>
      {#if passwordError}
        <p class="text-sm text-red-700 dark:text-red-400 flex items-center gap-2">
          <AlertCircle class="w-4 h-4" />
          {passwordError}
        </p>
      {/if}
      <Button type="submit" disabled={isPasswordLoading || !passwordEmail.trim() || !passwordValue}>
        {#if isPasswordLoading}
          <Loader2 class="w-4 h-4 animate-spin" />
        {:else}
          <Check class="w-4 h-4" />
        {/if}
        {t('profiles.orcaCloud.password.submit')}
      </Button>
    </form>
  </CardContent>
</Card>
