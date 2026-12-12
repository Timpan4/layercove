<script lang="ts">
  import { X, Stethoscope, Loader2 } from '@lucide/svelte';
  import { api, type PrinterDiagnosticResult } from '../../../api/client';
  import DiagnosticChecklist from './DiagnosticChecklist.svelte';
  import { onMount } from 'svelte';
  import { t } from '../../i18n';
  import { createMutation as mutation } from '../inventory/query.svelte';

  type Connection = {
    ip_address: string;
    serial_number?: string;
    access_code?: string;
  };

  type ConnectionDiagnosticModalProps = {
    onClose: () => void;
    printerName?: string | null;
  } & ({ printerId: number } | { connection: Connection });

  let props: ConnectionDiagnosticModalProps = $props();

  const { onClose, printerName } = $derived(props);

  const printerId = $derived('printerId' in props ? props.printerId : undefined);

  const connection = $derived('connection' in props ? props.connection : undefined);

  const diagnose = mutation({
    mutationFn: (): Promise<PrinterDiagnosticResult> =>
      printerId !== undefined
        ? api.diagnosePrinter(printerId)
        : api.diagnoseConnection(connection as Connection),
  });

  onMount(() => {
    diagnose.mutate();
    // Run once on mount — re-running is the explicit "Retry" button.
  });

  $effect(() => {
    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') onClose();
    };
    window.addEventListener('keydown', handleKeyDown);
    return () => window.removeEventListener('keydown', handleKeyDown);
  });

  // Show elapsed time while provider-specific checks run. Reset on each run.
  let elapsedSeconds = $state(0);

  $effect(() => {
    if (!diagnose.isPending) {
      elapsedSeconds = 0;
      return;
    }
    const startedAt = Date.now();
    const interval = window.setInterval(() => {
      elapsedSeconds = Math.floor((Date.now() - startedAt) / 1000);
    }, 500);
    return () => window.clearInterval(interval);
  });

  const result = $derived(diagnose.data as PrinterDiagnosticResult | undefined);
</script>

<div
  role="presentation"
  class="fixed inset-0 bg-black/70 flex items-center justify-center z-50 p-4"
  onclick={onClose}
>
  <div
    role="presentation"
    class="bg-bambu-dark-secondary rounded-xl border border-bambu-dark-tertiary w-full max-w-lg flex flex-col max-h-[85vh]"
    onclick={(e) => e.stopPropagation()}
  >
    <div class="flex items-center justify-between px-6 py-4 border-b border-bambu-dark-tertiary">
      <div class="flex items-center gap-2 min-w-0">
        <Stethoscope class="w-5 h-5 text-bambu-green flex-shrink-0" />
        <h2 class="text-lg font-semibold text-white truncate">
          {$t('diagnostic.modalTitle', { name: printerName || '' })}
        </h2>
      </div>
      <button
        onclick={onClose}
        class="text-bambu-gray hover:text-white transition-colors"
        title={$t('common.close')}
      >
        <X class="w-5 h-5" />
      </button>
    </div>

    <div class="p-6 space-y-4 overflow-y-auto">
      {#if diagnose.isPending}<div class="space-y-1.5">
          <div class="flex items-center gap-2 text-bambu-gray">
            <Loader2 class="w-4 h-4 animate-spin" />
            <span>
              {elapsedSeconds > 0
                ? $t('diagnostic.runningElapsed', { elapsed: elapsedSeconds })
                : $t('diagnostic.running')}
            </span>
          </div>
          {#if printerId !== undefined}<p class="text-xs text-bambu-gray-light pl-6">
              {$t('diagnostic.waitingForReportHint')}
            </p>{/if}
        </div>{/if}

      {#if diagnose.isError}<div
          class="rounded-lg bg-red-50 dark:bg-red-500/10 border border-red-300 dark:border-red-500/30 px-4 py-3 text-sm text-red-700 dark:text-red-300"
        >
          {$t('diagnostic.runFailed', { error: (diagnose.error as Error).message })}
        </div>{/if}

      {#if result}<DiagnosticChecklist {result} />{/if}
    </div>

    <div class="px-6 py-4 border-t border-bambu-dark-tertiary flex justify-end gap-2">
      <button
        onclick={() => diagnose.mutate()}
        disabled={diagnose.isPending}
        class="px-4 py-2 bg-bambu-dark hover:bg-bambu-dark-tertiary disabled:opacity-50 text-white text-sm rounded-lg transition-colors"
      >
        {$t('diagnostic.retry')}
      </button>
      <button
        onclick={onClose}
        class="px-4 py-2 bg-bambu-green hover:bg-bambu-green/90 text-white text-sm rounded-lg transition-colors"
      >
        {$t('common.close')}
      </button>
    </div>
  </div>
</div>
