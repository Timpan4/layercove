<script lang="ts">
  import { CheckCircle2, XCircle, AlertTriangle, MinusCircle } from '@lucide/svelte';
  import { type VPDiagnosticStatus } from '../../../api/client';

  let { status }: { status: VPDiagnosticStatus } = $props();
</script>

{#if status === 'pass'}
  <CheckCircle2 class="w-5 h-5 text-bambu-green flex-shrink-0" />
{:else}
  {#if status === 'fail'}
    <XCircle class="w-5 h-5 text-red-600 dark:text-red-400 flex-shrink-0" />
  {:else}
    {#if status === 'warn'}
      <AlertTriangle class="w-5 h-5 text-amber-600 dark:text-amber-400 flex-shrink-0" />
    {:else}
      <MinusCircle class="w-5 h-5 text-bambu-gray flex-shrink-0" />
    {/if}
  {/if}
{/if}
