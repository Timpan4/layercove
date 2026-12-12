<script lang="ts">
  import { Loader2 } from '@lucide/svelte';
  import { t } from '../../i18n';
  import { untrack } from 'svelte';
  import { api, type SliceJobProgress } from '../../../api/client';
  import { showPersistentToast, dismissToast } from '../../toast.svelte';
  let { sourceName, requestId }: { sourceName: string; requestId: string } = $props();
  let elapsed = $state(0);
  let progress = $state.raw<SliceJobProgress | null>(null);
  const prettyName = $derived.by(() => {
    try {
      return decodeURIComponent(sourceName);
    } catch {
      return sourceName;
    }
  });
  function formatElapsed(seconds: number): string {
    const s = Math.max(0, Math.floor(seconds));
    if (s < 60) return `${s}s`;
    const m = Math.floor(s / 60);
    const remS = s % 60;
    if (m < 60) return `${m}m ${remS}s`;
    const h = Math.floor(m / 60);
    const remM = m % 60;
    return `${h}h ${remM}m`;
  }
  $effect(() => {
    const id = requestId;
    const started = Date.now();
    let active = true;
    let polling = false;
    const timer = setInterval(async () => {
      elapsed = Math.floor((Date.now() - started) / 1000);
      if (polling) return;
      polling = true;
      try {
        const snap = await api.getPreviewSliceProgress(id);
        if (active && snap) progress = snap;
      } catch {
        /* Preview progress is optional. The metadata request reports its own failure. */
      } finally {
        polling = false;
      }
    }, 1000);
    return () => {
      active = false;
      clearInterval(timer);
      dismissToast('slice-preview-' + id);
    };
  });
  const stage = $derived(progress?.stage);
  const percent = $derived(progress?.total_percent);
  const inlineLabel = $derived(
    stage && percent && percent > 0
      ? stage + ' (' + Math.min(100, Math.max(0, Math.round(percent))) + '%)'
      : $t('slice.analyzingPlateFilaments'),
  );
  $effect(() => {
    const id = 'slice-preview-' + requestId;
    const values = { name: prettyName, elapsed: formatElapsed(elapsed) };
    const message =
      stage && percent && percent > 0
        ? $t('slice.previewWithProgress', 'Analyzing {{name}} — {{stage}} ({{percent}}%) — {{elapsed}}', {
            ...values,
            stage,
            percent: Math.min(100, Math.round(percent)),
          })
        : $t('slice.previewToast', values);
    untrack(() => showPersistentToast(id, message, 'loading'));
  });
</script>

<div class="flex flex-col gap-1 text-bambu-gray text-sm py-2">
  <div class="flex items-center gap-2">
    <Loader2 class="w-4 h-4 animate-spin" />
    {inlineLabel}
    <span class="text-xs tabular-nums">{elapsed}s</span>
  </div>
  {#if elapsed >= 5}<div class="text-xs text-bambu-gray/70 pl-6">
      {$t(
        'slice.analyzingPlateFilamentsHint',
        'Running a preview slice to discover which AMS slots this plate uses. Cached after — re-opening is instant.',
      )}
    </div>{/if}
</div>
