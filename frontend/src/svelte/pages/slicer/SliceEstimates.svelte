<script lang="ts">
  import { type SliceResponse } from '../../../api/client';
  import { formatDuration } from '../../../utils/date';
  let { result }: { result: Pick<SliceResponse, 'print_time_seconds' | 'filament_used_g'> } = $props();
  const time = $derived(
    Number.isFinite(result.print_time_seconds) && result.print_time_seconds > 0
      ? result.print_time_seconds < 60
        ? `${result.print_time_seconds}s`
        : formatDuration(result.print_time_seconds)
      : 'Unavailable',
  );
  const filament = $derived(
    Number.isFinite(result.filament_used_g) && result.filament_used_g > 0
      ? `${result.filament_used_g} g`
      : 'Unavailable',
  );
</script>

<section aria-label="Slice estimates" class="shrink-0 text-sm text-white">
  <dl class="flex flex-wrap gap-x-6 gap-y-2">
    <div>
      <dt class="text-bambu-gray-light">Estimated time</dt>
      <dd>{time}</dd>
    </div>
    <div>
      <dt class="text-bambu-gray-light">Estimated filament</dt>
      <dd>{filament}</dd>
    </div>
  </dl>
</section>
