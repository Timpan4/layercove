<script lang="ts">
  import { untrack } from 'svelte';
  import { type Group, type OIDCProviderCreate } from '../../../api/client';
  import Button from '../../Button.svelte';
  import Toggle from './Toggle.svelte';
  import { t } from '../../i18n';

  let {
    initial,
    isEdit = false,
    groups = [],
    onSave,
    onCancel,
    isPending,
  }: {
    initial: OIDCProviderCreate;
    isEdit?: boolean;
    groups?: Group[];
    onSave: (data: OIDCProviderCreate) => void;
    onCancel: () => void;
    isPending: boolean;
  } = $props();

  const formId = $props.id();

  let form = $state.raw<OIDCProviderCreate>(untrack(() => initial));

  let secretChanged = $state(false);

  const set = (key: keyof OIDCProviderCreate, value: unknown) => (form = { ...form, [key]: value });

  const inputCls =
    'w-full px-4 py-3 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-lg text-white placeholder-bambu-gray focus:outline-none focus:ring-2 focus:ring-bambu-green/50 focus:border-bambu-green transition-colors text-sm';

  const labelCls = 'block text-sm font-medium text-white mb-1';

  const handleSave = () => {
    if (autoLinkOn && form.email_claim !== 'email') return;
    const payload = { ...form };
    if (isEdit && !secretChanged) {
      delete (payload as Partial<OIDCProviderCreate>).client_secret;
    }
    onSave(payload);
  };

  const autoLinkOn = $derived(form.auto_link_existing_accounts === true);

  const emailVerifiedOn = $derived(form.require_email_verified ?? true);
</script>

<div class="space-y-4">
  <div class="grid grid-cols-1 sm:grid-cols-2 gap-4">
    <div>
      <label for={`${formId}-name`} class={labelCls}>
        {$t('settings.oidc.form.name')} <span class="text-red-700 dark:text-red-400">*</span>
      </label>
      <input
        id={`${formId}-name`}
        class={inputCls}
        value={form.name}
        oninput={(e) => set('name', e.currentTarget.value)}
        placeholder="Google"
      />
    </div>
    <div>
      <label for={`${formId}-issuer-url`} class={labelCls}>
        {$t('settings.oidc.form.issuerUrl')} <span class="text-red-700 dark:text-red-400">*</span>
      </label>
      <input
        id={`${formId}-issuer-url`}
        class={inputCls}
        value={form.issuer_url}
        oninput={(e) => set('issuer_url', e.currentTarget.value)}
        placeholder="https://accounts.google.com"
      />
    </div>
    <div>
      <label for={`${formId}-client-id`} class={labelCls}>
        {$t('settings.oidc.form.clientId')} <span class="text-red-700 dark:text-red-400">*</span>
      </label>
      <input
        id={`${formId}-client-id`}
        class={inputCls}
        value={form.client_id}
        oninput={(e) => set('client_id', e.currentTarget.value)}
        placeholder="your-client-id"
      />
    </div>
    <div>
      <label for={`${formId}-client-secret`} class={labelCls}>
        {$t('settings.oidc.form.clientSecret')}
        {#if !isEdit}<span class="text-red-700 dark:text-red-400"> *</span>{/if}
        {#if isEdit}<span class="text-bambu-gray text-xs ml-1">
            ({$t('settings.oidc.form.secretHint')})
          </span>{/if}
      </label>
      <input
        id={`${formId}-client-secret`}
        class={inputCls}
        type="password"
        value={secretChanged ? form.client_secret : ''}
        placeholder={isEdit && !secretChanged ? '••••••••' : $t('settings.oidc.form.secretPlaceholder')}
        oninput={(e) => {
          secretChanged = true;
          set('client_secret', e.currentTarget.value);
        }}
      />
    </div>
    <div>
      <label for={`${formId}-scopes`} class={labelCls}>{$t('settings.oidc.form.scopes')}</label>
      <input
        id={`${formId}-scopes`}
        class={inputCls}
        value={form.scopes}
        oninput={(e) => set('scopes', e.currentTarget.value)}
        placeholder="openid email profile"
      />
    </div>
    <div>
      <label for={`${formId}-icon-url`} class={labelCls}>{$t('settings.oidc.form.iconUrl')}</label>
      <input
        id={`${formId}-icon-url`}
        class={inputCls}
        value={form.icon_url ?? ''}
        oninput={(e) => set('icon_url', e.currentTarget.value === '' ? null : e.currentTarget.value)}
        placeholder="https://..."
      />
    </div>
  </div>

  <div class="flex flex-wrap gap-6 pt-2">
    <label class="flex items-center gap-3 cursor-pointer">
      <Toggle ariaLabel={$t('settings.oidc.form.enabled')} checked={form.is_enabled ?? true} onChange={(v) => set('is_enabled', v)} />
      <span class="text-white text-sm">{$t('settings.oidc.form.enabled')}</span>
    </label>
    <label class="flex items-center gap-3 cursor-pointer">
      <Toggle ariaLabel={$t('settings.oidc.form.autoCreate')} checked={form.auto_create_users ?? false} onChange={(v) => set('auto_create_users', v)} />
      <div>
        <p class="text-white text-sm">{$t('settings.oidc.form.autoCreate')}</p>
        <p class="text-bambu-gray text-xs">{$t('settings.oidc.form.autoCreateDesc')}</p>
      </div>
    </label>
    <label class="flex items-center gap-3 cursor-pointer w-full">
      <Toggle ariaLabel={$t('settings.oidc.form.autoLink')}
        checked={form.auto_link_existing_accounts ?? false}
        onChange={(v) => {
          form = { ...form, auto_link_existing_accounts: v, require_email_verified: v || emailVerifiedOn };
        }}
      />
      <div>
        <p class="text-white text-sm">{$t('settings.oidc.form.autoLink')}</p>
        <p class="text-bambu-gray text-xs">{$t('settings.oidc.form.autoLinkDesc')}</p>
      </div>
    </label>
    <label class="flex items-center gap-3 cursor-pointer w-full">
      <Toggle ariaLabel={$t('settings.oidc.form.requireEmailVerified')}
        checked={emailVerifiedOn}
        onChange={(v) => set('require_email_verified', v)}
        disabled={autoLinkOn}
      />
      <div>
        <p class="text-white text-sm">{$t('settings.oidc.form.requireEmailVerified')}</p>
        <p class="text-bambu-gray text-xs">
          {#if autoLinkOn}{$t(
              'settings.oidc.form.requireEmailVerifiedAutoLink',
            )}{:else if emailVerifiedOn}{$t('settings.oidc.form.requireEmailVerifiedDesc')}{:else}<span
              class="text-red-700 dark:text-red-400"
            >
              {$t('settings.oidc.form.requireEmailVerifiedWarning')}
            </span>{/if}
        </p>
      </div>
    </label>
    <label class="flex items-center gap-3 cursor-pointer w-full">
      <Toggle ariaLabel={$t('settings.oidc.form.autologin')} checked={form.is_autologin ?? false} onChange={(v) => set('is_autologin', v)} />
      <div>
        <p class="text-white text-sm">{$t('settings.oidc.form.autologin')}</p>
        <p class="text-bambu-gray text-xs">{$t('settings.oidc.form.autologinDesc')}</p>
      </div>
    </label>
  </div>

  <div>
    <label for={`${formId}-email-claim`} class={labelCls}>{$t('settings.oidc.form.emailClaim')}</label>
    <input
      id={`${formId}-email-claim`}
      class={inputCls}
      value={form.email_claim}
      oninput={(e) => set('email_claim', e.currentTarget.value || 'email')}
      placeholder={$t('settings.oidc.form.emailClaimPlaceholder')}
    />
    <p class="text-bambu-gray text-xs mt-1">{$t('settings.oidc.form.emailClaimDesc')}</p>
    {#if autoLinkOn && form.email_claim !== 'email'}<p
        class="text-yellow-700 dark:text-yellow-400 text-xs mt-1"
      >
        {$t('settings.oidc.form.emailClaimCustomClaimAutoLinkWarning')}
      </p>{/if}
  </div>

  <div>
    <label for={`${formId}-default-group`} class={labelCls}>{$t('settings.oidc.form.defaultGroup')}</label>
    <select
      id={`${formId}-default-group`}
      class={inputCls}
      value={form.default_group_id ?? ''}
      onchange={(e) => set('default_group_id', e.currentTarget.value ? Number(e.currentTarget.value) : null)}
    >
      <option value="">{$t('settings.oidc.form.defaultGroupViewersFallback')}</option>
      {#each groups as g (g.id)}
        <option value={g.id}>{g.name}</option>
      {/each}
    </select>
    <p class="text-bambu-gray text-xs mt-1">{$t('settings.oidc.form.defaultGroupDesc')}</p>
  </div>

  <div class="flex gap-3 pt-2">
    <Button variant="secondary" onclick={onCancel} class="flex-1">
      {$t('common.cancel')}
    </Button>
    <Button
      variant="primary"
      class="flex-1"
      disabled={(autoLinkOn && form.email_claim !== 'email') || !form.name ||
        !form.issuer_url ||
        !form.client_id ||
        (!isEdit && !form.client_secret) ||
        (isEdit && secretChanged && !form.client_secret) ||
        isPending}
      onclick={handleSave}
    >
      {isPending ? $t('common.saving') : $t('common.save')}
    </Button>
  </div>
</div>
