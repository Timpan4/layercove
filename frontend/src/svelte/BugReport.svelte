<script lang="ts">
  let { inHeader = false }: { inHeader?: boolean } = $props();
  import {
    Bug,
    X,
    Loader2,
    CheckCircle,
    AlertCircle,
    AlertTriangle,
    Trash2,
    Upload,
    Circle,
    CheckCircle2,
    Stethoscope,
  } from '@lucide/svelte';
  import { api, bugReportApi, type PrinterDiagnosticResult } from '../api/client';
  import { t } from './i18n';
  import { createQuery } from './pages/fleet/queries.svelte';
  import DiagnosticChecklist from './pages/settings/DiagnosticChecklist.svelte';
  import SystemHealthPanel from './pages/settings/SystemHealthPanel.svelte';

  type ViewState = 'form' | 'logging' | 'stopping' | 'submitting' | 'success' | 'error';

  /** One scanned printer paired with its name — the diagnostic result alone
   *  carries no name, and the bug-report panel lists affected printers by name. */
  type DiagnosticEntry = { name: string; result: PrinterDiagnosticResult };

  const MAX_DIMENSION = 1920;
  const JPEG_QUALITY = 0.7;
  const MAX_LOG_SECONDS = 300; // 5 minutes

  function compressImage(file: File): Promise<string> {
    return new Promise((resolve, reject) => {
      const img = new Image();
      img.onload = () => {
        URL.revokeObjectURL(img.src);
        let { width, height } = img;
        if (width > MAX_DIMENSION || height > MAX_DIMENSION) {
          const scale = MAX_DIMENSION / Math.max(width, height);
          width = Math.round(width * scale);
          height = Math.round(height * scale);
        }
        const canvas = document.createElement('canvas');
        canvas.width = width;
        canvas.height = height;
        const ctx = canvas.getContext('2d');
        if (!ctx) {
          reject(new Error('No canvas context'));
          return;
        }
        ctx.drawImage(img, 0, 0, width, height);
        const dataUrl = canvas.toDataURL('image/jpeg', JPEG_QUALITY);
        resolve(dataUrl.replace(/^data:[^;]+;base64,/, ''));
      };
      img.onerror = () => {
        URL.revokeObjectURL(img.src);
        reject(new Error('Cannot read image'));
      };
      img.src = URL.createObjectURL(file);
    });
  }

  function formatElapsed(seconds: number): string {
    const m = Math.floor(seconds / 60);
    const s = seconds % 60;
    return `${m.toString().padStart(2, '0')}:${s.toString().padStart(2, '0')}`;
  }

  const titleId = 'bug-report-title';
  const descriptionId = 'bug-report-description';
  const emailId = 'bug-report-email';
  let triggerRef = $state<HTMLButtonElement>();
  let fileInputRef = $state<HTMLInputElement>();
  let starting = $state(false);
  let isOpen = $state(false);
  let viewState = $state<ViewState>('form');
  let description = $state('');
  let email = $state('');
  let screenshot = $state<string | null>(null);
  let isDragging = $state(false);
  let issueUrl = $state<string | null>(null);
  let issueNumber = $state<number | null>(null);
  let errorMessage = $state('');
  let elapsedSeconds = $state(0);
  let wasDebug = $state(false);

  function focusPanel(panel: HTMLElement) {
    panel.querySelector('button')?.focus();
  }

  const diagnosticScan = createQuery(() => ({
    queryKey: ['bugReportDiagnostic'],
    enabled: isOpen && viewState === 'form',
    staleTime: 30_000,
    queryFn: async (): Promise<DiagnosticEntry[]> => {
      const printers = await api.getPrinters();
      const entries = await Promise.all(
        printers.map(async (p) => {
          const result = await api.diagnosePrinter(p.id).catch(() => null);
          return result ? { name: p.name, result } : null;
        }),
      );
      return entries.filter((e): e is DiagnosticEntry => e !== null);
    },
  }));
  const diagnosticEntries = $derived(diagnosticScan.data ?? []);
  const diagnosticProblems = $derived(diagnosticEntries.filter((e) => e.result.overall === 'problems'));

  // Scan recent logs against the known-issue catalog. Like the diagnostic
  // above, this surfaces user-fixable ("layer 8") problems before a report is
  // filed. Only shown when something matched — a clean scan stays silent so
  // the form is uncluttered.
  const logHealthScan = createQuery(() => ({
    queryKey: ['bugReportLogHealth'],
    enabled: isOpen && viewState === 'form',
    staleTime: 30_000,
    queryFn: api.getSystemHealth,
  }));
  const logFindings = $derived(logHealthScan.data?.findings ?? []);

  $effect(() => {
    if (viewState !== 'logging') return;
    if (elapsedSeconds >= MAX_LOG_SECONDS) {
      void handleStopLogging();
      return;
    }
    const timer = setTimeout(() => elapsedSeconds++, 1000);
    return () => clearTimeout(timer);
  });

  const handleOpen = () => {
    isOpen = true;
    if (viewState === 'logging' || viewState === 'stopping' || viewState === 'submitting') return;
    viewState = 'form';
    description = '';
    email = '';
    screenshot = null;
    issueUrl = null;
    issueNumber = null;
    errorMessage = '';
    elapsedSeconds = 0;
    wasDebug = false;
  };

  const handleClose = () => {
    isOpen = false;
    triggerRef?.focus();
  };

  const handleFile = async (file: File) => {
    if (!file.type.startsWith('image/')) return;
    try {
      const b64 = await compressImage(file);
      screenshot = b64;
    } catch {
      // Ignore read errors
    }
  };

  const handlePaste = (e: ClipboardEvent) => {
    const items = e.clipboardData?.items;
    if (!items) return;
    for (const item of items) {
      if (item.type.startsWith('image/')) {
        const file = item.getAsFile();
        if (file) handleFile(file);
        break;
      }
    }
  };

  const handleDragOver = (e: DragEvent) => {
    e.preventDefault();
    isDragging = true;
  };

  const handleDragLeave = (e: DragEvent) => {
    e.preventDefault();
    isDragging = false;
  };

  const handleDrop = (e: DragEvent) => {
    e.preventDefault();
    isDragging = false;
    const file = e.dataTransfer?.files?.[0];
    if (file) handleFile(file);
  };

  const handleStartLogging = async () => {
    if (!description.trim() || starting) return;
    starting = true;
    try {
      const result = await bugReportApi.startLogging();
      wasDebug = result.was_debug;
      elapsedSeconds = 0;
      viewState = 'logging';
    } catch (err) {
      errorMessage = err instanceof Error ? err.message : $t('bugReport.unexpectedError');
      viewState = 'error';
    } finally {
      starting = false;
    }
  };

  const handleStopLogging = async () => {
    viewState = 'stopping';
    try {
      const stopResult = await bugReportApi.stopLogging(wasDebug);
      await handleSubmitReport(stopResult.logs);
    } catch (err) {
      errorMessage = err instanceof Error ? err.message : $t('bugReport.unexpectedError');
      viewState = 'error';
    }
  };

  const handleSubmitReport = async (debugLogs: string) => {
    viewState = 'submitting';
    try {
      const result = await bugReportApi.submit({
        description: description.trim(),
        email: email.trim() || undefined,
        screenshot_base64: screenshot || undefined,
        include_support_info: true,
        debug_logs: debugLogs || undefined,
      });
      if (result.success) {
        issueUrl = result.issue_url || null;
        issueNumber = result.issue_number || null;
        viewState = 'success';
      } else {
        errorMessage = result.message;
        viewState = 'error';
      }
    } catch (err) {
      errorMessage = err instanceof Error ? err.message : $t('bugReport.unexpectedError');
      viewState = 'error';
    }
  };
</script>

<button
  bind:this={triggerRef}
  onclick={handleOpen}
  class={inHeader
    ? 'fixed top-1 right-3 z-40 flex h-12 w-12 items-center justify-center rounded-full text-bambu-gray-light hover:bg-white/10'
    : 'fixed bottom-4 right-4 z-40 w-12 h-12 rounded-full bg-red-500 hover:bg-red-600 text-white shadow-lg hover:shadow-xl transition-all duration-200 hover:scale-110 flex items-center justify-center'}
  title={$t('bugReport.title')}
>
  <Bug class="w-5 h-5" />
</button>

{#if isOpen}
  <div
    id="bug-report-modal"
    role="dialog"
    aria-labelledby={titleId}
    class="fixed bottom-20 right-4 z-50 w-[calc(100%-2rem)] max-w-md"
    onpaste={handlePaste}
  >
    <div
      use:focusPanel
      class="bg-white dark:bg-gray-800 rounded-lg shadow-2xl border border-gray-200 dark:border-gray-700 max-h-[80vh] overflow-y-auto"
    >
      <div
        class="flex items-center justify-between p-4 border-b border-gray-200 dark:border-gray-700 sticky top-0 bg-white dark:bg-gray-800 z-10"
      >
        <h2 id={titleId} class="text-lg font-semibold text-gray-900 dark:text-white flex items-center gap-2">
          <Bug class="w-5 h-5 text-red-500" />
          {$t('bugReport.title')}
        </h2>
        <button
          onclick={handleClose}
          aria-label={$t('common.close')}
          class="text-gray-400 hover:text-gray-600 dark:hover:text-gray-300"
        >
          <X class="w-5 h-5" />
        </button>
      </div>

      <div class="p-4 space-y-4">
        {#if viewState === 'form'}
          {#if diagnosticScan.current.isLoading}
            <div class="flex items-center gap-2 text-xs text-gray-500 dark:text-gray-400">
              <Loader2 class="w-3.5 h-3.5 animate-spin" />
              {$t('bugReport.diagnosticChecking')}
            </div>
          {/if}
          {#if !diagnosticScan.current.isLoading && diagnosticProblems.length > 0}
            <div
              class="rounded-lg bg-amber-50 dark:bg-amber-900/20 border border-amber-200 dark:border-amber-800 p-3 space-y-3"
            >
              <div class="flex items-start gap-2">
                <Stethoscope class="w-4 h-4 mt-0.5 flex-shrink-0 text-amber-600 dark:text-amber-400" />
                <div>
                  <p class="text-sm font-medium text-amber-700 dark:text-amber-300">
                    {$t('bugReport.diagnosticSummary', {
                      problems: diagnosticProblems.length,
                      total: diagnosticEntries.length,
                    })}
                  </p>
                  <p class="text-xs text-amber-800 dark:text-amber-200 mt-0.5">
                    {$t('bugReport.diagnosticIntro')}
                  </p>
                </div>
              </div>
              <div class="space-y-2">
                {#each diagnosticProblems as entry (entry.result.printer_id ?? entry.result.ip_address)}
                  <details
                    open={diagnosticProblems.length === 1}
                    class="rounded-lg bg-amber-100/60 dark:bg-amber-900/30 px-3 py-2"
                  >
                    <summary class="flex items-center gap-2 min-w-0 cursor-pointer">
                      <AlertTriangle class="w-4 h-4 flex-shrink-0 text-amber-600 dark:text-amber-400" />
                      <span class="text-sm font-medium text-amber-800 dark:text-amber-200 truncate">
                        {entry.name}
                      </span>
                    </summary>
                    <DiagnosticChecklist result={entry.result} />
                  </details>
                {/each}
              </div>
            </div>
          {/if}
          {#if !diagnosticScan.current.isLoading && diagnosticEntries.length > 0 && diagnosticProblems.length === 0}
            <div
              class="flex items-start gap-2 rounded-lg bg-green-50 dark:bg-green-900/20 border border-green-200 dark:border-green-800 p-3"
            >
              <CheckCircle class="w-4 h-4 mt-0.5 flex-shrink-0 text-green-600 dark:text-green-400" />
              <p class="text-xs text-green-800 dark:text-green-200">
                {$t('bugReport.diagnosticHealthy')}
              </p>
            </div>
          {/if}

          {#if !logHealthScan.current.isLoading && logFindings.length > 0 && logHealthScan.data}
            <div
              class="rounded-lg bg-amber-50 dark:bg-amber-900/20 border border-amber-200 dark:border-amber-800 p-3 space-y-3"
            >
              <div class="flex items-start gap-2">
                <Stethoscope class="w-4 h-4 mt-0.5 flex-shrink-0 text-amber-600 dark:text-amber-400" />
                <div>
                  <p class="text-sm font-medium text-amber-700 dark:text-amber-300">
                    {$t('bugReport.logHealthSummary')}
                  </p>
                  <p class="text-xs text-amber-800 dark:text-amber-200 mt-0.5">
                    {$t('bugReport.logHealthIntro')}
                  </p>
                </div>
              </div>
              <SystemHealthPanel result={logHealthScan.data} />
            </div>
          {/if}

          <div>
            <label
              for={descriptionId}
              class="block text-sm font-medium text-gray-700 dark:text-gray-300 mb-1"
            >
              {$t('bugReport.description')} *
            </label>
            <textarea
              id={descriptionId}
              bind:value={description}
              placeholder={$t('bugReport.descriptionPlaceholder')}
              rows={3}
              class="w-full px-3 py-2 border border-gray-300 dark:border-gray-600 rounded-lg bg-white dark:bg-gray-700 text-gray-900 dark:text-white placeholder-gray-400 focus:ring-2 focus:ring-blue-500 focus:border-transparent resize-vertical"
            ></textarea>
          </div>

          <div>
            <label for={emailId} class="block text-sm font-medium text-gray-700 dark:text-gray-300 mb-1">
              {$t('bugReport.email')}
            </label>
            <input
              id={emailId}
              type="email"
              bind:value={email}
              placeholder={$t('bugReport.emailPlaceholder')}
              class="w-full px-3 py-2 border border-gray-300 dark:border-gray-600 rounded-lg bg-white dark:bg-gray-700 text-gray-900 dark:text-white placeholder-gray-400 focus:ring-2 focus:ring-blue-500 focus:border-transparent"
            />
            <p class="mt-1 text-xs text-gray-500 dark:text-gray-400">
              {$t('bugReport.emailPrivacy')}
            </p>
          </div>

          <div>
            <p class="block text-sm font-medium text-gray-700 dark:text-gray-300 mb-1">
              {$t('bugReport.screenshot')}
            </p>
            {#if screenshot}
              <div class="relative">
                <img
                  src={`data:image/jpeg;base64,${screenshot}`}
                  alt={$t('bugReport.screenshot')}
                  class="w-full max-h-40 object-contain rounded-lg border border-gray-200 dark:border-gray-600"
                />
                <button
                  onclick={() => (screenshot = null)}
                  class="absolute top-2 right-2 p-1 bg-red-500 hover:bg-red-600 text-white rounded-full shadow"
                  title={$t('common.delete')}
                >
                  <Trash2 class="w-3 h-3" />
                </button>
              </div>
            {:else}
              <button
                type="button"
                onclick={() => fileInputRef?.click()}
                ondragover={handleDragOver}
                ondragleave={handleDragLeave}
                ondrop={handleDrop}
                class={`w-full flex flex-col items-center gap-2 px-4 py-4 border-2 border-dashed rounded-lg transition-colors cursor-pointer ${
                  isDragging
                    ? 'border-blue-500 bg-blue-50 dark:bg-blue-900/20 text-blue-500'
                    : 'border-gray-300 dark:border-gray-600 text-gray-500 dark:text-gray-400 hover:border-gray-400 dark:hover:border-gray-500 hover:text-gray-600 dark:hover:text-gray-300'
                }`}
              >
                <Upload class="w-5 h-5" />
                <span class="text-sm">{$t('bugReport.uploadOrPaste')}</span>
              </button>
            {/if}
            <input
              bind:this={fileInputRef}
              type="file"
              accept="image/*"
              class="hidden"
              onchange={(e) => {
                const file = e.currentTarget.files?.[0];
                if (file) handleFile(file);
                e.currentTarget.value = '';
              }}
            />
          </div>

          <details
            class="text-xs bg-amber-50 dark:bg-amber-900/20 border border-amber-200 dark:border-amber-800 rounded-lg p-3"
          >
            <summary
              class="cursor-pointer font-medium text-amber-700 dark:text-amber-300 hover:text-amber-800 dark:hover:text-amber-200"
            >
              {$t('bugReport.dataCollectedSummary')}
            </summary>
            <div
              class="mt-2 space-y-2 pl-2 border-l-2 border-amber-300 dark:border-amber-700 text-amber-800 dark:text-amber-200"
            >
              <p class="font-medium">{$t('bugReport.dataIncluded')}</p>
              <p>{$t('bugReport.dataIncludedList')}</p>
              <p class="font-medium">{$t('bugReport.dataNeverIncluded')}</p>
              <p>{$t('bugReport.dataNeverIncludedList')}</p>
            </div>
          </details>

          <div class="flex justify-end gap-2 pt-2">
            <button
              onclick={handleClose}
              class="px-4 py-2 text-sm font-medium text-gray-700 dark:text-gray-300 bg-gray-100 dark:bg-gray-700 hover:bg-gray-200 dark:hover:bg-gray-600 rounded-lg transition-colors"
            >
              {$t('common.cancel')}
            </button>
            <button
              onclick={handleStartLogging}
              disabled={!description.trim() || starting}
              class="px-4 py-2 text-sm font-medium text-white bg-red-500 hover:bg-red-600 disabled:opacity-50 disabled:cursor-not-allowed rounded-lg transition-colors"
            >
              {$t('bugReport.startLogging')}
            </button>
          </div>
        {/if}

        {#if viewState === 'logging'}
          <div class="py-6 space-y-6">
            <div class="space-y-3 px-2">
              <div class="flex items-center gap-3">
                <CheckCircle2 class="w-5 h-5 text-green-500 flex-shrink-0" />
                <span class="text-sm text-green-700 dark:text-green-400">
                  {$t('bugReport.stepEnableLogging')}
                </span>
              </div>

              <div class="flex items-center gap-3">
                <span class="relative flex h-5 w-5 flex-shrink-0 items-center justify-center">
                  <span
                    class="animate-ping absolute inline-flex h-full w-full rounded-full bg-blue-400 opacity-75"
                  ></span>
                  <span class="relative inline-flex rounded-full h-3 w-3 bg-blue-500"></span>
                </span>
                <span class="text-sm font-medium text-blue-700 dark:text-blue-300">
                  {$t('bugReport.stepReproduce')}
                </span>
              </div>

              <div class="flex items-center gap-3">
                <Circle class="w-5 h-5 text-gray-300 dark:text-gray-600 flex-shrink-0" />
                <span class="text-sm text-gray-400 dark:text-gray-500">
                  {$t('bugReport.stepStopLogging')}
                </span>
              </div>
            </div>

            <div class="text-center">
              <p class="text-3xl font-mono text-blue-500">{formatElapsed(elapsedSeconds)}</p>
              <p class="text-xs text-gray-500 dark:text-gray-400 mt-1">
                {$t('bugReport.maxDuration', { minutes: 5 })}
              </p>
            </div>

            <div class="flex justify-center">
              <button
                onclick={handleStopLogging}
                class="px-6 py-2.5 text-sm font-medium text-white bg-red-500 hover:bg-red-600 rounded-lg transition-colors"
              >
                {$t('bugReport.stopAndSubmit')}
              </button>
            </div>
          </div>
        {/if}

        {#if viewState === 'stopping' || viewState === 'submitting'}
          <div class="flex flex-col items-center justify-center py-6 gap-3">
            <Loader2 class="w-8 h-8 animate-spin text-blue-500" />
            <p class="text-sm text-gray-600 dark:text-gray-400 text-center">
              {viewState === 'stopping' ? $t('bugReport.stoppingLogs') : $t('bugReport.submitting')}
            </p>
            {#if viewState === 'submitting'}
              <ul class="text-xs text-gray-500 dark:text-gray-400 list-disc list-inside space-y-0.5">
                <li>{$t('bugReport.submittingStepConnection')}</li>
                <li>{$t('bugReport.submittingStepVirtualPrinters')}</li>
                <li>{$t('bugReport.submittingStepLogScan')}</li>
                <li>{$t('bugReport.submittingStepSubmit')}</li>
              </ul>
            {/if}
          </div>
        {/if}

        {#if viewState === 'success'}
          <div class="flex flex-col items-center justify-center py-8 gap-3">
            <CheckCircle class="w-12 h-12 text-green-500" />
            <p class="text-lg font-semibold text-gray-900 dark:text-white">{$t('bugReport.thankYou')}</p>
            <p class="text-sm text-gray-600 dark:text-gray-400">{$t('bugReport.submitted')}</p>
            {#if issueUrl}
              <a
                href={issueUrl}
                target="_blank"
                rel="noopener noreferrer"
                class="text-sm text-blue-500 hover:text-blue-600 underline"
              >
                {$t('bugReport.viewIssue')} #{issueNumber}
              </a>
            {/if}
            <button
              onclick={handleClose}
              class="mt-4 px-4 py-2 text-sm font-medium text-gray-700 dark:text-gray-300 bg-gray-100 dark:bg-gray-700 hover:bg-gray-200 dark:hover:bg-gray-600 rounded-lg transition-colors"
            >
              {$t('common.close')}
            </button>
          </div>
        {/if}

        {#if viewState === 'error'}
          <div class="flex flex-col items-center justify-center py-8 gap-3">
            <AlertCircle class="w-12 h-12 text-red-500" />
            <p class="text-lg font-semibold text-gray-900 dark:text-white">{$t('bugReport.submitFailed')}</p>
            <p class="text-sm text-gray-600 dark:text-gray-400 text-center">{errorMessage}</p>
            <div class="flex gap-2 mt-4">
              <button
                onclick={() => (viewState = 'form')}
                class="px-4 py-2 text-sm font-medium text-white bg-red-500 hover:bg-red-600 rounded-lg transition-colors"
              >
                {$t('bugReport.submit')}
              </button>
              <button
                onclick={handleClose}
                class="px-4 py-2 text-sm font-medium text-gray-700 dark:text-gray-300 bg-gray-100 dark:bg-gray-700 hover:bg-gray-200 dark:hover:bg-gray-600 rounded-lg transition-colors"
              >
                {$t('common.close')}
              </button>
            </div>
          </div>
        {/if}
      </div>
    </div>
  </div>
{/if}
