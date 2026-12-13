<script lang="ts">
  import { t } from '../../i18n';
  import { type PrinterState, type PrototypePrinter, stateMeta, getState } from './PrintersPagePrototypeData';

  let {
    printers,
  }: {
    printers: PrototypePrinter[];
  } = $props();
  const counts = $derived.by(() =>
    printers.reduce<Record<PrinterState, number>>(
      (result, item) => {
        result[getState(item.status, item.printer.provider !== 'moonraker')] += 1;
        return result;
      },
      {
        printing: 0,
        paused: 0,
        finished: 0,
        idle: 0,
        offline: 0,
        problem: 0,
      },
    ),
  );
</script>

<div class="flex flex-wrap items-center gap-x-5 gap-y-2 text-sm text-bambu-gray">
  {#each Object.keys(stateMeta) as PrinterState[] as state}
    {#if counts[state] > 0}{#key state}<span class="inline-flex items-center gap-2">
          <span class={`h-2 w-2 rounded-full ${stateMeta[state].dot}`}></span>
          <strong class="font-semibold text-white">{counts[state]}</strong>
          {$t(state === 'idle' ? 'printers.status.ready' : `printers.status.${state}`)}
        </span>{/key}{/if}
  {/each}
</div>
