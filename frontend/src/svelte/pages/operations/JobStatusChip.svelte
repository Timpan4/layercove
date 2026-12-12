<script lang="ts">
  import { type PipelineRun } from '../../../api/client';
  import { t as translate } from '../../i18n';
  const t = $derived($translate);

  let { status }: { status: PipelineRun['jobs'][number]['status'] } = $props();
  const colours: Record<PipelineRun['jobs'][number]['status'], string> = {
    pending: 'bg-slate-700 text-slate-200',
    awaiting_printer: 'bg-sky-700 text-sky-100',
    queued: 'bg-sky-700 text-sky-100',
    printing: 'bg-emerald-700 text-emerald-100',
    completed: 'bg-emerald-700 text-emerald-100',
    failed: 'bg-red-700 text-red-100',
    cancelled: 'bg-rose-900 text-rose-200',
  };
</script>

<span class={`px-1.5 py-0.5 rounded text-[10px] uppercase font-semibold tracking-wide ${colours[status]}`}>
  {t(`pipelineRuns.jobStatus.${status}`, status)}
</span>
