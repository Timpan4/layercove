<script lang="ts">
  import { CheckCircle2, XCircle, MinusCircle } from '@lucide/svelte';
  import { type CameraDiagnoseStage } from '../../../api/client';

  let {
    status,
  }: {
    status: CameraDiagnoseStage['status'];
  } = $props();
</script>

{#if status === 'ok'}<CheckCircle2
    class="w-5 h-5 text-bambu-green flex-shrink-0"
  />{:else}{#if status === 'failed'}<XCircle
      class="w-5 h-5 text-red-600 dark:text-red-400 flex-shrink-0"
    />{:else}<MinusCircle class="w-5 h-5 text-bambu-gray flex-shrink-0" />{/if}{/if}
