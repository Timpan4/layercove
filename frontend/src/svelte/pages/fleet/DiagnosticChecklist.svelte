<script lang="ts">
  import { type DiagnosticCheck, type PrinterDiagnosticResult } from '../../../api/client';
  import StatusIcon from './StatusIcon.svelte';
  import { t } from '../../i18n';

  let {
    result,
  }: {
    result: PrinterDiagnosticResult;
  } = $props();
  const overallClass = $derived(
    result.overall === 'ok'
      ? 'bg-bambu-green/10 border-bambu-green/30 text-bambu-green'
      : result.overall === 'warnings'
        ? 'bg-amber-50 dark:bg-amber-500/10 border-amber-300 dark:border-amber-500/30 text-amber-700 dark:text-amber-300'
        : 'bg-red-50 dark:bg-red-500/10 border-red-300 dark:border-red-500/30 text-red-700 dark:text-red-300',
  );
</script>

{#snippet renderCheck(check: DiagnosticCheck)}
  {@const params =
    check.id === 'port_rtsps'
      ? {
          protocol: 'RTSPS',
          port: 322,
          ...check.params,
        }
      : check.params}
  {@const detail = $t(`diagnostic.check.${check.id}.${check.status}`, {
    ...params,
    defaultValue: '',
  })}
  {#key check.id}<li
      class={`flex items-start gap-3 bg-bambu-dark rounded-lg px-4 py-2.5 ${check.status === 'skip' ? 'opacity-60' : ''}`}
    >
      <div class="mt-0.5">
        <StatusIcon status={check.status} />
      </div>
      <div class="flex-1 min-w-0">
        <div class="text-sm text-white">
          {$t(`diagnostic.check.${check.id}.title`, params)}
        </div>
        {#if detail}<div class="text-xs text-bambu-gray mt-0.5">{detail}</div>{/if}
      </div>
    </li>{/key}
{/snippet}
<div class="space-y-4">
  <ol class="space-y-2">
    {#each result.checks as entry}{@render renderCheck(entry)}{/each}
  </ol>
  <div class={`rounded-lg border px-4 py-3 text-sm ${overallClass}`}>
    {$t(`diagnostic.overall.${result.overall}`)}
  </div>
</div>
