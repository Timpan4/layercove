<script lang="ts">
  import { Shield, ShieldCheck, ShieldOff, AlertTriangle, XCircle, Loader2 } from '@lucide/svelte';
  import { api } from '../../../api/client';
  import { type EncryptionStatus } from '../../../api/client';
  import Card from './Card.svelte';
  import CardContent from './CardContent.svelte';
  import CardHeader from './CardHeader.svelte';
  import { t } from '../../i18n';
  import { createQuery } from '../inventory/query.svelte';

  const dataRequest = createQuery<EncryptionStatus>(() => ({
    queryKey: ['encryptionStatus'],
    queryFn: () => api.getEncryptionStatus(),
    // S5: bounded auto-recovery via refetchInterval backoff + manual recovery
    // via the "Retry" button rendered in the error branch below. Previously
    // a single 5xx blip killed the live status indicator until a full page
    // reload. The queryClient-level `retry` setting is left untouched so
    // operators (production) get the default 3 internal retries while tests
    // (which set retry:false) don't have to wait for them.
    refetchInterval: (query) => {
      if (!query.state.error) return 30_000;
      // After the first error, back off: 5s, 10s, 15s, then stop until the
      // user clicks Retry or the page reloads.
      const failures = query.state.fetchFailureCount ?? 0;
      if (failures <= 3) return Math.min(5_000 * Math.max(1, failures), 30_000);
      return false;
    },
  }));
  const { data, isLoading, isError, refetch } = $derived(dataRequest.current);

  const totalLegacy = $derived(
    !data ? 0 : data.legacy_plaintext_rows.oidc_providers + data.legacy_plaintext_rows.user_totp,
  );

  const totalEncrypted = $derived(
    !data ? 0 : data.encrypted_rows.oidc_providers + data.encrypted_rows.user_totp,
  );

  const status = $derived.by(() => {
    if (!data) return;
    let severityClasses: string;
    let icon;
    let iconClass;
    let statusLabel: string;
    let statusBody: string;
    if (data.decryption_broken) {
      severityClasses =
        'bg-red-100 dark:bg-red-500/20 border-red-400 dark:border-red-500/50 text-red-700 dark:text-red-400';
      icon = XCircle;
      iconClass = 'text-red-600 dark:text-red-400';
      statusLabel = $t('settings.encryption.decryptionBrokenTitle');
      statusBody = $t('settings.encryption.decryptionBrokenError', { count: totalEncrypted });
    } else if (data.key_source === 'generated') {
      severityClasses =
        'bg-amber-50 dark:bg-amber-500/10 border-amber-300 dark:border-amber-500/30 text-amber-700 dark:text-amber-400';
      icon = ShieldCheck;
      iconClass = 'text-amber-600 dark:text-amber-400';
      statusLabel = $t('settings.encryption.enabledGenerated');
      statusBody = $t('settings.encryption.backupHint');
    } else if (totalLegacy > 0) {
      severityClasses =
        'bg-amber-50 dark:bg-amber-500/10 border-amber-300 dark:border-amber-500/30 text-amber-700 dark:text-amber-400';
      icon = AlertTriangle;
      iconClass = 'text-amber-600 dark:text-amber-400';
      statusLabel =
        data.key_source === 'env'
          ? $t('settings.encryption.enabledFromEnv')
          : $t('settings.encryption.enabledFromFile');
      statusBody = $t('settings.encryption.legacyRowsWarning', { count: totalLegacy });
    } else if (data.key_configured) {
      severityClasses =
        'bg-green-100 dark:bg-green-500/20 border-green-300 dark:border-green-500/30 text-green-700 dark:text-green-400';
      icon = ShieldCheck;
      iconClass = 'text-green-600 dark:text-green-400';
      statusLabel =
        data.key_source === 'env'
          ? $t('settings.encryption.enabledFromEnv')
          : $t('settings.encryption.enabledFromFile');
      statusBody = $t('settings.encryption.allEncrypted');
    } else {
      severityClasses = 'bg-gray-500/20 border-gray-500/30 text-gray-400';
      icon = ShieldOff;
      iconClass = 'text-gray-400';
      statusLabel = $t('settings.encryption.notConfigured');
      statusBody = $t('settings.encryption.notConfiguredDesc');
    }
    return { severityClasses, icon, iconClass, statusLabel, statusBody };
  });

  // E4: show legacy-rows warning as a secondary alert when key is auto-generated
  // AND there are still unencrypted rows (both conditions can be true simultaneously).
  const showConcurrentLegacyWarning = $derived(
    !data ? 0 : data.key_source === 'generated' && totalLegacy > 0,
  );
</script>

{#if isLoading}
  <Card id="card-mfa-encryption" data-testid="encryption-status-card">
    <CardHeader>
      <div class="flex items-center gap-2">
        <Shield class="text-bambu-gray" size={20} />
        <h2 class="text-lg font-semibold">{$t('settings.encryption.title')}</h2>
      </div>
    </CardHeader>
    <CardContent>
      <div class="flex items-center gap-2 text-bambu-gray" data-testid="encryption-loading">
        <Loader2 class="animate-spin" size={16} />
        <span>{$t('common.loading')}</span>
      </div>
    </CardContent>
  </Card>
{:else}
  {#if isError || !data || !status}
    <Card id="card-mfa-encryption" data-testid="encryption-status-card">
      <CardHeader>
        <div class="flex items-center gap-2">
          <Shield class="text-bambu-gray" size={20} />
          <h2 class="text-lg font-semibold">{$t('settings.encryption.title')}</h2>
        </div>
      </CardHeader>
      <CardContent>
        <div class="text-red-700 dark:text-red-400" data-testid="encryption-error">
          {$t('common.errorLoading')}
        </div>
        <!-- S5: manual recovery button — the bounded auto-retry above stops
              after 3 consecutive failures so the operator needs an explicit
              way to reset polling without reloading the whole page. -->
        <button
          type="button"
          onclick={() => refetch()}
          class="mt-2 text-sm text-blue-700 dark:text-blue-400 underline hover:text-blue-800 dark:hover:text-blue-300"
          data-testid="encryption-retry-button"
        >
          {$t('common.retry')}
        </button>
      </CardContent>
    </Card>
  {:else}
    <Card id="card-mfa-encryption" data-testid="encryption-status-card">
      <CardHeader>
        <div class="flex items-center gap-2">
          <status.icon class={status.iconClass} size={20} />
          <h2 class="text-lg font-semibold">{$t('settings.encryption.title')}</h2>
        </div>
      </CardHeader>
      <CardContent>
        <div class={`p-3 border rounded-lg ${status.severityClasses}`} data-testid="encryption-status">
          <p class="font-medium mb-1">{status.statusLabel}</p>
          <p class="text-sm">{status.statusBody}</p>
        </div>
        {#if showConcurrentLegacyWarning}<div
            class="mt-2 p-3 border rounded-lg bg-amber-50 dark:bg-amber-500/10 border-amber-300 dark:border-amber-500/30 text-amber-700 dark:text-amber-400"
            data-testid="encryption-legacy-warning"
          >
            <p class="text-sm">{$t('settings.encryption.legacyRowsWarning', { count: totalLegacy })}</p>
          </div>{/if}
        {#if data.migration_error_count > 0}<div
            class="mt-2 p-3 border rounded-lg bg-amber-50 dark:bg-amber-500/10 border-amber-300 dark:border-amber-500/30 text-amber-700 dark:text-amber-400"
            data-testid="encryption-migration-warning"
          >
            <p class="text-sm">
              {$t('settings.encryption.migrationErrorWarning', { count: data.migration_error_count })}
            </p>
          </div>{/if}
        <div class="mt-4 grid grid-cols-2 gap-4 text-sm">
          <div>
            <p class="text-bambu-gray">{$t('settings.encryption.encryptedRowsLabel')}</p>
            <p class="font-medium">
              OIDC: {data.encrypted_rows.oidc_providers} · TOTP: {data.encrypted_rows.user_totp}
            </p>
          </div>
          <div>
            <p class="text-bambu-gray">{$t('settings.encryption.legacyRowsLabel')}</p>
            <p class="font-medium">
              OIDC: {data.legacy_plaintext_rows.oidc_providers} · TOTP: {data.legacy_plaintext_rows.user_totp}
            </p>
          </div>
        </div>
      </CardContent>
    </Card>
  {/if}
{/if}
