<script lang="ts">
  import Modal from '../../Modal.svelte';
  import { X, Save, Loader2, Send, CheckCircle, XCircle } from '@lucide/svelte';
  import { api } from '../../../api/client';
  import {
    type NotificationProvider,
    type NotificationProviderCreate,
    type NotificationProviderUpdate,
    type ProviderType,
  } from '../../../api/client';
  import Button from '../../Button.svelte';
  import Toggle from './Toggle.svelte';
  import { untrack } from 'svelte';
  import { t } from '../../i18n';
  import { queryClient, createQuery, createMutation as mutation } from '../inventory/query.svelte';

  interface AddNotificationModalProps {
    provider?: NotificationProvider | null;
    onClose: () => void;
  }

  const PROVIDER_VALUES: ProviderType[] = [
    'email',
    'telegram',
    'discord',
    'ntfy',
    'pushover',
    'callmebot',
    'webhook',
    'homeassistant',
  ];

  let { provider, onClose }: AddNotificationModalProps = $props();

  const isEditing = $derived(!!provider);

  const providerTitle = $derived($t(isEditing ? 'notifications.editTitle' : 'notifications.addTitle'));

  let name = $state(untrack(() => provider?.name || ''));

  let providerType = $state.raw<ProviderType>(untrack(() => provider?.provider_type || 'email'));

  let printerId = $state.raw<number | null>(untrack(() => provider?.printer_id || null));

  let quietHoursEnabled = $state(untrack(() => provider?.quiet_hours_enabled || false));

  let quietHoursStart = $state(untrack(() => provider?.quiet_hours_start || '22:00'));

  let quietHoursEnd = $state(untrack(() => provider?.quiet_hours_end || '07:00'));

  // Daily digest
  let dailyDigestEnabled = $state(untrack(() => provider?.daily_digest_enabled || false));

  let dailyDigestTime = $state(untrack(() => provider?.daily_digest_time || '08:00'));

  // Event toggles
  let onPrintStart = $state(untrack(() => provider?.on_print_start ?? false));

  let onPrintComplete = $state(untrack(() => provider?.on_print_complete ?? true));

  let onPrintFailed = $state(untrack(() => provider?.on_print_failed ?? true));

  let onPrintStopped = $state(untrack(() => provider?.on_print_stopped ?? true));

  let onPrintProgress = $state(untrack(() => provider?.on_print_progress ?? false));

  let onPrinterOffline = $state(untrack(() => provider?.on_printer_offline ?? false));

  let onPrinterError = $state(untrack(() => provider?.on_printer_error ?? false));

  let onAiFailureDetection = $state(untrack(() => provider?.on_ai_failure_detection ?? false));

  let onFilamentLow = $state(untrack(() => provider?.on_filament_low ?? false));

  let onMaintenanceDue = $state(untrack(() => provider?.on_maintenance_due ?? false));

  let onStockReorderAlert = $state(untrack(() => provider?.on_stock_reorder_alert ?? false));

  let onStockBreakAlert = $state(untrack(() => provider?.on_stock_break_alert ?? false));

  let onBedCooled = $state(untrack(() => provider?.on_bed_cooled ?? false));

  let onFirstLayerComplete = $state(untrack(() => provider?.on_first_layer_complete ?? false));

  // Provider-specific config (scalar fields only — event_priorities is split out
  // into its own state because it's an object, not a string).
  let config = $state.raw<Record<string, string>>(
    untrack(() =>
      provider?.config
        ? Object.fromEntries(
            Object.entries(provider.config)
              .filter(([k]) => k !== 'event_priorities')
              .map(([k, v]) => [k, String(v)]),
          )
        : {},
    ),
  );

  // Per-event ntfy priority (#990). Map of event key → 1-5. Persisted into
  // config.event_priorities on save; only sent when the provider is ntfy.
  const initialEventPriorities = $derived(
    (() => {
      const raw = provider?.config?.event_priorities;
      if (!raw || typeof raw !== 'object') return {} as Record<string, number>;
      const out: Record<string, number> = {};
      for (const [k, v] of Object.entries(raw as Record<string, unknown>)) {
        const n = Number(v);
        if (Number.isInteger(n) && n >= 1 && n <= 5) out[k] = n;
      }
      return out;
    })(),
  );

  let eventPriorities = $state.raw<Record<string, number>>(untrack(() => initialEventPriorities));

  let testResult = $state.raw<{ success: boolean; message: string } | null>(null);

  let error = $state.raw<string | null>(null);

  // Fetch printers for linking
  const printersRequest = createQuery(() => ({
    queryKey: ['printers'],
    queryFn: api.getPrinters,
  }));
  const { data: printers } = $derived(printersRequest.current);

  const initialConfig = untrack(() => JSON.stringify(config));
  const unchanged = $derived(!!provider && providerType === provider.provider_type && JSON.stringify(config) === initialConfig);
  const maskedDraft = $derived(!unchanged && Object.values(config).some((value) => value === '********'));

  const testMutation = mutation({
    mutationFn: ({ type, fields, savedId }: { type: ProviderType; fields: typeof config; savedId?: number }) =>
      savedId !== undefined
        ? api.testNotificationProvider(savedId)
        : api.testNotificationConfig({ provider_type: type, config: fields }),
    onSuccess: (result, submitted) => {
      if (submitted.type !== providerType || submitted.fields !== config) return;
      testResult = result;
      error = null;
    },
    onError: (err: Error, submitted) => {
      if (submitted.type !== providerType || submitted.fields !== config) return;
      testResult = { success: false, message: err.message };
    },
  });

  // Create mutation
  const createMutation = mutation({
    mutationFn: (data: NotificationProviderCreate) => api.createNotificationProvider(data),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['notification-providers'] });
      onClose();
    },
    onError: (err: Error) => {
      error = err.message;
    },
  });

  // Update mutation
  const updateMutation = mutation({
    mutationFn: (data: NotificationProviderUpdate) => api.updateNotificationProvider(provider!.id, data),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['notification-providers'] });
      onClose();
    },
    onError: (err: Error) => {
      error = err.message;
    },
  });

  const handleSubmit = (e: SubmitEvent) => {
    e.preventDefault();
    error = null;

    if (!name.trim()) {
      error = $t('notifications.nameRequired');
      return;
    }

    // Validate provider-specific config
    const requiredFields = getRequiredFields(providerType);
    for (const field of requiredFields) {
      if (!config[field.key]?.trim()) {
        error = $t('notifications.fieldRequired', { field: field.label });
        return;
      }
    }

    const finalConfig: Record<string, unknown> =
      providerType === 'ntfy' && Object.keys(eventPriorities).length > 0
        ? { ...config, event_priorities: eventPriorities }
        : config;

    const data = {
      name: name.trim(),
      provider_type: providerType,
      config: finalConfig,
      printer_id: printerId,
      quiet_hours_enabled: quietHoursEnabled,
      quiet_hours_start: quietHoursEnabled ? quietHoursStart : null,
      quiet_hours_end: quietHoursEnabled ? quietHoursEnd : null,
      // Daily digest
      daily_digest_enabled: dailyDigestEnabled,
      daily_digest_time: dailyDigestEnabled ? dailyDigestTime : null,
      // Event toggles
      on_print_start: onPrintStart,
      on_print_complete: onPrintComplete,
      on_print_failed: onPrintFailed,
      on_print_stopped: onPrintStopped,
      on_print_progress: onPrintProgress,
      on_printer_offline: onPrinterOffline,
      on_printer_error: onPrinterError,
      on_ai_failure_detection: onAiFailureDetection,
      on_filament_low: onFilamentLow,
      on_maintenance_due: onMaintenanceDue,
      on_stock_reorder_alert: onStockReorderAlert,
      on_stock_break_alert: onStockBreakAlert,
      on_bed_cooled: onBedCooled,
      on_first_layer_complete: onFirstLayerComplete,
    };

    if (isEditing) {
      updateMutation.mutate(data);
    } else {
      createMutation.mutate(data);
    }
  };

  const isPending = $derived(createMutation.isPending || updateMutation.isPending);

  // Get config fields for each provider type
  const getConfigFields = (type: ProviderType) => {
    switch (type) {
      case 'callmebot':
        return [
          { key: 'phone', label: 'Phone Number', placeholder: '+1234567890', type: 'text', required: true },
          {
            key: 'apikey',
            label: 'API Key',
            placeholder: 'Your CallMeBot API key',
            type: 'text',
            required: true,
          },
        ];
      case 'ntfy':
        return [
          {
            key: 'server',
            label: 'Server URL',
            placeholder: 'https://ntfy.sh',
            type: 'text',
            required: false,
          },
          { key: 'topic', label: 'Topic', placeholder: 'my-bambuddy', type: 'text', required: true },
          {
            key: 'auth_token',
            label: 'Auth Token',
            placeholder: 'Optional authentication',
            type: 'password',
            required: false,
          },
        ];
      case 'pushover':
        return [
          {
            key: 'user_key',
            label: 'User Key',
            placeholder: 'Your Pushover user key',
            type: 'text',
            required: true,
          },
          {
            key: 'app_token',
            label: 'App Token',
            placeholder: 'Your Pushover app token',
            type: 'text',
            required: true,
          },
          { key: 'priority', label: 'Priority', placeholder: '0 (normal)', type: 'number', required: false },
        ];
      case 'telegram':
        return [
          {
            key: 'bot_token',
            label: 'Bot Token',
            placeholder: 'Bot token from @BotFather',
            type: 'password',
            required: true,
          },
          {
            key: 'chat_id',
            label: 'Chat ID',
            placeholder: 'Your chat or group ID',
            type: 'text',
            required: true,
          },
        ];
      case 'email':
        return [
          {
            key: 'smtp_server',
            label: 'SMTP Server',
            placeholder: 'smtp.gmail.com',
            type: 'text',
            required: true,
          },
          { key: 'smtp_port', label: 'SMTP Port', placeholder: '587', type: 'number', required: false },
          {
            key: 'security',
            label: 'Security',
            type: 'select',
            required: false,
            options: [
              { value: 'starttls', label: 'STARTTLS (Port 587)' },
              { value: 'ssl', label: 'SSL/TLS (Port 465)' },
              { value: 'none', label: 'None (Port 25)' },
            ],
          },
          {
            key: 'auth_enabled',
            label: 'Authentication',
            type: 'select',
            required: false,
            options: [
              { value: 'true', label: 'Enabled' },
              { value: 'false', label: 'Disabled' },
            ],
          },
          {
            key: 'username',
            label: 'Username',
            placeholder: 'your@email.com',
            type: 'text',
            required: false,
          },
          {
            key: 'password',
            label: 'Password',
            placeholder: 'App password',
            type: 'password',
            required: false,
          },
          {
            key: 'from_email',
            label: 'From Email',
            placeholder: 'your@email.com',
            type: 'text',
            required: true,
          },
          {
            key: 'to_email',
            label: 'To Email',
            placeholder: 'recipient@email.com',
            type: 'text',
            required: true,
          },
        ];
      case 'discord':
        return [
          {
            key: 'webhook_url',
            label: 'Webhook URL',
            placeholder: 'https://discord.com/api/webhooks/...',
            type: 'text',
            required: true,
          },
        ];
      case 'webhook':
        return [
          {
            key: 'webhook_url',
            label: 'Webhook URL',
            placeholder: 'https://example.com/webhook',
            type: 'text',
            required: true,
          },
          {
            key: 'payload_format',
            label: 'Payload Format',
            type: 'select',
            required: false,
            options: [
              { value: 'generic', label: 'Generic JSON' },
              { value: 'slack', label: 'Slack / Mattermost' },
            ],
          },
          {
            key: 'auth_header',
            label: 'Authorization',
            placeholder: 'Bearer token (optional)',
            type: 'password',
            required: false,
          },
          {
            key: 'field_title',
            label: 'Title Field Name',
            placeholder: 'title',
            type: 'text',
            required: false,
            showIf: (cfg: Record<string, string>) => cfg.payload_format !== 'slack',
          },
          {
            key: 'field_message',
            label: 'Message Field Name',
            placeholder: 'message',
            type: 'text',
            required: false,
            showIf: (cfg: Record<string, string>) => cfg.payload_format !== 'slack',
          },
        ];
      case 'homeassistant':
        return [
          {
            key: 'service',
            label: 'Home Assistant Service',
            placeholder: 'notify.mobile_app_myphone',
            type: 'text',
            required: false,
          },
        ];
      default:
        return [];
    }
  };

  const getRequiredFields = (type: ProviderType) => {
    return getConfigFields(type).filter((f) => f.required);
  };

  const configFields = $derived(getConfigFields(providerType));
</script>

<Modal label={providerTitle} close={onClose} class="max-w-lg">
    <!-- Header -->
    <div class="flex items-center justify-between px-6 py-4 border-b border-bambu-dark-tertiary">
      <h2 class="text-lg font-semibold text-white">
        {providerTitle}
      </h2>
      <button
        onclick={onClose}
        aria-label={$t('common.close')}
        class="text-bambu-gray hover:text-white transition-colors"
      >
        <X class="w-5 h-5" />
      </button>
    </div>

    <!-- Form -->
    <form onsubmit={handleSubmit} class="p-6 space-y-4">
      {#if error}<div
          class="p-3 bg-red-100 dark:bg-red-500/20 border border-red-300 dark:border-red-500/50 rounded-lg text-sm text-red-700 dark:text-red-400"
        >
          {error}
        </div>{/if}

      <!-- Name -->
      <div>
        <label for="notification-provider-name" class="block text-sm text-bambu-gray mb-1">
          {$t('notifications.nameLabel')}
        </label>
        <input
          type="text"
          id="notification-provider-name"
          value={name}
          oninput={(e) => (name = e.currentTarget.value)}
          placeholder={$t('notifications.namePlaceholder')}
          class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none"
        />
      </div>

      <!-- Provider Type -->
      <div>
        <label for="notification-provider-type" class="block text-sm text-bambu-gray mb-1">
          {$t('notifications.providerTypeLabel')}
        </label>
        <select
          id="notification-provider-type"
          value={providerType}
          onchange={(e) => {
            providerType = e.currentTarget.value as ProviderType;
            config = {}; // Reset config when changing type
            testResult = null;
          }}
          disabled={isEditing}
          class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none disabled:opacity-50"
        >
          {#each PROVIDER_VALUES as value (value)}
            <option {value}>
              {$t(`notifications.providerTypes.${value}`, value)}
            </option>
          {/each}
        </select>
        <p class="text-xs text-bambu-gray mt-1">
          {$t(`notifications.providerDescriptions.${providerType}`, '')}
        </p>
      </div>

      <!-- Provider-specific configuration -->
      <div
        class="space-y-3"
        role="group"
        aria-label={`${$t('notifications.configuration')}: ${$t(`notifications.providerTypes.${providerType}`, providerType)}`}
      >
        <p class="text-sm text-bambu-gray">{$t('notifications.configuration')}</p>
        {#each configFields.filter((field) => !('showIf' in field) || (field as { showIf?: (cfg: Record<string, string>) => boolean }).showIf?.(config) !== false) ?? [] as field (field.key)}
          <div>
            <label
              for={`notification-provider-${providerType}-${field.key}`}
              class="block text-sm text-bambu-gray mb-1"
            >
              {field.label}
              {#if field.required}{'*'}{/if}
            </label>
            {#if field.type === 'select' && 'options' in field && field.options}<select
                id={`notification-provider-${providerType}-${field.key}`}
                value={config[field.key] || field.options[0]?.value || ''}
                onchange={(e) => {
                  config = { ...config, [field.key]: e.currentTarget.value };
                  testResult = null;
                }}
                class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none"
              >
                {#each field.options as opt (opt.value)}
                  <option value={opt.value}>
                    {opt.label}
                  </option>
                {/each}
              </select>{:else}<input
                id={`notification-provider-${providerType}-${field.key}`}
                type={field.type}
                value={config[field.key] || ''}
                oninput={(e) => {
                  config = { ...config, [field.key]: e.currentTarget.value };
                  testResult = null;
                }}
                placeholder={field.placeholder}
                class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none"
              />{/if}
          </div>
        {/each}
      </div>

      {#if maskedDraft}
          <p class="text-sm text-bambu-gray">{$t('notifications.reenterCredentials', 'Re-enter credentials to test the edited configuration.')}</p>
        {/if}
      <div class="flex gap-2">
        <Button
          type="button"
          variant="secondary"
          onclick={() => {
            testResult = null;
            testMutation.mutate({ type: providerType, fields: config, savedId: unchanged ? provider?.id : undefined });
          }}
          disabled={maskedDraft || testMutation.isPending ||
            (getRequiredFields(providerType).length > 0 && !config[getRequiredFields(providerType)[0]?.key])}
          class="flex-1"
        >
          {#if testMutation.isPending}<Loader2 class="w-4 h-4 animate-spin" />{:else}<Send
              class="w-4 h-4"
            />{/if}
          {$t('notifications.testConfiguration')}
        </Button>
      </div>

      <!-- Test Result -->
      {#if testResult}<div
          class={`p-3 rounded-lg flex items-center gap-2 ${
            testResult.success
              ? 'bg-bambu-green/20 border border-bambu-green/50 text-bambu-green'
              : 'bg-red-100 dark:bg-red-500/20 border border-red-300 dark:border-red-500/50 text-red-700 dark:text-red-400'
          }`}
        >
          {#if testResult.success}
            <CheckCircle class="w-5 h-5" />
            <span>{testResult.message}</span>
          {:else}
            <XCircle class="w-5 h-5" />
            <span>{testResult.message}</span>
          {/if}
        </div>{/if}

      <!-- Link to Printer -->
      <div>
        <label for="notification-provider-printer" class="block text-sm text-bambu-gray mb-1">
          {$t('notifications.printerFilter')}
        </label>
        <select
          id="notification-provider-printer"
          value={printerId ?? ''}
          onchange={(e) => (printerId = e.currentTarget.value ? Number(e.currentTarget.value) : null)}
          class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none"
        >
          <option value="">{$t('notifications.allPrinters')}</option>
          {#each printers ?? [] as p (p.id)}
            <option value={p.id}>
              {p.name}
            </option>
          {/each}
        </select>
        <p class="text-xs text-bambu-gray mt-1">
          {$t('notifications.onlyFromPrinter')}
        </p>
      </div>

      <!-- Quiet Hours -->
      <div class="space-y-2">
        <div class="flex items-center justify-between">
          <span class="text-sm text-white">{$t('notifications.quietHoursDnd')}</span>
          <Toggle
            checked={quietHoursEnabled}
            ariaLabel={`${providerTitle}: ${$t('notifications.quietHoursDnd')}`}
            onChange={(value) => {
              quietHoursEnabled = value;
            }}
          />
        </div>
        {#if quietHoursEnabled}<div class="grid grid-cols-2 gap-3">
            <div>
              <label for="notification-provider-quiet-start" class="block text-xs text-bambu-gray mb-1">
                {$t('notifications.quietStart')}
              </label>
              <input
                type="time"
                id="notification-provider-quiet-start"
                value={quietHoursStart}
                oninput={(e) => (quietHoursStart = e.currentTarget.value)}
                class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none"
              />
            </div>
            <div>
              <label for="notification-provider-quiet-end" class="block text-xs text-bambu-gray mb-1">
                {$t('notifications.quietEnd')}
              </label>
              <input
                type="time"
                id="notification-provider-quiet-end"
                value={quietHoursEnd}
                oninput={(e) => (quietHoursEnd = e.currentTarget.value)}
                class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none"
              />
            </div>
          </div>{/if}
      </div>

      <!-- Daily Digest -->
      <div class="space-y-2">
        <div class="flex items-center justify-between">
          <div>
            <span class="text-sm text-white">{$t('notifications.dailyDigestLabel')}</span>
            <p class="text-xs text-bambu-gray">{$t('notifications.batchNotifications')}</p>
          </div>
          <Toggle
            checked={dailyDigestEnabled}
            ariaLabel={`${providerTitle}: ${$t('notifications.dailyDigestLabel')}`}
            onChange={(value) => {
              dailyDigestEnabled = value;
            }}
          />
        </div>
        {#if dailyDigestEnabled}<div>
            <label for="notification-provider-digest-time" class="block text-xs text-bambu-gray mb-1">
              {$t('notifications.sendDigestAt')}
            </label>
            <input
              type="time"
              id="notification-provider-digest-time"
              value={dailyDigestTime}
              oninput={(e) => (dailyDigestTime = e.currentTarget.value)}
              class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none"
            />
            <p class="text-xs text-bambu-gray mt-1">
              {$t('notifications.digestCollected')}
            </p>
          </div>{/if}
      </div>

      <!-- Event Toggles -->
      <div class="space-y-3">
        <p class="text-sm text-bambu-gray">{$t('notifications.notificationEvents')}</p>

        <!-- Print Events -->
        <div class="space-y-2 p-3 bg-bambu-dark rounded-lg">
          <p class="text-xs text-bambu-gray uppercase tracking-wide mb-2">
            {$t('notifications.printEvents')}
          </p>
          <div class="grid grid-cols-2 gap-2">
            <div class="flex items-center justify-between">
              <span class="text-sm text-white">{$t('notifications.start')}</span>
              <Toggle
                checked={onPrintStart}
                ariaLabel={`${providerTitle}: ${$t('notifications.printEvents')}: ${$t('notifications.start')}`}
                onChange={(value) => {
                  onPrintStart = value;
                }}
              />
            </div>
            <div class="flex items-center justify-between">
              <span class="text-sm text-white">{$t('notifications.complete')}</span>
              <Toggle
                checked={onPrintComplete}
                ariaLabel={`${providerTitle}: ${$t('notifications.printEvents')}: ${$t('notifications.complete')}`}
                onChange={(value) => {
                  onPrintComplete = value;
                }}
              />
            </div>
            <div class="flex items-center justify-between">
              <span class="text-sm text-white">{$t('notifications.failed')}</span>
              <Toggle
                checked={onPrintFailed}
                ariaLabel={`${providerTitle}: ${$t('notifications.printEvents')}: ${$t('notifications.failed')}`}
                onChange={(value) => {
                  onPrintFailed = value;
                }}
              />
            </div>
            <div class="flex items-center justify-between">
              <span class="text-sm text-white">{$t('notifications.stopped')}</span>
              <Toggle
                checked={onPrintStopped}
                ariaLabel={`${providerTitle}: ${$t('notifications.printEvents')}: ${$t('notifications.stopped')}`}
                onChange={(value) => {
                  onPrintStopped = value;
                }}
              />
            </div>
            <div class="flex items-center justify-between col-span-2">
              <div>
                <span class="text-sm text-white">{$t('notifications.progress')}</span>
                <span class="text-xs text-bambu-gray ml-1">{$t('notifications.progressPercent')}</span>
              </div>
              <Toggle
                checked={onPrintProgress}
                ariaLabel={`${providerTitle}: ${$t('notifications.printEvents')}: ${$t('notifications.progress')}`}
                onChange={(value) => {
                  onPrintProgress = value;
                }}
              />
            </div>
            <div class="flex items-center justify-between col-span-2">
              <div>
                <span class="text-sm text-white">{$t('notifications.bedCooled')}</span>
                <span class="text-xs text-bambu-gray ml-1">{$t('notifications.bedCooledAfterPrint')}</span>
              </div>
              <Toggle
                checked={onBedCooled}
                ariaLabel={`${providerTitle}: ${$t('notifications.printEvents')}: ${$t('notifications.bedCooled')}`}
                onChange={(value) => {
                  onBedCooled = value;
                }}
              />
            </div>
            <div class="flex items-center justify-between col-span-2">
              <div>
                <span class="text-sm text-white">{$t('notifications.firstLayerCompleteLabel')}</span>
                <span class="text-xs text-bambu-gray ml-1">
                  {$t('notifications.firstLayerCompleteDescription')}
                </span>
              </div>
              <Toggle
                checked={onFirstLayerComplete}
                ariaLabel={`${providerTitle}: ${$t('notifications.printEvents')}: ${$t('notifications.firstLayerCompleteLabel')}`}
                onChange={(value) => {
                  onFirstLayerComplete = value;
                }}
              />
            </div>
          </div>
        </div>

        <!-- Printer Status Events -->
        <div class="space-y-2 p-3 bg-bambu-dark rounded-lg">
          <p class="text-xs text-bambu-gray uppercase tracking-wide mb-2">
            {$t('notifications.printerStatus')}
          </p>
          <div class="grid grid-cols-2 gap-2">
            <div class="flex items-center justify-between">
              <span class="text-sm text-white">{$t('notifications.offline')}</span>
              <Toggle
                checked={onPrinterOffline}
                ariaLabel={`${providerTitle}: ${$t('notifications.printerStatus')}: ${$t('notifications.offline')}`}
                onChange={(value) => {
                  onPrinterOffline = value;
                }}
              />
            </div>
            <div class="flex items-center justify-between">
              <span class="text-sm text-white">{$t('notifications.error')}</span>
              <Toggle
                checked={onPrinterError}
                ariaLabel={`${providerTitle}: ${$t('notifications.printerStatus')}: ${$t('notifications.error')}`}
                onChange={(value) => {
                  onPrinterError = value;
                }}
              />
            </div>
            <div class="flex items-center justify-between">
              <span class="text-sm text-white">{$t('notifications.aiFailureDetection')}</span>
              <Toggle
                checked={onAiFailureDetection}
                ariaLabel={`${providerTitle}: ${$t('notifications.printerStatus')}: ${$t('notifications.aiFailureDetection')}`}
                onChange={(value) => {
                  onAiFailureDetection = value;
                }}
              />
            </div>
            <div class="flex items-center justify-between">
              <span class="text-sm text-white">{$t('notifications.lowFilament')}</span>
              <Toggle
                checked={onFilamentLow}
                ariaLabel={`${providerTitle}: ${$t('notifications.printerStatus')}: ${$t('notifications.lowFilament')}`}
                onChange={(value) => {
                  onFilamentLow = value;
                }}
              />
            </div>
            <div class="flex items-center justify-between">
              <span class="text-sm text-white">{$t('notifications.maintenance')}</span>
              <Toggle
                checked={onMaintenanceDue}
                ariaLabel={`${providerTitle}: ${$t('notifications.printerStatus')}: ${$t('notifications.maintenance')}`}
                onChange={(value) => {
                  onMaintenanceDue = value;
                }}
              />
            </div>
          </div>
        </div>

        <!-- Inventory Stock Alerts -->
        <div class="space-y-2 p-3 bg-bambu-dark rounded-lg">
          <p class="text-xs text-bambu-gray uppercase tracking-wide mb-2">
            {$t('notifications.inventoryAlerts')}
          </p>
          <div class="grid grid-cols-1 gap-2">
            <div class="flex items-center justify-between">
              <div>
                <span class="text-sm text-white">{$t('notifications.stockReorderAlert')}</span>
                <span class="text-xs text-bambu-gray ml-1">
                  {$t('notifications.stockReorderAlertDescription')}
                </span>
              </div>
              <Toggle
                checked={onStockReorderAlert}
                ariaLabel={`${providerTitle}: ${$t('notifications.inventoryAlerts')}: ${$t('notifications.stockReorderAlert')}`}
                onChange={(value) => {
                  onStockReorderAlert = value;
                }}
              />
            </div>
            <div class="flex items-center justify-between">
              <div>
                <span class="text-sm text-white">{$t('notifications.stockBreakAlert')}</span>
                <span class="text-xs text-bambu-gray ml-1">
                  {$t('notifications.stockBreakAlertDescription')}
                </span>
              </div>
              <Toggle
                checked={onStockBreakAlert}
                ariaLabel={`${providerTitle}: ${$t('notifications.inventoryAlerts')}: ${$t('notifications.stockBreakAlert')}`}
                onChange={(value) => {
                  onStockBreakAlert = value;
                }}
              />
            </div>
          </div>
        </div>

        <!-- Per-event ntfy priority (#990) -->
        {#if providerType === 'ntfy'}{#snippet entityOptions0()}
            {@const enabledEvents = (() => {
              const enabledEvents: Array<{ key: string; label: string }> = [];
              if (onPrintStart)
                enabledEvents.push({ key: 'on_print_start', label: $t('notifications.start') });
              if (onPrintComplete)
                enabledEvents.push({ key: 'on_print_complete', label: $t('notifications.complete') });
              if (onPrintFailed)
                enabledEvents.push({ key: 'on_print_failed', label: $t('notifications.failed') });
              if (onPrintStopped)
                enabledEvents.push({ key: 'on_print_stopped', label: $t('notifications.stopped') });
              if (onPrintProgress)
                enabledEvents.push({ key: 'on_print_progress', label: $t('notifications.progress') });
              if (onBedCooled)
                enabledEvents.push({ key: 'on_bed_cooled', label: $t('notifications.bedCooled') });
              if (onFirstLayerComplete)
                enabledEvents.push({
                  key: 'on_first_layer_complete',
                  label: $t('notifications.firstLayerCompleteLabel'),
                });
              if (onPrinterOffline)
                enabledEvents.push({ key: 'on_printer_offline', label: $t('notifications.offline') });
              if (onPrinterError)
                enabledEvents.push({ key: 'on_printer_error', label: $t('notifications.error') });
              if (onAiFailureDetection)
                enabledEvents.push({
                  key: 'on_ai_failure_detection',
                  label: $t('notifications.aiFailureDetection'),
                });
              if (onFilamentLow)
                enabledEvents.push({ key: 'on_filament_low', label: $t('notifications.lowFilament') });
              if (onMaintenanceDue)
                enabledEvents.push({ key: 'on_maintenance_due', label: $t('notifications.maintenance') });
              if (onStockReorderAlert)
                enabledEvents.push({
                  key: 'on_stock_reorder_alert',
                  label: $t('notifications.stockReorderAlert'),
                });
              if (onStockBreakAlert)
                enabledEvents.push({
                  key: 'on_stock_break_alert',
                  label: $t('notifications.stockBreakAlert'),
                });
              return enabledEvents;
            })()}
            {#if enabledEvents.length > 0}
              <div
                class="space-y-2 p-3 bg-bambu-dark rounded-lg"
                role="group"
                aria-labelledby="notification-provider-event-priority-title"
              >
                <p
                  id="notification-provider-event-priority-title"
                  class="text-xs text-bambu-gray uppercase tracking-wide mb-1"
                >
                  {$t('notifications.eventPriority.sectionTitle')}
                </p>
                <p class="text-xs text-bambu-gray mb-2">{$t('notifications.eventPriority.helpNtfy')}</p>
                <div class="space-y-2">
                  {#each enabledEvents as ev (ev.key)}
                    <div class="flex items-center justify-between gap-3">
                      <label
                        for={`notification-provider-${providerType}-event-priority-${ev.key}`}
                        class="text-sm text-white"
                      >
                        {ev.label}
                      </label>
                      <select
                        id={`notification-provider-${providerType}-event-priority-${ev.key}`}
                        value={eventPriorities[ev.key] ?? 3}
                        onchange={(e) => {
                          const next = Number(e.currentTarget.value);
                          eventPriorities = { ...eventPriorities, [ev.key]: next };
                        }}
                        class="px-2 py-1 bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded text-sm text-white focus:border-bambu-green focus:outline-none"
                      >
                        <option value={1}>{$t('notifications.eventPriority.min')}</option>
                        <option value={2}>{$t('notifications.eventPriority.low')}</option>
                        <option value={3}>{$t('notifications.eventPriority.default')}</option>
                        <option value={4}>{$t('notifications.eventPriority.high')}</option>
                        <option value={5}>{$t('notifications.eventPriority.urgent')}</option>
                      </select>
                    </div>
                  {/each}
                </div>
              </div>
            {/if}
          {/snippet}
          {@render entityOptions0()}{/if}
      </div>

      <!-- Actions -->
      <div class="flex gap-3 pt-2">
        <Button type="button" variant="secondary" onclick={onClose} class="flex-1">
          {$t('notifications.cancel')}
        </Button>
        <Button type="submit" disabled={isPending} class="flex-1">
          {#if isPending}<Loader2 class="w-4 h-4 animate-spin" />{:else}<Save class="w-4 h-4" />{/if}
          {isEditing ? $t('notifications.save') : $t('notifications.add')}
        </Button>
      </div>
    </form>
</Modal>
