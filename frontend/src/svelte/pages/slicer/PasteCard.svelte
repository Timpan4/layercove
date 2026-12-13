<script lang="ts">
  import { Loader2, AlertCircle, AlertTriangle, Check, ArrowLeft } from '@lucide/svelte';
  import { type ConnectFlowProps } from './connections';
  import Button from '../../Button.svelte';
  import Card from './Card.svelte';
  import CardContent from './CardContent.svelte';
  let {
    authUrl,
    pastedUrl,
    setPastedUrl,
    pasteError,
    onSubmitPaste,
    onBack,
    isFinishing,
    t,
  }: ConnectFlowProps & { authUrl: string } = $props();
</script>

<Card>
  <CardContent className="p-6">
    <button
      type="button"
      onclick={onBack}
      class="text-bambu-gray hover:text-white text-sm flex items-center gap-1 mb-4"
    >
      <ArrowLeft class="w-4 h-4" />
      {t('profiles.orcaCloud.back')}
    </button>
    <h2 class="text-xl font-bold text-white mb-4">{t('profiles.orcaCloud.paste.title')}</h2>
    <ol class="space-y-3 mb-6">
      <li class="flex gap-3">
        <span
          class="flex-shrink-0 w-7 h-7 rounded-full bg-bambu-dark-tertiary text-white text-sm font-bold flex items-center justify-center"
        >
          1
        </span>
        <p class="text-base text-white pt-0.5">{t('profiles.orcaCloud.paste.step1')}</p>
      </li>
      <li class="flex gap-3">
        <span
          class="flex-shrink-0 w-7 h-7 rounded-full bg-amber-100 dark:bg-amber-500/20 text-amber-700 dark:text-amber-400 text-sm font-bold flex items-center justify-center"
        >
          2
        </span>
        <div class="flex-1 p-3 bg-amber-500/10 border border-amber-500/40 rounded">
          <div class="flex items-start gap-2">
            <AlertTriangle class="w-5 h-5 text-amber-600 dark:text-amber-400 flex-shrink-0 mt-0.5" />
            <p class="text-base text-white font-medium">{t('profiles.orcaCloud.paste.step2')}</p>
          </div>
        </div>
      </li>
      <li class="flex gap-3">
        <span
          class="flex-shrink-0 w-7 h-7 rounded-full bg-bambu-dark-tertiary text-white text-sm font-bold flex items-center justify-center"
        >
          3
        </span>
        <p class="text-base text-white pt-0.5">{t('profiles.orcaCloud.paste.step3')}</p>
      </li>
    </ol>
    <div class="mb-4 p-3 bg-bambu-dark rounded border border-bambu-dark-tertiary">
      <p class="text-xs text-bambu-gray mb-1">{t('profiles.orcaCloud.paste.signInUrl')}</p>
      <a
        href={authUrl}
        target="_blank"
        rel="noopener noreferrer"
        class="text-bambu-green text-sm break-all hover:underline"
      >
        {authUrl}
      </a>
    </div>
    <form onsubmit={onSubmitPaste}>
      <label for="orca-callback-url" class="block text-sm text-bambu-gray mb-2">
        {t('profiles.orcaCloud.paste.label')}
      </label>
      <textarea
        id="orca-callback-url"
        value={pastedUrl}
        oninput={(e) => setPastedUrl(e.currentTarget.value)}
        placeholder={t('profiles.orcaCloud.paste.placeholder')}
        class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded text-white text-sm font-mono resize-none focus:outline-none focus:border-bambu-green"
        rows={3}
        disabled={isFinishing}></textarea>
      {#if pasteError}
        <p class="mt-2 text-sm text-red-700 dark:text-red-400 flex items-center gap-2">
          <AlertCircle class="w-4 h-4" />
          {pasteError}
        </p>
      {/if}
      <div class="mt-4 flex items-center gap-3">
        <Button type="submit" disabled={isFinishing || !pastedUrl.trim()}>
          {#if isFinishing}
            <Loader2 class="w-4 h-4 animate-spin" />
          {:else}
            <Check class="w-4 h-4" />
          {/if}
          {t('profiles.orcaCloud.paste.submit')}
        </Button>
      </div>
    </form>
  </CardContent>
</Card>
