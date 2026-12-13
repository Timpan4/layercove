<script lang="ts">
  import { untrack } from 'svelte';
  import { t } from '../../i18n';
  import { Calendar, Clock, Hand, Power, Layers, Code, ListOrdered } from '@lucide/svelte';
  import type { ScheduleOptions, ScheduleType } from './types';
  import {
    formatDateInput,
    formatTimeInput,
    parseDateInput,
    parseTimeInput,
    getDatePlaceholder,
    getTimePlaceholder,
    toDateTimeLocalValue,
    type DateFormat,
    type TimeFormat,
  } from '../../../utils/date';

  let { options = $bindable(), dateFormat, timeFormat, canControlPrinter, showStagger, printerCount, hasGcodeSnippets }: {
    options: ScheduleOptions;
    dateFormat: DateFormat;
    timeFormat: TimeFormat;
    canControlPrinter: boolean;
    showStagger: boolean;
    printerCount: number;
    hasGcodeSnippets: boolean;
  } = $props();

  let picker = $state<HTMLInputElement>();
  let dateValue = $state('');
  let timeValue = $state('');
  let isDateValid = $state(true);
  let isTimeValid = $state(true);
  const modes = $derived([
    { type: 'asap', icon: Clock, label: $t('printModal.asap') },
    { type: 'queue', icon: ListOrdered, label: $t('printModal.queue') },
    { type: 'scheduled', icon: Calendar, label: $t('printModal.schedule') },
  ] as const);

  function choose(type: ScheduleType) {
    options.scheduleType = type;
    if (type !== 'queue') options.requireManualStart = false;
  }

  function display(date: Date) {
    dateValue = formatDateInput(date, dateFormat);
    timeValue = formatTimeInput(date, timeFormat);
    isDateValid = isTimeValid = true;
  }

  $effect(() => {
    if (options.scheduleType !== 'scheduled') return;
    // Do not reformat partially typed dates on every keystroke.
    const value = untrack(() => options.scheduledTime);
    const date = value ? new Date(value) : new Date();
    if (!value) {
      date.setHours(date.getHours() + 1, 0, 0, 0);
      options.scheduledTime = toDateTimeLocalValue(date);
    }
    display(date);
  });

  function update(date: string, time: string) {
    dateValue = date;
    timeValue = time;
    const day = parseDateInput(date, dateFormat);
    const clock = parseTimeInput(time);
    isDateValid = Boolean(day);
    isTimeValid = Boolean(clock);
    if (day && clock) day.setHours(clock.hours, clock.minutes, 0, 0);
    options.scheduledTime = day && clock && day.getTime() > Date.now() ? toDateTimeLocalValue(day) : '';
  }

  function fromPicker(value: string) {
    const date = new Date(value);
    if (Number.isNaN(date.getTime())) return;
    display(date);
    options.scheduledTime = date.getTime() > Date.now() ? value : '';
  }
</script>

<div class="space-y-4">
  <div>
    <p class="block text-sm text-bambu-gray mb-2">{$t('printModal.whenToPrint')}</p>
    <div class="flex gap-2">
      {#each modes as { type, label, icon: Icon }}
        <button type="button" aria-pressed={options.scheduleType === type} onclick={() => choose(type)}
          class="flex-1 px-2 py-2 rounded-lg border text-sm flex items-center justify-center gap-1.5 transition-colors {options.scheduleType === type
            ? 'bg-bambu-green border-bambu-green text-white' : 'bg-bambu-dark border-bambu-dark-tertiary text-bambu-gray hover:text-white'}">
          <Icon class="w-4 h-4" />{label}
        </button>
      {/each}
    </div>
  </div>

  {#if options.scheduleType === 'scheduled'}
    <div>
      <p class="block text-sm text-bambu-gray mb-1">{$t('printModal.dateTime')}</p>
      <div class="flex gap-2">
        <div class="flex-1 relative">
          <input
            type="text"
            class={`w-full px-3 py-2 pr-10 bg-bambu-dark border rounded-lg text-white focus:outline-none ${
              isDateValid
                ? 'border-bambu-dark-tertiary focus:border-bambu-green'
                : 'border-red-500'
            }`}
            value={dateValue}
            aria-label={getDatePlaceholder(dateFormat)} oninput={event => update(event.currentTarget.value, timeValue)}
            placeholder={getDatePlaceholder(dateFormat)}
          />
          <button
            type="button"
            onclick={() => picker?.showPicker()} aria-label={$t('printModal.openCalendar')}
            class="absolute right-2 top-1/2 -translate-y-1/2 text-bambu-gray hover:text-white"
            title={$t('printModal.openCalendar')}
          >
            <Calendar class="w-4 h-4" />
          </button>
          <input
            bind:this={picker}
            type="datetime-local"
            class="absolute top-0 left-0 w-0 h-0 opacity-0 pointer-events-none"
            value={options.scheduledTime}
            onchange={event => fromPicker(event.currentTarget.value)}
            tabindex={-1}
          />
        </div>
        <div class="w-32">
          <input
            type="text"
            class={`w-full px-3 py-2 bg-bambu-dark border rounded-lg text-white focus:outline-none ${
              isTimeValid
                ? 'border-bambu-dark-tertiary focus:border-bambu-green'
                : 'border-red-500'
            }`}
            value={timeValue}
            aria-label={getTimePlaceholder(timeFormat)} oninput={event => update(dateValue, event.currentTarget.value)}
            placeholder={getTimePlaceholder(timeFormat)}
          />
        </div>
      </div>

      {#if !isDateValid || !isTimeValid || !options.scheduledTime}
        <p class="mt-1 text-xs text-red-700 dark:text-red-400">
          {$t('printModal.invalidDateTime')}
        </p>
      {/if}
    </div>
  {/if}

  {#if options.scheduleType === 'queue'}
    <div class="flex items-center gap-2">
      <input
        type="checkbox"
        id="requireManualStart"
        bind:checked={options.requireManualStart}
        class="rounded border-bambu-dark-tertiary bg-bambu-dark text-bambu-green focus:ring-bambu-green"
      />
      <label for="requireManualStart" class="text-sm flex items-center gap-1 text-bambu-gray">
        <Hand class="w-3.5 h-3.5" />
        {$t('printModal.requireManualStart')}
      </label>
    </div>
  {/if}

  <div class="flex items-center gap-2">
    <input
      type="checkbox"
      id="requirePrevious"
      bind:checked={options.requirePreviousSuccess}
      class="rounded border-bambu-dark-tertiary bg-bambu-dark text-bambu-green focus:ring-bambu-green"
    />
    <label for="requirePrevious" class="text-sm text-bambu-gray">
      {$t('printModal.requirePreviousSuccess')}
    </label>
  </div>

  <div class="flex items-center gap-2">
    <input
      type="checkbox"
      id="autoOffAfter"
      bind:checked={options.autoOffAfter}
      disabled={!canControlPrinter}
      class="rounded border-bambu-dark-tertiary bg-bambu-dark text-bambu-green focus:ring-bambu-green disabled:opacity-50"
    />
    <label for="autoOffAfter" class={`text-sm flex items-center gap-1 ${canControlPrinter ? 'text-bambu-gray' : 'text-bambu-gray/50'}`}>
      <Power class="w-3.5 h-3.5" />
      {$t('printModal.autoOffAfter')}
    </label>
  </div>

  {#if hasGcodeSnippets}
    <div class="flex items-center gap-2">
      <input
        type="checkbox"
        id="gcodeInjection"
        bind:checked={options.gcodeInjection}
        class="rounded border-bambu-dark-tertiary bg-bambu-dark text-bambu-green focus:ring-bambu-green"
      />
      <label for="gcodeInjection" class="text-sm flex items-center gap-1 text-bambu-gray">
        <Code class="w-3.5 h-3.5" />
        {$t('printModal.gcodeInjection', 'Inject auto-print G-code')}
      </label>
    </div>
  {/if}

  {#if showStagger && options.scheduleType !== 'queue'}
    <div class="space-y-3">
      <div class="flex items-center gap-2">
        <input
          type="checkbox"
          id="staggerEnabled"
          bind:checked={options.staggerEnabled}
          class="rounded border-bambu-dark-tertiary bg-bambu-dark text-bambu-green focus:ring-bambu-green"
        />
        <label for="staggerEnabled" class="text-sm flex items-center gap-1 text-bambu-gray">
          <Layers class="w-3.5 h-3.5" />
          {$t('printModal.staggerPrinterStarts', 'Stagger printer starts')}
        </label>
      </div>

      {#if options.staggerEnabled}
        <div class="ml-6 space-y-3">
          <div class="flex gap-3">
            <div class="flex-1">
              <label for="staggerGroupSize" class="block text-xs text-bambu-gray mb-1">{$t('printModal.staggerGroupSize', 'Group size')}</label>
              <input id="staggerGroupSize"
                type="number"
                min={1}
                max={printerCount}
                required bind:value={options.staggerGroupSize}
                class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white text-sm focus:outline-none focus:border-bambu-green"
              />
            </div>
            <div class="flex-1">
              <label for="staggerInterval" class="block text-xs text-bambu-gray mb-1">{$t('printModal.staggerInterval', 'Interval (min)')}</label>
              <input id="staggerInterval"
                type="number"
                min={1}
                max={60}
                required bind:value={options.staggerIntervalMinutes}
                class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white text-sm focus:outline-none focus:border-bambu-green"
              />
            </div>
          </div>
          {#if printerCount > 0 && options.staggerGroupSize && options.staggerIntervalMinutes}
            {@const groupCount = Math.ceil(printerCount / options.staggerGroupSize)}
            {@const lastGroupSize = printerCount % options.staggerGroupSize}
            {@const totalMinutes = (groupCount - 1) * options.staggerIntervalMinutes}
              <p class="text-xs text-bambu-gray">
                {$t('printModal.staggerPreview', '{{printers}} printers → {{groups}} groups of {{size}}, starting every {{interval}} min', {
                  printers: printerCount,
                  groups: groupCount,
                  size: options.staggerGroupSize,
                  interval: options.staggerIntervalMinutes,
                })}
                {lastGroupSize !== 0 && options.staggerGroupSize < printerCount
                  ? ` (${$t('printModal.staggerLastGroup', 'last group: {{count}}', { count: lastGroupSize })})`
                  : ''}
                {groupCount > 1
                  ? ` (${$t('printModal.staggerTotal', 'total: {{minutes}} min', { minutes: totalMinutes })})`
                  : ''}
              </p>
            {/if}
        </div>
      {/if}
    </div>
  {/if}

  <p class="text-xs text-bambu-gray">
    {options.scheduleType === 'asap'
      ? $t('printModal.helpAsap')
      : options.scheduleType === 'scheduled'
      ? $t('printModal.helpSchedule')
      : $t('printModal.helpQueue')}
  </p>
</div>
