<script lang="ts">
  import { X, Stethoscope, Loader2 } from '@lucide/svelte';
  import {
    multiVirtualPrinterApi,
    type VPDiagnosticCheck,
    type VPDiagnosticResult,
  } from '../../../api/client';
  import VirtualPrinterStatusIcon from './VirtualPrinterStatusIcon.svelte';
  import { onMount } from 'svelte';
  import { t } from '../../i18n';
  import { createMutation as mutation } from '../inventory/query.svelte';

  let {
    vpId,
    vpName,
    onClose,
  }: {
    vpId: number;
    vpName: string;
    onClose: () => void;
  } = $props();

  const diagnose = mutation({
    mutationFn: (): Promise<VPDiagnosticResult> => multiVirtualPrinterApi.diagnose(vpId),
  });

  onMount(() => {
    diagnose.mutate();
    // Run once on mount — re-running is the explicit "Run again" button.
  });

  $effect(() => {
    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') onClose();
    };
    window.addEventListener('keydown', handleKeyDown);
    return () => window.removeEventListener('keydown', handleKeyDown);
  });

  const result = $derived(diagnose.data);

  const overallClass = $derived(
    result?.overall === 'ok'
      ? 'bg-bambu-green/10 border-bambu-green/30 text-bambu-green'
      : result?.overall === 'warnings'
        ? 'bg-amber-50 dark:bg-amber-500/10 border-amber-300 dark:border-amber-500/30 text-amber-700 dark:text-amber-300'
        : 'bg-red-50 dark:bg-red-500/10 border-red-300 dark:border-red-500/30 text-red-700 dark:text-red-300',
  );
</script>

{#snippet renderCheck(check: VPDiagnosticCheck)}
  {@const detail = $t(`vpDiagnostic.check.${check.id}.${check.status}`, {
    ...check.params,
    defaultValue: '',
  })}
  <li
    class={`flex items-start gap-3 bg-bambu-dark rounded-lg px-4 py-2.5 ${
      check.status === 'skip' ? 'opacity-60' : ''
    }`}
  >
    <div class="mt-0.5">
      <VirtualPrinterStatusIcon status={check.status} />
    </div>
    <div class="flex-1 min-w-0">
      <div class="text-sm text-white">
        {$t(`vpDiagnostic.check.${check.id}.title`, check.params)}
      </div>
      {#if detail}<div class="text-xs text-bambu-gray mt-0.5">{detail}</div>{/if}
    </div>
  </li>
{/snippet}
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
          {$t('vpDiagnostic.title', { name: vpName })}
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
      {#if diagnose.isPending}<div class="flex items-center gap-2 text-bambu-gray">
          <Loader2 class="w-4 h-4 animate-spin" />
          <span>{$t('vpDiagnostic.running')}</span>
        </div>{/if}

      {#if diagnose.isError}<div
          class="rounded-lg bg-red-50 dark:bg-red-500/10 border border-red-300 dark:border-red-500/30 px-4 py-3 text-sm text-red-700 dark:text-red-300"
        >
          {$t('vpDiagnostic.runFailed', { error: (diagnose.error as Error).message })}
        </div>{/if}

      {#if result}<div class="space-y-4">
          <ol class="space-y-2">
            {#each result.checks as item}
              {@render renderCheck(item)}
            {/each}
          </ol>
          <div class={`rounded-lg border px-4 py-3 text-sm ${overallClass}`}>
            {$t(`vpDiagnostic.overall.${result.overall}`)}
          </div>
        </div>{/if}
    </div>

    <div class="px-6 py-4 border-t border-bambu-dark-tertiary flex justify-end gap-2">
      <button
        onclick={() => diagnose.mutate()}
        disabled={diagnose.isPending}
        class="px-4 py-2 bg-bambu-dark hover:bg-bambu-dark-tertiary disabled:opacity-50 text-white text-sm rounded-lg transition-colors"
      >
        {$t('vpDiagnostic.retry')}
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
