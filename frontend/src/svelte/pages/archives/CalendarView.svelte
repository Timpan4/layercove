<script lang="ts">
  import { ChevronLeft, ChevronRight } from '@lucide/svelte';
  import { api } from '../../../api/client';
  import { auth } from '../../auth.svelte';
  import { currentMediaToken } from '../fleet/live.svelte';
  import type { Archive } from '../../../api/client';
  import { parseUTCDate } from '../../../utils/date';

  interface CalendarViewProps {
    archives: Archive[];
    onArchiveClick?: (archive: Archive) => void;
    highlightedArchiveId?: number | null;
  }

  function getDaysInMonth(year: number, month: number): number {
    return new Date(year, month + 1, 0).getDate();
  }

  function getFirstDayOfMonth(year: number, month: number): number {
    return new Date(year, month, 1).getDay();
  }

  const MONTH_NAMES = [
    'January',
    'February',
    'March',
    'April',
    'May',
    'June',
    'July',
    'August',
    'September',
    'October',
    'November',
    'December',
  ];

  const DAY_NAMES = ['Sun', 'Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat'];
  let { archives, onArchiveClick, highlightedArchiveId }: CalendarViewProps = $props();

  const today = new Date();
  let currentMonth = $state(today.getMonth());
  let currentYear = $state(today.getFullYear());
  let selectedDate = $state<string | null>(null);
  let selectedArchiveId = $state<number | null>(null);
  const archivesByDate = $derived.by(() => {
    const map = new Map<string, Archive[]>();
    archives.forEach((archive) => {
      const date = parseUTCDate(archive.completed_at || archive.created_at) || new Date();
      const key = `${date.getFullYear()}-${String(date.getMonth() + 1).padStart(2, '0')}-${String(date.getDate()).padStart(2, '0')}`;
      const existing = map.get(key) || [];
      existing.push(archive);
      map.set(key, existing);
    });
    return map;
  });
  const daysInMonth = $derived(getDaysInMonth(currentYear, currentMonth));
  const firstDay = $derived(getFirstDayOfMonth(currentYear, currentMonth));

  const prevMonth = () => {
    if (currentMonth === 0) {
      currentMonth = 11;
      currentYear = currentYear - 1;
    } else {
      currentMonth = currentMonth - 1;
    }
  };

  const nextMonth = () => {
    if (currentMonth === 11) {
      currentMonth = 0;
      currentYear = currentYear + 1;
    } else {
      currentMonth = currentMonth + 1;
    }
  };

  const goToToday = () => {
    currentMonth = today.getMonth();
    currentYear = today.getFullYear();
  };

  const calendarDays = $derived(
    Array.from({ length: daysInMonth + firstDay }, (_, index) =>
      index < firstDay ? null : index - firstDay + 1,
    ),
  );
  const selectedArchives = $derived(selectedDate ? archivesByDate.get(selectedDate) || [] : []);

  const handleDateSelect = (dateKey: string | null) => {
    if (dateKey !== selectedDate) {
      selectedArchiveId = null;
    }
    selectedDate = dateKey;
  };
</script>

<div class="flex flex-col lg:flex-row gap-6">
  <!-- Calendar -->
  <div class="flex-1">
    <!-- Header -->
    <div class="flex items-center justify-between mb-4">
      <button
        onclick={prevMonth}
        aria-label="Previous month"
        class="p-2 hover:bg-bambu-dark-tertiary rounded-lg transition-colors"
      >
        <ChevronLeft class="w-5 h-5 text-bambu-gray" />
      </button>
      <div class="flex items-center gap-3">
        <h2 class="text-lg font-semibold text-white">{MONTH_NAMES[currentMonth]} {currentYear}</h2>
        <button
          onclick={goToToday}
          class="px-2 py-1 text-xs bg-bambu-dark-tertiary hover:bg-bambu-green/20 text-bambu-gray hover:text-white rounded transition-colors"
        >
          Today
        </button>
      </div>
      <button
        onclick={nextMonth}
        aria-label="Next month"
        class="p-2 hover:bg-bambu-dark-tertiary rounded-lg transition-colors"
      >
        <ChevronRight class="w-5 h-5 text-bambu-gray" />
      </button>
    </div>
    <!-- Day headers -->
    <div class="grid grid-cols-7 gap-1 mb-1">
      {#each DAY_NAMES as day (day)}
        <div class="text-center text-xs text-bambu-gray py-2">{day}</div>
      {/each}
    </div>
    <!-- Calendar grid -->
    <div class="grid grid-cols-7 gap-1">
      {#each calendarDays as day}
        {#if day === null}
          <div class="aspect-square"></div>
        {:else}
          {@const dateKey = `${currentYear}-${String(currentMonth + 1).padStart(2, '0')}-${String(day).padStart(2, '0')}`}
          {@const dayArchives = archivesByDate.get(dateKey) || []}
          {@const hasArchives = dayArchives.length > 0}
          {@const isToday =
            day === today.getDate() &&
            currentMonth === today.getMonth() &&
            currentYear === today.getFullYear()}
          {@const isSelected = dateKey === selectedDate}
          {@const successCount = dayArchives.filter((a) => a.status === 'completed').length}
          {@const failedCount = dayArchives.filter((a) => a.status === 'failed').length}
          <button
            onclick={() => handleDateSelect(isSelected ? null : dateKey)}
            class={`aspect-square rounded-lg p-1 flex flex-col items-center justify-center transition-colors relative ${
              isSelected
                ? 'bg-bambu-green text-white'
                : isToday
                  ? 'bg-bambu-green/20 text-white ring-2 ring-bambu-green'
                  : hasArchives
                    ? 'bg-bambu-dark-tertiary hover:bg-bambu-dark-tertiary/70 text-white'
                    : 'hover:bg-bambu-dark-tertiary/50 text-bambu-gray'
            }`}
          >
            <span class={`text-sm font-medium ${isToday && !isSelected ? 'text-bambu-green' : ''}`}>
              {day}
            </span>
            {#if hasArchives}
              <div class="absolute bottom-1 left-1/2 -translate-x-1/2 flex items-center gap-1">
                <div
                  class={`w-2 h-2 rounded-full ${
                    failedCount > 0 && successCount === 0
                      ? 'bg-red-400'
                      : failedCount > 0
                        ? 'bg-yellow-400'
                        : 'bg-green-400'
                  }`}
                ></div>
                <span class="text-xs font-medium">{dayArchives.length}</span>
              </div>
            {/if}
          </button>
        {/if}
      {/each}
    </div>
    <!-- Monthly stats -->
    <div class="mt-4 pt-4 border-t border-bambu-dark-tertiary">
      <div class="grid grid-cols-3 gap-4 text-center">
        <div>
          <div class="text-2xl font-bold text-white">
            {archives.filter((a) => {
              const d = parseUTCDate(a.completed_at || a.created_at) || new Date();
              return d.getMonth() === currentMonth && d.getFullYear() === currentYear;
            }).length}
          </div>
          <div class="text-xs text-bambu-gray">Prints this month</div>
        </div>
        <div>
          <div class="text-2xl font-bold text-green-700 dark:text-green-400">
            {archives.filter((a) => {
              const d = parseUTCDate(a.completed_at || a.created_at) || new Date();
              return (
                d.getMonth() === currentMonth && d.getFullYear() === currentYear && a.status === 'completed'
              );
            }).length}
          </div>
          <div class="text-xs text-bambu-gray">Successful</div>
        </div>
        <div>
          <div class="text-2xl font-bold text-red-700 dark:text-red-400">
            {archives.filter((a) => {
              const d = parseUTCDate(a.completed_at || a.created_at) || new Date();
              return (
                d.getMonth() === currentMonth && d.getFullYear() === currentYear && a.status === 'failed'
              );
            }).length}
          </div>
          <div class="text-xs text-bambu-gray">Failed</div>
        </div>
      </div>
    </div>
  </div>
  <!-- Selected day details -->
  <div class="lg:w-80 bg-bambu-dark rounded-xl p-4">
    {#if selectedDate}
      <h3 class="text-sm font-medium text-bambu-gray mb-3">
        {new Date(selectedDate + 'T12:00:00').toLocaleDateString('en-US', {
          weekday: 'long',
          month: 'long',
          day: 'numeric',
          year: 'numeric',
        })}
      </h3>
      {#if selectedArchives.length > 0}
        <div class="calendar-scroll space-y-2 max-h-96 overflow-y-auto">
          {#each selectedArchives as archive}
            {@const isHighlighted = archive.id === selectedArchiveId || archive.id === highlightedArchiveId}
            <button
              onclick={() => {
                selectedArchiveId = archive.id;
                onArchiveClick?.(archive);
              }}
              class={`w-full flex items-center gap-3 p-2 rounded-lg transition-colors text-left ${
                !isHighlighted ? 'hover:bg-bambu-dark-tertiary' : ''
              }`}
              style:outline={isHighlighted ? '4px solid #facc15' : undefined}
              style:outline-offset="2px"
            >
              {#if archive.thumbnail_path}
                <img
                  src={auth.authEnabled && !currentMediaToken()
                    ? undefined
                    : api.getArchiveThumbnail(archive.id)}
                  alt=""
                  class="w-12 h-12 rounded object-cover"
                />
              {:else}
                <div class="w-12 h-12 rounded bg-bambu-dark-tertiary flex items-center justify-center">
                  <span class="text-xs text-bambu-gray">3MF</span>
                </div>
              {/if}
              <div class="flex-1 min-w-0">
                <p class="text-sm text-white truncate">{archive.print_name || archive.filename}</p>
                <div class="flex items-center gap-2 text-xs">
                  <span
                    class={archive.status === 'failed'
                      ? 'text-red-700 dark:text-red-400'
                      : archive.status === 'completed'
                        ? 'text-green-700 dark:text-green-400'
                        : 'text-bambu-gray'}
                  >
                    {archive.status === 'aborted'
                      ? 'Cancelled'
                      : archive.status.charAt(0).toUpperCase() + archive.status.slice(1)}
                  </span>
                  {#if archive.filament_color}
                    <div class="flex gap-0.5">
                      {#each archive.filament_color.split(',') as color}
                        <div
                          class="w-3 h-3 rounded-full border border-black/20"
                          style:background-color={color}
                        ></div>
                      {/each}
                    </div>
                  {/if}
                </div>
              </div>
            </button>
          {/each}
        </div>
      {:else}
        <p class="text-sm text-bambu-gray">No prints on this day</p>
      {/if}
    {:else}
      <div class="text-center py-8"><p class="text-sm text-bambu-gray">Select a day to see prints</p></div>
    {/if}
  </div>
</div>
