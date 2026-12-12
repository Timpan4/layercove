<script lang="ts">
  import { Loader2, ScanEye, Check, X, AlertTriangle, Info } from '@lucide/svelte';
  import { api } from '../../../api/client';
  import Card from './Card.svelte';
  import CardContent from './CardContent.svelte';
  import CardHeader from './CardHeader.svelte';
  import Button from '../../Button.svelte';
  import Toggle from './Toggle.svelte';
  import { t } from '../../i18n';
  import { showToast } from '../../toast.svelte';
  import { queryClient, createQuery, createMutation as mutation } from '../inventory/query.svelte';

  type TestResult = { ok: boolean; message: string } | null;

  let enabled = $state(false);

  let mlUrl = $state('');

  let sensitivity = $state.raw<'low' | 'medium' | 'high'>('medium');

  let action = $state.raw<'notify' | 'pause' | 'pause_and_off'>('notify');

  let pollInterval = $state(10);

  let enabledPrinters = $state.raw<number[] | null>(null);

  // null = all
  let testResult = $state.raw<TestResult>(null);

  let initialized = $state(false);

  const settingsRequest = createQuery(() => ({
    queryKey: ['settings'],
    queryFn: api.getSettings,
  }));
  const { data: settings } = $derived(settingsRequest.current);

  const statusRequest = createQuery(() => ({
    queryKey: ['obico-status'],
    queryFn: api.getObicoStatus,
    refetchInterval: 10000,
  }));
  const { data: status, refetch: refetchStatus } = $derived(statusRequest.current);

  const printersRequest = createQuery(() => ({
    queryKey: ['printers'],
    queryFn: api.getPrinters,
  }));
  const { data: printers } = $derived(printersRequest.current);

  $effect(() => {
    if (!settings) return;
    enabled = settings.obico_enabled ?? false;
    mlUrl = settings.obico_ml_url ?? '';
    sensitivity = settings.obico_sensitivity ?? 'medium';
    action = settings.obico_action ?? 'notify';
    pollInterval = settings.obico_poll_interval ?? 10;
    try {
      const list = settings.obico_enabled_printers
        ? (JSON.parse(settings.obico_enabled_printers) as number[])
        : null;
      enabledPrinters = Array.isArray(list) ? list : null;
    } catch {
      enabledPrinters = null;
    }
    initialized = true;
  });

  const saveMutation = mutation({
    mutationFn: () =>
      api.updateSettings({
        obico_enabled: enabled,
        obico_ml_url: mlUrl,
        obico_sensitivity: sensitivity,
        obico_action: action,
        obico_poll_interval: pollInterval,
        obico_enabled_printers: enabledPrinters === null ? '' : JSON.stringify(enabledPrinters),
      }),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['settings'] });
      queryClient.invalidateQueries({ queryKey: ['obico-status'] });
      showToast($t('settings.toast.settingsSaved'));
    },
  });

  // Auto-save on change (debounced)
  $effect(() => {
    if (!initialized || !settings) return;
    const changed =
      settings.obico_enabled !== enabled ||
      settings.obico_ml_url !== mlUrl ||
      settings.obico_sensitivity !== sensitivity ||
      settings.obico_action !== action ||
      settings.obico_poll_interval !== pollInterval ||
      settings.obico_enabled_printers !== (enabledPrinters === null ? '' : JSON.stringify(enabledPrinters));
    if (!changed) return;
    const id = setTimeout(() => saveMutation.mutate(), 500);
    return () => clearTimeout(id);
  });

  const handleTest = async () => {
    testResult = null;
    try {
      const res = await api.testObicoConnection(mlUrl);
      if (res.ok) {
        testResult = { ok: true, message: $t('failureDetection.testSuccess') };
      } else {
        testResult = {
          ok: false,
          message:
            res.error || `HTTP ${res.status_code ?? '?'} — ${res.body ?? $t('failureDetection.testFailed')}`,
        };
      }
    } catch (e: unknown) {
      testResult = { ok: false, message: e instanceof Error ? e.message : String(e) };
    }
  };

  const togglePrinter = (printerId: number, checked: boolean) => {
    if (enabledPrinters === null) {
      // switch from "all" to an explicit list
      const allIds = printers?.map((p) => p.id) ?? [];
      const next = checked ? allIds : allIds.filter((id) => id !== printerId);
      enabledPrinters = next;
      return;
    }
    if (checked) {
      enabledPrinters = [...enabledPrinters, printerId];
    } else {
      enabledPrinters = enabledPrinters.filter((id) => id !== printerId);
    }
  };
</script>

<div class="flex flex-col lg:flex-row gap-4 lg:gap-6">
  <div class="space-y-3 flex-1 lg:max-w-xl">
    <Card id="card-fd-ml">
      <CardHeader>
        <div class="flex items-center justify-between">
          <div class="flex items-center gap-2">
            <ScanEye class="w-5 h-5 text-bambu-green" />
            <h2 class="text-lg font-semibold text-white">{$t('failureDetection.title')}</h2>
          </div>
          <Toggle
            ariaLabel={$t('failureDetection.title')}
            checked={enabled}
            onChange={(value) => {
              enabled = value;
            }}
          />
        </div>
        <p class="text-sm text-bambu-gray mt-2">{$t('failureDetection.description')}</p>
      </CardHeader>
      <CardContent className="space-y-4">
        <div>
          <label for="obico-ml-url" class="block text-sm text-bambu-gray mb-1">
            {$t('failureDetection.mlUrl')}
          </label>
          <div class="flex gap-2">
            <input
              id="obico-ml-url"
              type="text"
              value={mlUrl}
              oninput={(e) => (mlUrl = e.currentTarget.value)}
              placeholder="http://192.168.1.10:3333"
              class="flex-1 bg-gray-800 border border-gray-700 rounded px-3 py-2 text-white text-sm"
              disabled={!enabled}
            />
            <Button onclick={handleTest} disabled={!mlUrl || saveMutation.isPending} variant="secondary">
              {$t('failureDetection.test')}
            </Button>
          </div>
          <p class="text-xs text-bambu-gray mt-1">{$t('failureDetection.mlUrlHint')}</p>
          {#if testResult}<div
              class={`flex items-start gap-2 mt-2 text-sm ${
                testResult.ok ? 'text-green-700 dark:text-green-400' : 'text-red-700 dark:text-red-400'
              }`}
            >
              {#if testResult.ok}<Check class="w-4 h-4 mt-0.5" />{:else}<X class="w-4 h-4 mt-0.5" />{/if}
              <span>{testResult.message}</span>
            </div>{/if}
        </div>

        <div>
          <label for="obico-sensitivity" class="block text-sm text-bambu-gray mb-1">
            {$t('failureDetection.sensitivity')}
          </label>
          <select
            id="obico-sensitivity"
            value={sensitivity}
            onchange={(e) => (sensitivity = e.currentTarget.value as 'low' | 'medium' | 'high')}
            disabled={!enabled}
            class="w-full bg-gray-800 border border-gray-700 rounded px-3 py-2 text-white text-sm"
          >
            <option value="low">{$t('failureDetection.sensitivityLow')}</option>
            <option value="medium">{$t('failureDetection.sensitivityMedium')}</option>
            <option value="high">{$t('failureDetection.sensitivityHigh')}</option>
          </select>
          <p class="text-xs text-bambu-gray mt-1">{$t('failureDetection.sensitivityHint')}</p>
        </div>

        <div>
          <label for="obico-action" class="block text-sm text-bambu-gray mb-1">
            {$t('failureDetection.action')}
          </label>
          <select
            id="obico-action"
            value={action}
            onchange={(e) => (action = e.currentTarget.value as 'notify' | 'pause' | 'pause_and_off')}
            disabled={!enabled}
            class="w-full bg-gray-800 border border-gray-700 rounded px-3 py-2 text-white text-sm"
          >
            <option value="notify">{$t('failureDetection.actionNotify')}</option>
            <option value="pause">{$t('failureDetection.actionPause')}</option>
            <option value="pause_and_off">{$t('failureDetection.actionPauseOff')}</option>
          </select>
        </div>

        <div>
          <label for="obico-poll-interval" class="block text-sm text-bambu-gray mb-1">
            {$t('failureDetection.pollInterval')}
          </label>
          <input
            id="obico-poll-interval"
            type="number"
            value={pollInterval}
            oninput={(e) => (pollInterval = Math.max(5, Math.min(120, Number(e.currentTarget.value) || 10)))}
            min={5}
            max={120}
            disabled={!enabled}
            class="w-full bg-gray-800 border border-gray-700 rounded px-3 py-2 text-white text-sm"
          />
          <p class="text-xs text-bambu-gray mt-1">{$t('failureDetection.pollIntervalHint')}</p>
        </div>

        {#if status && !status.external_url_configured && enabled}<div
            class="flex items-start gap-2 p-3 bg-amber-50 dark:bg-amber-900/30 border border-amber-300 dark:border-amber-700 rounded text-sm text-amber-800 dark:text-amber-200"
          >
            <AlertTriangle class="w-4 h-4 mt-0.5 flex-shrink-0" />
            <div>
              <div class="font-medium">{$t('failureDetection.externalUrlMissing')}</div>
              <div class="text-xs mt-1">{$t('failureDetection.externalUrlHint')}</div>
            </div>
          </div>{/if}
      </CardContent>
    </Card>

    <Card id="card-fd-perprinter">
      <CardHeader>
        <h2 class="text-lg font-semibold text-white">{$t('failureDetection.perPrinterTitle')}</h2>
        <p class="text-sm text-bambu-gray mt-1">{$t('failureDetection.perPrinterHint')}</p>
      </CardHeader>
      <CardContent className="space-y-2">
        <label class="flex items-center gap-2 text-sm">
          <input
            type="checkbox"
            checked={enabledPrinters === null}
            onchange={(e) =>
              (enabledPrinters = e.currentTarget.checked ? null : (printers?.map((p) => p.id) ?? []))}
            disabled={!enabled}
          />
          <span class="text-white">{$t('failureDetection.monitorAll')}</span>
        </label>
        {#if enabledPrinters !== null && printers}<div class="pl-5 space-y-1 border-l border-gray-700">
            {#each printers as p (p.id)}
              <label class="flex items-center gap-2 text-sm">
                <input
                  type="checkbox"
                  checked={enabledPrinters.includes(p.id)}
                  onchange={(e) => togglePrinter(p.id, e.currentTarget.checked)}
                  disabled={!enabled}
                />
                <span class="text-white">{p.name}</span>
              </label>
            {/each}
          </div>{/if}
      </CardContent>
    </Card>
  </div>

  <div class="space-y-3 flex-1 lg:max-w-xl">
    <Card id="card-fd-status">
      <CardHeader>
        <h2 class="text-lg font-semibold text-white">{$t('failureDetection.statusTitle')}</h2>
      </CardHeader>
      <CardContent>
        {#if !status}<div class="flex items-center gap-2 text-bambu-gray">
            <Loader2 class="w-4 h-4 animate-spin" />
            <span>{$t('common.loading')}</span>
          </div>{:else}<div class="space-y-3 text-sm">
            <div class="flex justify-between">
              <span class="text-bambu-gray">{$t('failureDetection.serviceRunning')}</span>
              <span
                class={status.is_running
                  ? 'text-green-700 dark:text-green-400'
                  : 'text-red-700 dark:text-red-400'}
              >
                {status.is_running ? $t('common.yes') : $t('common.no')}
              </span>
            </div>
            <div class="flex justify-between">
              <span class="text-bambu-gray">{$t('failureDetection.thresholds')}</span>
              <span class="text-white font-mono">
                {status.thresholds.low.toFixed(2)} / {status.thresholds.high.toFixed(2)}
              </span>
            </div>
            {#if status.last_error}<div class="flex items-start gap-2 text-red-700 dark:text-red-400">
                <X class="w-4 h-4 mt-0.5 flex-shrink-0" />
                <span class="break-words">{status.last_error}</span>
              </div>{/if}
            <div>
              <div class="text-bambu-gray mb-1">{$t('failureDetection.activePrinters')}</div>
              {#if Object.keys(status.per_printer).length === 0}<div class="text-bambu-gray italic text-xs">
                  {$t('failureDetection.noActivePrints')}
                </div>{:else}<div class="space-y-1">
                  {#each Object.entries(status.per_printer) as [pid, info]}
                    {@const printer = printers?.find((p) => String(p.id) === pid)}
                    {@const colorClass =
                      info.class === 'failure'
                        ? 'text-red-700 dark:text-red-400'
                        : info.class === 'warning'
                          ? 'text-amber-700 dark:text-amber-400'
                          : 'text-green-700 dark:text-green-400'}
                    <div class="flex justify-between">
                      <span class="text-white">{printer?.name ?? `Printer ${pid}`}</span>
                      <span class={`font-mono ${colorClass}`}>
                        {info.class} ({info.score.toFixed(3)}, {info.frame_count}f)
                      </span>
                    </div>
                  {/each}
                </div>{/if}
            </div>
          </div>{/if}
      </CardContent>
    </Card>

    <Card id="card-fd-history">
      <CardHeader>
        <div class="flex items-center justify-between">
          <h2 class="text-lg font-semibold text-white">{$t('failureDetection.historyTitle')}</h2>
          <button onclick={() => refetchStatus()} class="text-xs text-bambu-gray hover:text-white">
            {$t('common.refresh')}
          </button>
        </div>
      </CardHeader>
      <CardContent>
        {#if !status || status.history.length === 0}<div
            class="flex items-center gap-2 text-bambu-gray text-sm"
          >
            <Info class="w-4 h-4" />
            <span>{$t('failureDetection.noHistory')}</span>
          </div>{:else}<div class="space-y-1 max-h-96 overflow-y-auto text-xs font-mono">
            {#each status.history as ev}
              {@const printer = printers?.find((p) => p.id === ev.printer_id)}
              {@const colorClass =
                ev.class === 'failure'
                  ? 'text-red-700 dark:text-red-400'
                  : ev.class === 'warning'
                    ? 'text-amber-700 dark:text-amber-400'
                    : 'text-bambu-gray'}
              <div class="flex justify-between gap-2 py-1 border-b border-gray-800">
                <span class="text-bambu-gray">{new Date(ev.timestamp).toLocaleTimeString()}</span>
                <span class="text-white truncate">{printer?.name ?? `#${ev.printer_id}`}</span>
                <span class={colorClass}>
                  {ev.class}
                  {ev.score.toFixed(3)}
                </span>
              </div>
            {/each}
          </div>{/if}
      </CardContent>
    </Card>
  </div>
</div>
