<script lang="ts">
  import { t } from '../../i18n';
  import { stateMeta, getState, type PrototypePrinter } from './PrintersPagePrototypeData';

  let {
    status,
    supportsHms,
  }: {
    status?: PrototypePrinter['status'];
    supportsHms: boolean;
  } = $props();
  const state = $derived(getState(status, supportsHms));
  const meta = $derived(stateMeta[state]);
</script>

<span
  class={`inline-flex items-center gap-1.5 rounded-full border px-2.5 py-1 text-[0.6875rem] font-semibold tracking-[0.01em] ${meta.chip}`}
>
  <span class={`h-1.5 w-1.5 rounded-full ${meta.dot} ${state === 'printing' ? 'animate-pulse' : ''}`}></span>
  {$t(state === 'idle' ? 'printers.status.ready' : `printers.status.${state}`)}
</span>
