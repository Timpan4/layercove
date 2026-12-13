<script lang="ts">
  import {
    Loader2,
    Check,
    AlertTriangle,
    Eye,
    EyeOff,
    Info,
    ChevronDown,
    ChevronRight,
    ArrowRightLeft,
    Trash2,
    ShieldCheck,
    Copy,
    Stethoscope,
  } from '@lucide/svelte';
  import { api, multiVirtualPrinterApi } from '../../../api/client';
  import { type VirtualPrinterConfig } from '../../../api/client';
  import { copyTextToClipboard } from '../../../utils/clipboard';
  import Card from './Card.svelte';
  import CardContent from './CardContent.svelte';
  import Button from '../../Button.svelte';
  import ConfirmModal from './ConfirmModal.svelte';
  import VirtualPrinterDiagnosticModal from './VirtualPrinterDiagnosticModal.svelte';
  import { untrack } from 'svelte';
  import { t } from '../../i18n';
  import { showToast } from '../../toast.svelte';
  import { queryClient, createQuery, createMutation as mutation } from '../inventory/query.svelte';

  type LocalMode = 'archive' | 'review' | 'queue' | 'proxy';

  const MODE_LABELS: Record<string, string> = {
    archive: 'archive',
    review: 'review',
    queue: 'queue',
    proxy: 'proxy',
  };

  function normalizeMode(value: string | undefined): LocalMode {
    if (value === 'immediate') return 'archive';
    if (value === 'print_queue' || value === 'queue') return 'queue';
    if (value === 'archive' || value === 'review' || value === 'proxy') return value;
    return 'archive';
  }

  interface VirtualPrinterCardProps {
    printer: VirtualPrinterConfig;
    models: Record<string, string>;
  }

  let { printer, models }: VirtualPrinterCardProps = $props();

  let expanded = $state(true);

  let localEnabled = $state(untrack(() => printer.enabled));

  let localName = $state(untrack(() => printer.name));

  let localAccessCode = $state('');

  let localMode = $state.raw<LocalMode>(untrack(() => normalizeMode(printer.mode)));

  let localTargetPrinterId = $state.raw<number | null>(untrack(() => printer.target_printer_id));

  let localBindIp = $state(untrack(() => printer.bind_ip || ''));

  let localRemoteInterfaceIp = $state(untrack(() => printer.remote_interface_ip || ''));

  let localModel = $state(untrack(() => printer.model || ''));

  let localAutoDispatch = $state(untrack(() => printer.auto_dispatch ?? true));

  let localQueueForceColorMatch = $state(untrack(() => printer.queue_force_color_match ?? false));

  let localGcodeInjection = $state(untrack(() => printer.gcode_injection ?? false));

  let localTailscaleDisabled = $state(untrack(() => printer.tailscale_disabled ?? true));

  let showAccessCode = $state(false);

  let pendingAction = $state.raw<string | null>(null);

  let showDeleteConfirm = $state(false);

  let showDiagnostic = $state(false);

  let fqdnCopied = $state(false);

  // Host-level Tailscale identity (same for every VP) — shown inline on the card when
  // the user has marked this VP as "exposed over Tailscale". Cert handling does NOT
  // depend on this toggle; the slicer trusts the bambuddy CA the user imports once.
  const tailscaleStatusRequest = createQuery(() => ({
    queryKey: ['tailscale-status'],
    queryFn: multiVirtualPrinterApi.getTailscaleStatus,
    enabled: !localTailscaleDisabled,
    staleTime: 60_000,
  }));
  const { data: tailscaleStatus } = $derived(tailscaleStatusRequest.current);

  const tailscaleFqdn = $derived(tailscaleStatus?.available ? tailscaleStatus.fqdn : '');

  const tailscaleIp = $derived(tailscaleStatus?.available ? (tailscaleStatus.tailscale_ips?.[0] ?? '') : '');

  const handleCopyFqdn = async (e: MouseEvent) => {
    e.stopPropagation();
    const fqdn = tailscaleFqdn;
    if (!fqdn) return;
    const ok = await copyTextToClipboard(fqdn);
    if (ok) {
      fqdnCopied = true;
      showToast($t('printers.copied'));
      setTimeout(() => (fqdnCopied = false), 2000);
    } else {
      showToast($t('virtualPrinter.toast.copyFailed'), 'error');
    }
  };

  // Sync local state when props change (e.g., after backend auto-disable)
  $effect(() => {
    if (!pendingAction) {
      localEnabled = printer.enabled;
      localMode = normalizeMode(printer.mode);
      localName = printer.name;
      localTargetPrinterId = printer.target_printer_id;
      localBindIp = printer.bind_ip || '';
      localRemoteInterfaceIp = printer.remote_interface_ip || '';
      localModel = printer.model || '';
      localAutoDispatch = printer.auto_dispatch ?? true;
      localQueueForceColorMatch = printer.queue_force_color_match ?? false;
      localGcodeInjection = printer.gcode_injection ?? false;
      localTailscaleDisabled = printer.tailscale_disabled ?? true;
    }
  });

  // Fetch printers for dropdown
  const printersRequest = createQuery(() => ({
    queryKey: ['printers'],
    queryFn: api.getPrinters,
  }));
  const { data: printers } = $derived(printersRequest.current);

  // Fetch network interfaces
  const networkInterfacesRequest = createQuery(() => ({
    queryKey: ['network-interfaces'],
    queryFn: () => api.getNetworkInterfaces().then((res) => res.interfaces),
  }));
  const { data: networkInterfaces } = $derived(networkInterfacesRequest.current);

  const updateMutation = mutation({
    mutationFn: (data: Parameters<typeof multiVirtualPrinterApi.update>[1]) =>
      multiVirtualPrinterApi.update(printer.id, data),
    scope: { id: untrack(() => `virtual-printer-${printer.id}`) },
    onSuccess: async () => {
      await queryClient.invalidateQueries({ queryKey: ['virtual-printers'] });
      showToast($t('virtualPrinter.toast.updated'));
      pendingAction = null;
    },
    onError: (error: Error) => {
      showToast(error.message || $t('virtualPrinter.toast.failedToUpdate'), 'error');
      localEnabled = printer.enabled;
      localMode = normalizeMode(printer.mode);
      localTargetPrinterId = printer.target_printer_id;
      localBindIp = printer.bind_ip || '';
      localTailscaleDisabled = printer.tailscale_disabled ?? true;
      pendingAction = null;
    },
  });

  const deleteMutation = mutation({
    mutationFn: () => multiVirtualPrinterApi.remove(printer.id),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['virtual-printers'] });
      showToast($t('virtualPrinter.toast.deleted'));
      showDeleteConfirm = false;
    },
    onError: (error: Error) => {
      showToast(error.message || $t('virtualPrinter.toast.failedToDelete'), 'error');
      showDeleteConfirm = false;
    },
  });

  const handleToggleEnabled = (e: MouseEvent) => {
    e.stopPropagation();
    const newEnabled = !localEnabled;
    if (newEnabled) {
      if (!localBindIp) {
        showToast($t('virtualPrinter.toast.bindIpRequired'), 'error');
        return;
      }
      if (localMode === 'proxy') {
        if (!localTargetPrinterId) {
          showToast($t('virtualPrinter.toast.targetPrinterRequired'), 'error');
          return;
        }
      } else {
        if (!localAccessCode && !printer.access_code_set) {
          showToast($t('virtualPrinter.toast.accessCodeRequired'), 'error');
          return;
        }
      }
    }
    localEnabled = newEnabled;
    pendingAction = 'toggle';
    updateMutation.mutate({ enabled: newEnabled });
  };

  const handleNameChange = () => {
    if (pendingAction || !localName.trim() || localName.trim() === printer.name) return;
    pendingAction = 'name';
    updateMutation.mutate({ name: localName.trim() });
  };

  const handleAccessCodeChange = () => {
    if (!localAccessCode) {
      showToast($t('virtualPrinter.toast.accessCodeEmpty'), 'error');
      return;
    }
    if (localAccessCode.length !== 8) {
      showToast($t('virtualPrinter.toast.accessCodeLength'), 'error');
      return;
    }
    pendingAction = 'accessCode';
    updateMutation.mutate({ access_code: localAccessCode });
    localAccessCode = '';
  };

  const handleModeChange = (mode: LocalMode) => {
    localMode = mode;
    pendingAction = 'mode';
    updateMutation.mutate({ mode });
  };

  const handleModelChange = (model: string) => {
    localModel = model;
    pendingAction = 'model';
    updateMutation.mutate({ model });
  };

  const handleTargetPrinterChange = (printerId: number) => {
    // The new target's access code becomes this VP's access code on the
    // backend write. If the slicer was already bound with the old code,
    // it has to rebind; flag this so the user doesn't sit there confused.
    const previousCode = targetPrinter?.access_code;
    const nextCode = printers?.find((p) => p.id === printerId)?.access_code;
    localTargetPrinterId = printerId;
    pendingAction = 'targetPrinter';
    updateMutation.mutate(
      { target_printer_id: printerId },
      {
        onSuccess: () => {
          if (previousCode && nextCode && previousCode !== nextCode) {
            showToast($t('virtualPrinter.toast.targetCodeChangedRebind'), 'info');
          }
        },
      },
    );
  };

  const handleRemoteInterfaceChange = (ip: string) => {
    localRemoteInterfaceIp = ip;
    pendingAction = 'remoteInterface';
    updateMutation.mutate({ remote_interface_ip: ip });
  };

  const isRunning = $derived(printer.status?.running || false);

  const modeLabel = $derived($t(`virtualPrinter.mode.${MODE_LABELS[localMode] || 'archive'}`));

  const targetPrinter = $derived(printers?.find((p) => p.id === localTargetPrinterId));

  const targetPrinterName = $derived(targetPrinter?.name);

  // The bridge in non-proxy modes (and the transparent relay in proxy mode)
  // forwards the slicer's auth bytes to the real printer, so the VP's access
  // code is always the target's. When a target is set, the card surfaces the
  // target's code read-only — the user types it into the slicer, but can't
  // diverge it from the printer.
  const inheritsAccessCodeFromTarget = $derived(!!localTargetPrinterId);

  const inheritedAccessCode = $derived(
    inheritsAccessCodeFromTarget ? (targetPrinter?.access_code ?? '') : '',
  );
</script>

<Card>
  <fieldset class="min-w-0" disabled={pendingAction !== null}>
  <!-- Collapsed header - always visible, clickable to expand -->
  <div class="px-4 py-3 flex items-center gap-3">
    <button
      class="flex flex-1 items-center gap-3 min-w-0 cursor-pointer select-none"
      aria-expanded={expanded}
      onclick={() => (expanded = !expanded)}
    >
      <span class="text-bambu-gray flex-shrink-0">
        {#if expanded}<ChevronDown class="w-4 h-4" />{:else}<ChevronRight class="w-4 h-4" />{/if}
      </span>
      <span
        class={`w-2 h-2 rounded-full flex-shrink-0 ${isRunning ? 'bg-green-400 animate-pulse' : 'bg-gray-500'}`}
      ></span>
      <span class="text-white font-medium truncate">{printer.name}</span>
      <span class="text-xs text-bambu-gray flex-shrink-0">{modeLabel}</span>
      {#if printer.model_name}<span class="text-xs text-bambu-gray flex-shrink-0">
          {printer.model_name}
        </span>{/if}
      {#if targetPrinterName}<span class="text-xs text-bambu-gray flex-shrink-0 truncate">
          {#if localMode === 'proxy'}<ArrowRightLeft class="w-3 h-3 inline mr-1" />{/if}
          {targetPrinterName}
        </span>{/if}
      {#if localBindIp}<span class="text-[10px] text-bambu-gray flex-shrink-0 font-mono">
          {localBindIp}
        </span>{/if}
      {#if localRemoteInterfaceIp}<span class="text-[10px] text-bambu-gray flex-shrink-0 font-mono">
          {localRemoteInterfaceIp}
        </span>{/if}
    </button>
    <div class="ml-auto flex items-center gap-2 flex-shrink-0">
      <button
        role="switch"
        aria-label={printer.name}
        aria-checked={localEnabled}
        onclick={handleToggleEnabled}
        disabled={pendingAction === 'toggle'}
        class={`relative w-10 h-5 rounded-full transition-colors ${
          localEnabled ? 'bg-bambu-green' : 'bg-bambu-dark-tertiary'
        } ${pendingAction === 'toggle' ? 'opacity-50' : ''}`}
      >
        <span
          class={`absolute top-0.5 left-0.5 w-4 h-4 bg-white rounded-full transition-transform ${
            localEnabled ? 'translate-x-5' : ''
          }`}
        ></span>
      </button>
    </div>
  </div>

  <!-- Expanded content -->
  {#if expanded}<CardContent className="pt-0 space-y-4">
      <div class="border-t border-bambu-dark-tertiary"></div>

      <!-- Name + delete -->
      <div class="flex items-center gap-2">
        <input
          type="text"
          value={localName}
          oninput={(e) => (localName = e.currentTarget.value)}
          onblur={handleNameChange}
          onkeydown={(e) => e.key === 'Enter' && handleNameChange()}
          class="flex-1 text-sm text-white bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-md px-3 py-1.5 focus:border-bambu-green focus:outline-none"
        />
        <button
          onclick={() => (showDiagnostic = true)}
          class="p-1.5 text-bambu-gray hover:text-bambu-green transition-colors flex-shrink-0"
          title={$t('vpDiagnostic.runButton')}
        >
          <Stethoscope class="w-4 h-4" />
        </button>
        <button
          onclick={() => (showDeleteConfirm = true)}
          class="p-1.5 text-bambu-gray hover:text-red-600 dark:hover:text-red-400 transition-colors flex-shrink-0"
          title={$t('common.delete')}
        >
          <Trash2 class="w-4 h-4" />
        </button>
      </div>

      <!-- Tailscale identity (host-level) + serial — compact info row.
                Shown only when this VP is marked Tailscale-exposed AND the daemon is up. -->
      <div class="flex items-center gap-2 -mt-2">
        {#if tailscaleFqdn}<span
            class="flex items-center gap-1 text-green-700/80 dark:text-green-400/70 min-w-0"
          >
            <ShieldCheck class="w-3.5 h-3.5 flex-shrink-0" />
            <span class="font-mono text-xs truncate">
              {tailscaleIp ? `${tailscaleIp} (${tailscaleFqdn})` : tailscaleFqdn}
            </span>
            <button
              onclick={handleCopyFqdn}
              class="p-0.5 rounded hover:bg-bambu-dark-tertiary text-bambu-gray hover:text-white transition-colors flex-shrink-0"
              title={fqdnCopied ? $t('printers.copied') : $t('printers.copyToClipboard')}
            >
              {#if fqdnCopied}<Check class="w-3.5 h-3.5 text-bambu-green" />{:else}<Copy
                  class="w-3.5 h-3.5"
                />{/if}
            </button>
          </span>{/if}
        <span class="text-xs text-bambu-gray font-mono ml-auto flex-shrink-0">{printer.serial}</span>
      </div>

      <!-- Mode -->
      <div>
        <div class="text-white text-sm font-medium mb-2">{$t('virtualPrinter.mode.title')}</div>
        <div class="grid grid-cols-2 gap-2">
          {#each ['archive', 'review', 'queue', 'proxy'] as const as mode (mode)}
            <button
              onclick={() => handleModeChange(mode)}
              disabled={pendingAction === 'mode'}
              class={`p-2 rounded-lg border text-left transition-colors ${
                localMode === mode
                  ? mode === 'proxy'
                    ? 'border-blue-500 bg-blue-500/10'
                    : 'border-bambu-green bg-bambu-green/10'
                  : 'border-bambu-dark-tertiary hover:border-bambu-gray'
              }`}
            >
              <div class="flex items-center gap-1.5 text-white text-xs font-medium">
                {#if mode === 'proxy'}<ArrowRightLeft class="w-3 h-3" />{/if}
                {$t(`virtualPrinter.mode.${MODE_LABELS[mode]}`)}
              </div>
              <div class="text-[10px] text-bambu-gray">
                {$t(`virtualPrinter.mode.${MODE_LABELS[mode]}Desc`)}
              </div>
            </button>
          {/each}
        </div>
      </div>

      <!-- Auto-dispatch toggle - only for queue mode -->
      {#if localMode === 'queue'}<div class="pt-2 border-t border-bambu-dark-tertiary">
          <div class="flex items-center justify-between gap-3">
            <div class="min-w-0">
              <div class="text-white text-sm font-medium">{$t('virtualPrinter.autoDispatch.title')}</div>
              <div class="text-[10px] text-bambu-gray">{$t('virtualPrinter.autoDispatch.description')}</div>
            </div>
            <button
              role="switch"
              aria-checked={localAutoDispatch}
              aria-label={$t('virtualPrinter.autoDispatch.title')}
              onclick={() => {
                const newVal = !localAutoDispatch;
                localAutoDispatch = newVal;
                pendingAction = 'autoDispatch';
                updateMutation.mutate({ auto_dispatch: newVal });
              }}
              disabled={pendingAction === 'autoDispatch'}
              class={`relative w-10 h-5 rounded-full transition-colors flex-shrink-0 ${
                localAutoDispatch ? 'bg-bambu-green' : 'bg-bambu-dark-tertiary'
              } ${pendingAction === 'autoDispatch' ? 'opacity-50' : ''}`}
            >
              <span
                class={`absolute top-0.5 left-0.5 w-4 h-4 bg-white rounded-full transition-transform ${
                  localAutoDispatch ? 'translate-x-5' : ''
                }`}
              ></span>
            </button>
          </div>
        </div>{/if}

      <!-- Force-color-match toggle - only for queue mode (#1188) -->
      {#if localMode === 'queue'}<div class="pt-2 border-t border-bambu-dark-tertiary">
          <div class="flex items-center justify-between gap-3">
            <div class="min-w-0">
              <div class="text-white text-sm font-medium">
                {$t('virtualPrinter.queueForceColorMatch.title')}
              </div>
              <div class="text-[10px] text-bambu-gray">
                {$t('virtualPrinter.queueForceColorMatch.description')}
              </div>
            </div>
            <button
              role="switch"
              aria-checked={localQueueForceColorMatch}
              aria-label={$t('virtualPrinter.queueForceColorMatch.title')}
              onclick={() => {
                const newVal = !localQueueForceColorMatch;
                localQueueForceColorMatch = newVal;
                pendingAction = 'queueForceColorMatch';
                updateMutation.mutate({ queue_force_color_match: newVal });
              }}
              disabled={pendingAction === 'queueForceColorMatch'}
              class={`relative w-10 h-5 rounded-full transition-colors flex-shrink-0 ${
                localQueueForceColorMatch ? 'bg-bambu-green' : 'bg-bambu-dark-tertiary'
              } ${pendingAction === 'queueForceColorMatch' ? 'opacity-50' : ''}`}
            >
              <span
                class={`absolute top-0.5 left-0.5 w-4 h-4 bg-white rounded-full transition-transform ${
                  localQueueForceColorMatch ? 'translate-x-5' : ''
                }`}
              ></span>
            </button>
          </div>
        </div>{/if}

      <!-- G-code injection toggle - only for queue mode (#1516) -->
      {#if localMode === 'queue'}<div class="pt-2 border-t border-bambu-dark-tertiary">
          <div class="flex items-center justify-between gap-3">
            <div class="min-w-0">
              <div class="text-white text-sm font-medium">{$t('virtualPrinter.gcodeInjection.title')}</div>
              <div class="text-[10px] text-bambu-gray">{$t('virtualPrinter.gcodeInjection.description')}</div>
            </div>
            <button
              role="switch"
              aria-checked={localGcodeInjection}
              aria-label={$t('virtualPrinter.gcodeInjection.title')}
              onclick={() => {
                const newVal = !localGcodeInjection;
                localGcodeInjection = newVal;
                pendingAction = 'gcodeInjection';
                updateMutation.mutate({ gcode_injection: newVal });
              }}
              disabled={pendingAction === 'gcodeInjection'}
              class={`relative w-10 h-5 rounded-full transition-colors flex-shrink-0 ${
                localGcodeInjection ? 'bg-bambu-green' : 'bg-bambu-dark-tertiary'
              } ${pendingAction === 'gcodeInjection' ? 'opacity-50' : ''}`}
            >
              <span
                class={`absolute top-0.5 left-0.5 w-4 h-4 bg-white rounded-full transition-transform ${
                  localGcodeInjection ? 'translate-x-5' : ''
                }`}
              ></span>
            </button>
          </div>
        </div>{/if}

      <!-- Tailscale toggle -->
      <div class="pt-2 border-t border-bambu-dark-tertiary">
        <div class="flex items-center justify-between gap-3">
          <div class="min-w-0">
            <div class="text-white text-sm font-medium">{$t('virtualPrinter.tailscaleDisabled.title')}</div>
            <div class="text-[10px] text-bambu-gray">
              {$t('virtualPrinter.tailscaleDisabled.description')}
            </div>
          </div>
          <button
            role="switch"
            aria-checked={!localTailscaleDisabled}
            aria-label={$t('virtualPrinter.tailscaleDisabled.title')}
            onclick={() => {
              const newVal = !localTailscaleDisabled;
              localTailscaleDisabled = newVal;
              pendingAction = 'tailscaleDisabled';
              updateMutation.mutate({ tailscale_disabled: newVal });
            }}
            disabled={pendingAction === 'tailscaleDisabled'}
            class={`relative w-10 h-5 rounded-full transition-colors shrink-0 ${
              !localTailscaleDisabled ? 'bg-bambu-green' : 'bg-bambu-dark-tertiary'
            } ${pendingAction === 'tailscaleDisabled' ? 'opacity-50' : ''}`}
          >
            <span
              class={`absolute top-0.5 left-0.5 w-4 h-4 bg-white rounded-full transition-transform ${
                !localTailscaleDisabled ? 'translate-x-5' : ''
              }`}
            ></span>
          </button>
        </div>
      </div>

      <!-- Printer Model - for non-proxy modes -->
      {#if localMode !== 'proxy'}<div class="pt-2 border-t border-bambu-dark-tertiary">
          <div class="text-white text-sm font-medium mb-1">{$t('virtualPrinter.model.title')}</div>
          <p class="text-xs text-bambu-gray mb-2">{$t('virtualPrinter.model.description')}</p>
          <div class="relative">
            <select
              value={localModel}
              onchange={(e) => handleModelChange(e.currentTarget.value)}
              disabled={pendingAction === 'model'}
              class="w-full bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-md px-3 py-1.5 text-white text-sm appearance-none cursor-pointer disabled:opacity-50 pr-10"
            >
              {#each Object.entries(models) as [code, name] (code)}
                <option value={code}>{name} ({code})</option>
              {/each}
            </select>
            <ChevronDown
              class="absolute right-3 top-1/2 -translate-y-1/2 w-4 h-4 text-bambu-gray pointer-events-none"
            />
          </div>
        </div>{/if}

      <!-- Proxy mode: hint about using target printer's access code -->
      {#if localMode === 'proxy'}<div class="pt-2 border-t border-bambu-dark-tertiary">
          <div
            class="flex items-start gap-2 p-2 rounded bg-blue-50 border border-blue-300 dark:bg-blue-500/10 dark:border-blue-500/30"
          >
            <Info class="w-4 h-4 text-blue-600 dark:text-blue-400 flex-shrink-0 mt-0.5" />
            <p class="text-xs text-bambu-gray">
              {$t('virtualPrinter.proxy.accessCodeHint')}
            </p>
          </div>
        </div>{/if}

      <!-- Access Code - only for non-proxy modes -->
      {#if localMode !== 'proxy'}<div class="pt-2 border-t border-bambu-dark-tertiary">
          <div class="flex items-center gap-2 mb-2">
            <div class="text-white text-sm font-medium">{$t('virtualPrinter.accessCode.title')}</div>
            {#if inheritsAccessCodeFromTarget}<span
                class="flex items-center gap-1 text-xs text-blue-700 dark:text-blue-400"
              >
                <Info class="w-3 h-3" />
                {$t('virtualPrinter.accessCode.inheritedFromTarget')}
              </span>{:else}{#if printer.access_code_set}<span
                  class="flex items-center gap-1 text-xs text-green-700 dark:text-green-400"
                >
                  <Check class="w-3 h-3" />
                  {$t('virtualPrinter.accessCode.isSet')}
                </span>{:else}<span
                  class="flex items-center gap-1 text-xs text-yellow-700 dark:text-yellow-400"
                >
                  <AlertTriangle class="w-3 h-3" />
                  {$t('virtualPrinter.accessCode.notSet')}
                </span>{/if}{/if}
          </div>
          {#if inheritsAccessCodeFromTarget}
            <div class="relative">
              <input
                type={showAccessCode ? 'text' : 'password'}
                value={inheritedAccessCode}
                readonly
                aria-label={$t('virtualPrinter.accessCode.title')}
                class="w-full bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-md px-3 py-1.5 text-white text-sm pr-10 font-mono opacity-90 cursor-default"
              />
              <button
                onclick={() => (showAccessCode = !showAccessCode)}
                class="absolute right-2 top-1/2 -translate-y-1/2 text-bambu-gray hover:text-white"
                aria-label={showAccessCode
                  ? $t('virtualPrinter.accessCode.hide')
                  : $t('virtualPrinter.accessCode.reveal')}
              >
                {#if showAccessCode}<EyeOff class="w-4 h-4" />{:else}<Eye class="w-4 h-4" />{/if}
              </button>
            </div>
            <p class="text-xs text-bambu-gray mt-1">
              {$t('virtualPrinter.accessCode.derivedFromTargetHint')}
            </p>
          {:else}
            <div class="flex gap-2">
              <div class="relative flex-1">
                <input
                  type={showAccessCode ? 'text' : 'password'}
                  value={localAccessCode}
                  oninput={(e) => (localAccessCode = e.currentTarget.value)}
                  placeholder={printer.access_code_set
                    ? $t('virtualPrinter.accessCode.placeholderChange')
                    : $t('virtualPrinter.accessCode.placeholder')}
                  maxlength={8}
                  class="w-full bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-md px-3 py-1.5 text-white text-sm placeholder-bambu-gray pr-10 font-mono"
                />
                <button
                  onclick={() => (showAccessCode = !showAccessCode)}
                  class="absolute right-2 top-1/2 -translate-y-1/2 text-bambu-gray hover:text-white"
                >
                  {#if showAccessCode}<EyeOff class="w-4 h-4" />{:else}<Eye class="w-4 h-4" />{/if}
                </button>
              </div>
              <Button
                onclick={handleAccessCodeChange}
                disabled={!localAccessCode || pendingAction === 'accessCode'}
                variant="primary"
              >
                {#if pendingAction === 'accessCode'}<Loader2 class="w-4 h-4 animate-spin" />{:else}{$t(
                    'common.save',
                  )}{/if}
              </Button>
            </div>
            {#if localAccessCode}<p class="text-xs text-bambu-gray mt-1">
                <span
                  class={localAccessCode.length === 8
                    ? 'text-green-700 dark:text-green-400'
                    : 'text-yellow-700 dark:text-yellow-400'}
                >
                  {$t('virtualPrinter.accessCode.charCount', { count: localAccessCode.length })}
                </span>
              </p>{/if}
          {/if}
        </div>{/if}

      <!-- Target Printer -->
      <div class="pt-2 border-t border-bambu-dark-tertiary">
        <div class="text-white text-sm font-medium mb-2">{$t('virtualPrinter.targetPrinter.title')}</div>
        <div class="relative">
          <select
            value={localTargetPrinterId ?? ''}
            onchange={(e) => {
              const id = parseInt(e.currentTarget.value, 10);
              if (!isNaN(id)) handleTargetPrinterChange(id);
            }}
            disabled={pendingAction === 'targetPrinter'}
            class="w-full bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-md px-3 py-1.5 text-white text-sm appearance-none cursor-pointer disabled:opacity-50 pr-10"
          >
            <option value="" disabled={localTargetPrinterId != null}>{$t('virtualPrinter.targetPrinter.placeholder')}</option>
            {#each printers ?? [] as p (p.id)}
              <option value={p.id}>{p.name} ({p.ip_address})</option>
            {/each}
          </select>
          <ChevronDown
            class="absolute right-3 top-1/2 -translate-y-1/2 w-4 h-4 text-bambu-gray pointer-events-none"
          />
        </div>
      </div>

      <!-- Bind Interface -->
      <div class="pt-2 border-t border-bambu-dark-tertiary">
        <div class="text-white text-sm font-medium mb-1">{$t('virtualPrinter.bindIp.title')}</div>
        <div class="relative">
          <select
            value={localBindIp}
            onchange={(e) => {
              localBindIp = e.currentTarget.value;
              pendingAction = 'bindIp';
              updateMutation.mutate({ bind_ip: e.currentTarget.value });
            }}
            disabled={pendingAction === 'bindIp'}
            class="w-full bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-md px-3 py-1.5 text-white text-sm appearance-none cursor-pointer disabled:opacity-50 pr-10"
          >
            <option value="">{$t('virtualPrinter.bindIp.placeholder')}</option>
            {#each networkInterfaces ?? [] as iface (iface.ip)}
              <option value={iface.ip}>
                {iface.name} ({iface.ip}){iface.is_alias ? ' [alias]' : ''} - {iface.subnet}
              </option>
            {/each}
          </select>
          <ChevronDown
            class="absolute right-3 top-1/2 -translate-y-1/2 w-4 h-4 text-bambu-gray pointer-events-none"
          />
        </div>
        <p class="text-xs text-bambu-gray mt-1">{$t('virtualPrinter.bindIp.hint')}</p>
      </div>

      <!-- Remote Interface - always visible for configuration -->
      <div class="pt-2 border-t border-bambu-dark-tertiary">
        <div class="flex items-center gap-2 mb-1">
          <div class="text-white text-sm font-medium">{$t('virtualPrinter.remoteInterface.title')}</div>
          {#if localRemoteInterfaceIp}<span
              class="flex items-center gap-1 text-xs text-green-700 dark:text-green-400"
            >
              <Check class="w-3 h-3" />
            </span>{:else}<span
              class="flex items-center gap-1 text-xs text-bambu-gray"
              title={$t('virtualPrinter.remoteInterface.optional')}
            >
              <Info class="w-3 h-3" />
            </span>{/if}
        </div>
        <div class="relative">
          <select
            value={localRemoteInterfaceIp}
            onchange={(e) => handleRemoteInterfaceChange(e.currentTarget.value)}
            disabled={pendingAction === 'remoteInterface'}
            class="w-full bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-md px-3 py-1.5 text-white text-sm appearance-none cursor-pointer disabled:opacity-50 pr-10"
          >
            <option value="">{$t('virtualPrinter.remoteInterface.placeholder')}</option>
            {#each networkInterfaces ?? [] as iface (iface.ip)}
              <option value={iface.ip}>
                {iface.name} ({iface.ip}) - {iface.subnet}
              </option>
            {/each}
          </select>
          <ChevronDown
            class="absolute right-3 top-1/2 -translate-y-1/2 w-4 h-4 text-bambu-gray pointer-events-none"
          />
        </div>
      </div>
    </CardContent>{/if}
  </fieldset>
</Card>

{#if showDeleteConfirm}<ConfirmModal
    title={$t('virtualPrinter.deleteConfirm.title')}
    message={$t('virtualPrinter.deleteConfirm.message', { name: printer.name })}
    variant="danger"
    confirmText={$t('common.delete')}
    isLoading={deleteMutation.isPending}
    onConfirm={() => deleteMutation.mutate()}
    onCancel={() => (showDeleteConfirm = false)}
  />{/if}

{#if showDiagnostic}<VirtualPrinterDiagnosticModal
    vpId={printer.id}
    vpName={printer.name}
    onClose={() => (showDiagnostic = false)}
  />{/if}
