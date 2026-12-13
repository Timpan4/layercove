<script lang="ts">
  import { type PipelineRun } from '../../../api/client';
  import { t } from '../../i18n';

  let { status }: { status: PipelineRun['status'] } = $props();

  const colourClass: Record<PipelineRun['status'], string> = $derived({
    queued: 'text-bambu-gray',
    slicing: 'text-blue-700 dark:text-blue-400',
    dispatching: 'text-blue-700 dark:text-blue-400',
    in_progress: 'text-bambu-green',
    completed: 'text-bambu-green',
    failed: 'text-red-700 dark:text-red-400',
    partial_failure: 'text-amber-700 dark:text-amber-400',
    cancelled: 'text-bambu-gray',
  });
</script>

<span class={colourClass[status]}>
  {$t(`settings.pipelines.runs.status.${status}`, status)}
</span>
