<script lang="ts">
  import HourlyHeatmap from './HourlyHeatmap.svelte';
  import PrintCalendar from './PrintCalendar.svelte';

  let {
    printDates,
    size = 2,
    dateFrom,
    dateTo,
  }: {
    printDates: string[];
    size?: 1 | 2 | 4;
    dateFrom?: string;
    dateTo?: string;
  } = $props();
  const spanDays = $derived.by(() => {
    if (dateFrom && dateTo) {
      return Math.max((new Date(dateTo).getTime() - new Date(dateFrom).getTime()) / 86400000, 0) + 1;
    }
    if (dateFrom) {
      return Math.max((Date.now() - new Date(dateFrom).getTime()) / 86400000, 0) + 1;
    }
    return Infinity;
  });
  const sizeDefault = $derived(size === 1 ? 3 : size === 2 ? 6 : 12);
  const months = $derived(spanDays === Infinity ? sizeDefault : Math.max(1, Math.ceil(spanDays / 30)));
</script>

{#if spanDays <= 7 && dateFrom && dateTo}
  <HourlyHeatmap {printDates} {dateFrom} {dateTo} />
{:else}
  <PrintCalendar {printDates} {months} />
{/if}
