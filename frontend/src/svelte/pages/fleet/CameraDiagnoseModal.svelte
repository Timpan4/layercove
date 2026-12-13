<script lang="ts">
  import { backdrop } from './dom';

  import { X, Stethoscope, Loader2 } from '@lucide/svelte';
  import { api, type CameraDiagnoseResult } from '../../../api/client';
  import { type CameraDiagnoseModalProps } from './CameraDiagnoseModalData';
  import StageIcon from './StageIcon.svelte';
  import { createMutation } from './queries.svelte';
  import { t } from '../../i18n';
  import { untrack, onMount } from 'svelte';

  let { printerId, printerName, onClose }: CameraDiagnoseModalProps = $props();
  const dialogRef: { current: HTMLDivElement | null } = { current: null };
  const titleId = $props.id();
  const diagnose = createMutation({
    mutationFn: () => api.diagnoseCamera(printerId),
  });
  onMount(() => {
    diagnose.mutate();
  });
  onMount(() => {
    const previous = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    dialogRef.current?.querySelector<HTMLButtonElement>('button:not(:disabled)')?.focus();
    return () => {
      if (previous?.isConnected) previous.focus();
    };
  });
  $effect(() => {
    void [onClose];
    return untrack(() => {
      const handleKeyDown = (e: KeyboardEvent) => {
        if (e.key === 'Escape') {
          e.preventDefault();
          onClose();
          return;
        }
        if (e.key !== 'Tab') return;
        const dialog = dialogRef.current;
        if (!dialog) return;
        const buttons = Array.from(
          dialog.querySelectorAll<HTMLButtonElement>('button:not(:disabled)'),
        ).filter((button) => button.tabIndex >= 0 && button.getClientRects().length > 0);
        const first = buttons[0];
        const last = buttons[buttons.length - 1];
        const active = document.activeElement;
        if (!first || !last) {
          e.preventDefault();
          dialog.focus();
        } else if (e.shiftKey && (active === first || !dialog.contains(active))) {
          e.preventDefault();
          last.focus();
        } else if (!e.shiftKey && (active === last || !dialog.contains(active))) {
          e.preventDefault();
          first.focus();
        }
      };
      window.addEventListener('keydown', handleKeyDown);
      return () => window.removeEventListener('keydown', handleKeyDown);
    });
  });
  const result = $derived(diagnose.data as CameraDiagnoseResult | undefined);
</script>

<div class="fixed inset-0 bg-black/70 flex items-center justify-center z-50 p-4" use:backdrop={onClose}>
  <div
    bind:this={dialogRef.current}
    role="dialog"
    aria-modal="true"
    aria-labelledby={titleId}
    tabindex={-1}
    class="bg-bambu-dark-secondary rounded-xl border border-bambu-dark-tertiary w-full max-w-lg flex flex-col"
  >
    <div class="flex items-center justify-between px-6 py-4 border-b border-bambu-dark-tertiary">
      <div class="flex items-center gap-2 min-w-0">
        <Stethoscope class="w-5 h-5 text-bambu-green flex-shrink-0" />
        <h2 id={titleId} class="text-lg font-semibold text-white truncate">
          {$t('camera.diagnose.modalTitle', {
            name: printerName || '',
          })}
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

    <div class="p-6 space-y-4">
      {#if diagnose.isPending}<div class="flex items-center gap-2 text-bambu-gray">
          <Loader2 class="w-4 h-4 animate-spin" />
          <span>{$t('camera.diagnose.running')}</span>
        </div>{/if}

      {#if diagnose.isError}<div
          class="rounded-lg bg-red-50 dark:bg-red-500/10 border border-red-300 dark:border-red-500/30 px-4 py-3 text-sm text-red-700 dark:text-red-300"
        >
          {$t('camera.diagnose.runFailed', {
            error: (diagnose.error as Error).message,
          })}
        </div>{/if}

      {#if result}
        <ol class="space-y-2">
          {#each result.stages as stage (stage.name)}
            <li class="flex items-center gap-3 bg-bambu-dark rounded-lg px-4 py-2.5">
              <StageIcon status={stage.status} />
              <div class="flex-1 min-w-0">
                <div class="text-sm text-white">
                  {$t(`camera.diagnose.stage.${stage.name}`)}
                </div>
                {#if stage.code}<div class="text-xs text-bambu-gray font-mono">{stage.code}</div>{/if}
              </div>
              <div class="text-xs text-bambu-gray tabular-nums flex-shrink-0">
                {stage.duration_ms} ms
              </div>
            </li>
          {/each}
        </ol>

        <div
          class={result.overall_status === 'ok'
            ? 'rounded-lg bg-bambu-green/10 border border-bambu-green/30 px-4 py-3 text-sm text-bambu-green'
            : 'rounded-lg bg-red-50 dark:bg-red-500/10 border border-red-300 dark:border-red-500/30 px-4 py-3 text-sm text-red-700 dark:text-red-300'}
        >
          {$t(`camera.diagnose.summary.${result.summary_code}`, {
            defaultValue: $t('camera.diagnose.summary.unknown_failure'),
          })}
        </div>

        <div class="text-xs text-bambu-gray space-y-0.5">
          <div>
            <span class="text-bambu-gray/60">{$t('camera.diagnose.meta.protocol')}: </span>
            <span class="font-mono">{result.protocol}</span>
            {' • '}
            <span class="text-bambu-gray/60">{$t('camera.diagnose.meta.port')}: </span>
            <span class="font-mono">{result.port}</span>
            {' • '}
            <span class="text-bambu-gray/60">{$t('camera.diagnose.meta.profile')}: </span>
            <span class="font-mono">{result.profile}</span>
          </div>
        </div>
      {/if}
    </div>

    <div class="px-6 py-4 border-t border-bambu-dark-tertiary flex justify-end gap-2">
      <button
        onclick={() => diagnose.mutate()}
        disabled={diagnose.isPending}
        class="px-4 py-2 bg-bambu-dark hover:bg-bambu-dark-tertiary disabled:opacity-50 text-white text-sm rounded-lg transition-colors"
      >
        {$t('camera.diagnose.retry')}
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
