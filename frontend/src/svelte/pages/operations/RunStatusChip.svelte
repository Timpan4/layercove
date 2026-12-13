<script lang="ts">
  import { type PipelineRun } from '../../../api/client';
  import { t as translate } from '../../i18n';
  const t = $derived($translate);

  let { status }: { status: PipelineRun['status'] } = $props();
  const colours: Record<PipelineRun['status'], string> = {
    queued: 'bg-slate-700 text-slate-200',
    slicing: 'bg-sky-700 text-sky-100',
    dispatching: 'bg-sky-700 text-sky-100',
    in_progress: 'bg-emerald-700 text-emerald-100',
    completed: 'bg-emerald-700 text-emerald-100',
    failed: 'bg-red-700 text-red-100',
    partial_failure: 'bg-amber-700 text-amber-100',
    cancelled: 'bg-rose-900 text-rose-200',
  };
</script>

<span
  class={`px-1.5 py-0.5 rounded text-[10px] uppercase font-semibold tracking-wide whitespace-nowrap ${colours[status]}`}
>
  {t(`settings.pipelines.runs.status.${status}`, status)}
</span>
