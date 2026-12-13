<script lang="ts">
  import { onDestroy } from 'svelte';
  import { dismissOutside } from './dialog';
  import { X, Play, RotateCw } from '@lucide/svelte';
  import { ApiError, spoolbuddyApi } from '../../../api/client';
  import { t as translations } from '../../i18n';

  interface DiagnosticModalProps {
    type: 'scale' | 'nfc' | 'read_tag';
    deviceId: string;
    onClose: () => void;
  }
  let { type, deviceId, onClose }: DiagnosticModalProps = $props();
  const t = $derived($translations);
  let isRunning = $state.raw(false);
  let output = $state.raw<string>('');
  let error = $state.raw<string>('');
  let hasRun = $state.raw(false);
  let closed = false;
  onDestroy(() => {
    closed = true;
  });
  // Close on Escape
  $effect(() => {
    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape' && !isRunning) {
        onClose();
      }
    };
    window.addEventListener('keydown', handleKeyDown);
    return () => window.removeEventListener('keydown', handleKeyDown);
  });
  const runDiagnostic = async () => {
    isRunning = true;
    output = '';
    error = '';
    hasRun = true;

    try {
      // Step 1: Queue the diagnostic on the device
      output = t('spoolbuddy.diagnostic.queuing', 'Queuing diagnostic on device...\n');
      await spoolbuddyApi.queueDiagnostics(deviceId, type);

      // Step 2: Poll for results with timeout
      let result = null;
      const maxRetries = 60; // 30s timeout with 500ms polling
      let retryCount = 0;

      while (retryCount < maxRetries && !result) {
        // Wait a bit before polling
        await new Promise((resolve) => setTimeout(resolve, 500));
        if (closed) return;

        try {
          result = await spoolbuddyApi.getDiagnosticResult(deviceId, type);
          break;
        } catch (reason) {
          if (!(reason instanceof ApiError && reason.status === 404)) throw reason;
          retryCount++;
          if (retryCount % 4 === 0) {
            // Update every 2 seconds (after 4 retries of 500ms)
            output = output + '.';
          }
        }
      }

      if (!result) {
        throw new Error('Diagnostic timed out - device did not report results');
      }

      output = result.output;
      if (!result.success) {
        error = `Exit code: ${result.exit_code}`;
      }
    } catch (e) {
      error = e instanceof Error ? e.message : 'Unknown error';
      output = '';
    } finally {
      isRunning = false;
    }
  };
  const title = $derived(
    type === 'scale'
      ? t('spoolbuddy.diagnostic.scaleTitle', 'Scale Diagnostic')
      : type === 'read_tag'
        ? t('spoolbuddy.diagnostic.readTagTitle', 'Read Tag Diagnostic')
        : t('spoolbuddy.diagnostic.nfcTitle', 'NFC Reader Diagnostic'),
  );
</script>

<div
  class="fixed inset-0 z-50 flex items-center justify-center bg-black/70 animate-fade-in"
  use:dismissOutside={onClose}
>
  <div
    class="bg-zinc-800 rounded-lg shadow-xl w-full max-w-2xl mx-4 max-h-[80vh] flex flex-col animate-slide-up"
  >
    <div class="flex justify-between items-center p-4 border-b border-zinc-700">
      <h2 class="text-lg font-semibold text-white">{title}</h2>
      <button onclick={onClose} class="text-zinc-400 hover:text-white transition-colors" aria-label="Close">
        <X size={20} />
      </button>
    </div>
    <div class="flex-1 overflow-auto p-4 bg-black/50 font-mono text-sm">
      {#if isRunning}<div class="flex items-center gap-2 text-green-400">
          <div class="animate-spin w-4 h-4 border-2 border-green-400 border-t-transparent rounded-full"></div>
          <span>{t('spoolbuddy.diagnostic.running', 'Running diagnostic on device...')}</span>
        </div>{:else if output}
        <div class="text-green-400 whitespace-pre-wrap break-words">
          {output}
        </div>
        {#if error}<div class="text-red-400 mt-2">
            ❌ {error}
          </div>{/if}
      {:else if hasRun}<div>
          {#if error}<div class="text-red-400">ERROR: {error}</div>{:else}<span class="text-green-400"
              >{t('spoolbuddy.diagnostic.completed', 'Diagnostic completed successfully.')}</span
            >{/if}
        </div>{:else}<div class="text-zinc-500">
          {t(
            'spoolbuddy.diagnostic.clickStart',
            'Click "Run Diagnostic" to start the hardware diagnostic on',
          )}
          {deviceId}.
        </div>{/if}
    </div>

    <div class="flex gap-2 p-4 border-t border-zinc-700 bg-zinc-800">
      <button
        onclick={runDiagnostic}
        disabled={isRunning}
        class="flex-1 flex items-center justify-center gap-2 bg-green-600 hover:bg-green-700 disabled:bg-gray-600 disabled:cursor-not-allowed px-4 py-2 rounded font-semibold text-white transition-colors"
      >
        {#if isRunning}
          <div class="animate-spin w-4 h-4 border-2 border-white border-t-transparent rounded-full"></div>
          {t('spoolbuddy.diagnostic.runningBtn', 'Running...')}
        {:else if hasRun}
          <RotateCw size={16} />
          {t('spoolbuddy.diagnostic.runAgain', 'Run Again')}
        {:else}
          <Play size={16} />
          {t('spoolbuddy.diagnostic.runBtn', 'Run Diagnostic')}
        {/if}
      </button>
      <button
        onclick={onClose}
        class="px-4 py-2 rounded bg-zinc-700 hover:bg-zinc-600 text-white font-semibold transition-colors"
      >
        {t('spoolbuddy.diagnostic.close', 'Close')}
      </button>
    </div>
  </div>
</div>
