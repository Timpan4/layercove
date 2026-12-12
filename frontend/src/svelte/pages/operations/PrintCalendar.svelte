<script lang="ts">
  import { localDateKey } from '../../../utils/date';

  interface PrintCalendarProps {
    printDates: string[]; // Array of ISO date strings
    months?: number; // How many months to show (default 3)
  }
  let { printDates, months = 3 }: PrintCalendarProps = $props();
  let containerWidth = $state(0);
  let monthLabelRefs = $state<(HTMLDivElement | null)[]>([]);
  let monthLabelLayout = $state<{ tops: number[]; height: number }>({ tops: [], height: 0 });
  const { weeks, monthLabels, printCounts } = $derived.by(() => {
    // Count prints per day. Bucket by local-tz YYYY-MM-DD so an evening
    // print in a negative-UTC-offset region (e.g. CDT) doesn't get
    // attributed to "tomorrow's" UTC cell while its label renders as
    // today (#1446).
    const counts: Record<string, number> = {};
    printDates.forEach((date) => {
      const day = localDateKey(date);
      if (day) counts[day] = (counts[day] || 0) + 1;
    });

    // Generate weeks for the last N months
    const today = new Date();
    const startDate = new Date(today);
    startDate.setMonth(startDate.getMonth() - months);
    startDate.setDate(startDate.getDate() - startDate.getDay()); // Start from Sunday

    const weeks: Date[][] = [];
    const monthLabels: { month: string; weekIndex: number }[] = [];
    let currentWeek: Date[] = [];
    let lastMonth = -1;

    const current = new Date(startDate);
    let weekIndex = 0;

    while (current <= today) {
      if (current.getDay() === 0 && currentWeek.length > 0) {
        weeks.push(currentWeek);
        currentWeek = [];
        weekIndex++;
      }

      // Track month labels
      if (current.getMonth() !== lastMonth) {
        monthLabels.push({
          month: current.toLocaleDateString('en-US', { month: 'short' }),
          weekIndex,
        });
        lastMonth = current.getMonth();
      }

      currentWeek.push(new Date(current));
      current.setDate(current.getDate() + 1);
    }

    if (currentWeek.length > 0) {
      weeks.push(currentWeek);
    }

    return { weeks, monthLabels, printCounts: counts };
  });
  const maxCount = $derived(Math.max(1, ...Object.values(printCounts)));
  const getColor = (count: number) => {
    if (count === 0) return 'bg-bambu-dark';
    const intensity = count / maxCount;
    if (intensity <= 0.25) return 'bg-bambu-green/30';
    if (intensity <= 0.5) return 'bg-bambu-green/50';
    if (intensity <= 0.75) return 'bg-bambu-green/75';
    return 'bg-bambu-green';
  };
  const dayLabels = $derived(['Sun', 'Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat']);
  const numWeeks = $derived(weeks.length);
  const dayLabelWidth = 32;
  const gap = 2;
  const availableWidth = $derived(containerWidth - dayLabelWidth - 16);
  const calculatedCellSize = $derived(
    numWeeks > 0 ? Math.floor((availableWidth - (numWeeks - 1) * gap) / numWeeks) : 12,
  );
  const cellSize = $derived(Math.max(8, Math.min(20, calculatedCellSize)));
  const fontSize = $derived(cellSize <= 10 ? 10 : 12);
  $effect(() => {
    if (!containerWidth) return;
    const labels = monthLabelRefs.filter((element): element is HTMLDivElement => !!element);
    if (labels.length !== monthLabels.length || !labels.length) return;

    const positionLabels = () => {
      const boxes = labels.map((label) => label.getBoundingClientRect());
      const rowHeight = Math.max(...boxes.map((box) => box.height));
      const rowEnds: number[] = [];
      const tops = monthLabels.map(({ weekIndex }, i) => {
        const left = weekIndex * (cellSize + gap);
        let row = rowEnds.findIndex((right) => left >= right + gap);
        if (row === -1) row = rowEnds.length;
        rowEnds[row] = left + boxes[i].width;
        return row * (rowHeight + gap);
      });
      monthLabelLayout = { tops, height: rowEnds.length * (rowHeight + gap) - gap };
    };

    positionLabels();
    const observer = new ResizeObserver(positionLabels);
    labels.forEach((label) => observer.observe(label));
    return () => observer.disconnect();
  });
</script>

<div bind:clientWidth={containerWidth} class="w-full flex justify-center-safe overflow-x-auto">
  {#if containerWidth > 0}
    <div>
      <div
        class="relative mb-1"
        style:margin-left={dayLabelWidth + 4 + gap + 'px'}
        style:width={numWeeks * (cellSize + gap) - gap + 'px'}
        style:height={monthLabelLayout.height + 'px'}
      >
        {#each monthLabels as { month, weekIndex }, i}
          <div
            bind:this={monthLabelRefs[i]}
            class="absolute whitespace-nowrap text-bambu-gray"
            style:font-size={fontSize + 'px'}
            style:left={weekIndex * (cellSize + gap) + 'px'}
            style:top={(monthLabelLayout.tops[i] || 0) + 'px'}
          >
            {month}
          </div>
        {/each}
      </div>
      <div class="flex" style:gap={gap + 'px'}>
        <div
          class="flex flex-col"
          style:gap={gap + 'px'}
          style:margin-right={4 + 'px'}
          style:width={dayLabelWidth + 'px'}
        >
          {#each dayLabels as day, i (day)}
            <div
              class="text-bambu-gray flex items-center"
              style:width={dayLabelWidth + 'px'}
              style:height={cellSize + 'px'}
              style:font-size={fontSize + 'px'}
              style:visibility={i % 2 === 1 ? 'visible' : 'hidden'}
            >
              {day}
            </div>
          {/each}
        </div>
        {#each weeks as week}
          <div class="flex flex-col" style:gap={gap + 'px'}>
            {#each [0, 1, 2, 3, 4, 5, 6] as dayOfWeek}
              {@const day = week.find((d) => d.getDay() === dayOfWeek)}
              {#if !day}
                <div style:width={cellSize + 'px'} style:height={cellSize + 'px'}></div>
              {:else}
                {@const dateStr = localDateKey(day)}
                {@const count = printCounts[dateStr] || 0}
                {@const isToday = dateStr === localDateKey(new Date())}
                <div
                  class={`rounded-sm ${getColor(count)} ${isToday ? 'ring-1 ring-white' : ''}`}
                  style:width={cellSize + 'px'}
                  style:height={cellSize + 'px'}
                  title={`${day.toLocaleDateString()}: ${count} print${count !== 1 ? 's' : ''}`}
                ></div>
              {/if}
            {/each}
          </div>
        {/each}
      </div>
      <div class="flex items-center gap-2 mt-3 text-bambu-gray" style:font-size={fontSize + 'px'}>
        <span>Less</span>
        <div class="flex" style:gap={gap + 'px'}>
          <div class="rounded-sm bg-bambu-dark" style:width={cellSize + 'px'} style:height={cellSize + 'px'}></div>
          <div
            class="rounded-sm bg-bambu-green/30"
            style:width={cellSize + 'px'}
            style:height={cellSize + 'px'}
          ></div>
          <div
            class="rounded-sm bg-bambu-green/50"
            style:width={cellSize + 'px'}
            style:height={cellSize + 'px'}
          ></div>
          <div
            class="rounded-sm bg-bambu-green/75"
            style:width={cellSize + 'px'}
            style:height={cellSize + 'px'}
          ></div>
          <div
            class="rounded-sm bg-bambu-green"
            style:width={cellSize + 'px'}
            style:height={cellSize + 'px'}
          ></div>
        </div>
        <span>More</span>
      </div>
    </div>
  {/if}
</div>
