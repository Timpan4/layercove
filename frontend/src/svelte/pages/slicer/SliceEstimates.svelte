<script lang="ts">
  import { t } from '../../i18n';
  import { type SliceResponse } from '../../../api/client';
  import { formatDuration } from '../../../utils/date';
  let { result }: { result: Pick<SliceResponse, 'print_time_seconds' | 'filament_used_g'> } = $props();
  const time = $derived(
    Number.isFinite(result.print_time_seconds) && result.print_time_seconds > 0
      ? result.print_time_seconds < 60
        ? `${result.print_time_seconds}s`
        : formatDuration(result.print_time_seconds)
      : $t('slicerReview.unavailable'),
  );
  const filament = $derived(
    Number.isFinite(result.filament_used_g) && result.filament_used_g > 0
      ? `${result.filament_used_g} g`
      : $t('slicerReview.unavailable'),
  );
</script>

<section aria-label={$t('slicerReview.estimates')} class="shrink-0 text-sm text-white">
  <dl class="flex flex-wrap gap-x-6 gap-y-2">
    <div>
      <dt class="text-bambu-gray-light">{$t('slicerReview.time')}</dt>
      <dd>{time}</dd>
    </div>
    <div>
      <dt class="text-bambu-gray-light">{$t('slicerReview.material')}</dt>
      <dd>{filament}</dd>
    </div>
  </dl>
</section>
