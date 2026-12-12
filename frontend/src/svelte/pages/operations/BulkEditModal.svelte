<script lang="ts">
  import { X } from '@lucide/svelte';
  import { type PrintQueueBulkUpdate } from '../../../api/client';
  import TriStateToggle from './TriStateToggle.svelte';
  import Modal from '../../Modal.svelte';
  import Button from '../../Button.svelte';

  let {
    selectedCount,
    printers,
    onSave,
    onClose,
    isSaving,
    canControlPrinter,
    t,
  }: {
    selectedCount: number;
    printers: { id: number; name: string; nozzle_count?: number }[];
    onSave: (data: Partial<PrintQueueBulkUpdate>) => void;
    onClose: () => void;
    isSaving: boolean;
    canControlPrinter: boolean;
    t: (key: string, options?: Record<string, unknown>) => string;
  } = $props();
  let printerId = $state<number | null | 'unchanged'>('unchanged');
  let manualStart = $state<boolean | 'unchanged'>('unchanged');
  let autoOffAfter = $state<boolean | 'unchanged'>('unchanged');
  let requirePreviousSuccess = $state<boolean | 'unchanged'>('unchanged');
  let bedLevelling = $state<boolean | 'unchanged'>('unchanged');
  let flowCali = $state<boolean | 'unchanged'>('unchanged');
  let vibrationCali = $state<boolean | 'unchanged'>('unchanged');
  let layerInspect = $state<boolean | 'unchanged'>('unchanged');
  let timelapse = $state<boolean | 'unchanged'>('unchanged');
  let useAms = $state<boolean | 'unchanged'>('unchanged');
  let nozzleOffsetCali = $state<boolean | 'unchanged'>('unchanged');
  const hasDualNozzlePrinter = $derived(printers.some((p) => p.nozzle_count === 2));
  const handleSave = () => {
    const data: Partial<PrintQueueBulkUpdate> = {};
    if (printerId !== 'unchanged') data.printer_id = printerId;
    if (manualStart !== 'unchanged') data.manual_start = manualStart;
    if (autoOffAfter !== 'unchanged') data.auto_off_after = autoOffAfter;
    if (requirePreviousSuccess !== 'unchanged') data.require_previous_success = requirePreviousSuccess;
    if (bedLevelling !== 'unchanged') data.bed_levelling = bedLevelling;
    if (flowCali !== 'unchanged') data.flow_cali = flowCali;
    if (vibrationCali !== 'unchanged') data.vibration_cali = vibrationCali;
    if (layerInspect !== 'unchanged') data.layer_inspect = layerInspect;
    if (timelapse !== 'unchanged') data.timelapse = timelapse;
    if (useAms !== 'unchanged') data.use_ams = useAms;
    if (nozzleOffsetCali !== 'unchanged') data.nozzle_offset_cali = nozzleOffsetCali;
    onSave(data);
  };
  const hasChanges = $derived(
    printerId !== 'unchanged' ||
      manualStart !== 'unchanged' ||
      autoOffAfter !== 'unchanged' ||
      requirePreviousSuccess !== 'unchanged' ||
      bedLevelling !== 'unchanged' ||
      flowCali !== 'unchanged' ||
      vibrationCali !== 'unchanged' ||
      layerInspect !== 'unchanged' ||
      timelapse !== 'unchanged' ||
      useAms !== 'unchanged' ||
      nozzleOffsetCali !== 'unchanged',
  );
</script>

<Modal label={t('queue.bulkEdit.title', { count: selectedCount })} close={onClose} class="max-w-lg">
  <div class="flex items-center justify-between p-4 border-b border-bambu-dark-tertiary">
    <h2 class="text-lg font-semibold text-white">{t('queue.bulkEdit.title', { count: selectedCount })}</h2>
    <button aria-label={t('common.close')} onclick={onClose} class="p-1 hover:bg-bambu-dark rounded">
      <X class="w-5 h-5 text-bambu-gray" />
    </button>
  </div>
  <div class="p-4 space-y-4">
    <p class="text-sm text-bambu-gray">{t('queue.bulkEdit.description')}</p>
    <div>
      <label for="queue-bulk-printer" class="block text-sm font-medium text-white mb-2">
        {t('queue.bulkEdit.printer')}
      </label>
      <select
        id="queue-bulk-printer"
        value={printerId === null ? 'null' : printerId === 'unchanged' ? 'unchanged' : String(printerId)}
        onchange={(e) => {
          const val = e.currentTarget.value;
          if (val === 'unchanged') printerId = 'unchanged';
          else if (val === 'null') printerId = null;
          else printerId = Number(val);
        }}
        class="w-full px-3 py-2 bg-bambu-dark border border-bambu-dark-tertiary rounded-lg text-white focus:border-bambu-green focus:outline-none"
      >
        <option value="unchanged">{t('queue.bulkEdit.noChange')}</option>
        <option value="null">{t('queue.filter.unassigned')}</option>
        {#each printers as p (p.id)}
          <option value={p.id}>{p.name}</option>
        {/each}
      </select>
    </div>
    <div>
      <span class="block text-sm font-medium text-white mb-2">{t('queue.bulkEdit.queueOptions')}</span>
      <div class="space-y-2">
        <TriStateToggle
          label={t('queue.bulkEdit.staged')}
          value={manualStart}
          onChange={(v) => (manualStart = v)}
          {t}
        />
        <TriStateToggle
          label={t('queue.bulkEdit.autoPowerOff')}
          value={autoOffAfter}
          onChange={(v) => (autoOffAfter = v)}
          disabled={!canControlPrinter}
          {t}
        />
        <TriStateToggle
          label={t('queue.bulkEdit.requirePrevious')}
          value={requirePreviousSuccess}
          onChange={(v) => (requirePreviousSuccess = v)}
          {t}
        />
      </div>
    </div>
    <div>
      <span class="block text-sm font-medium text-white mb-2">{t('queue.bulkEdit.printOptions')}</span>
      <div class="space-y-2">
        <TriStateToggle
          label={t('queue.bulkEdit.bedLevelling')}
          value={bedLevelling}
          onChange={(v) => (bedLevelling = v)}
          {t}
        />
        <TriStateToggle
          label={t('queue.bulkEdit.flowCalibration')}
          value={flowCali}
          onChange={(v) => (flowCali = v)}
          {t}
        />
        <TriStateToggle
          label={t('queue.bulkEdit.vibrationCalibration')}
          value={vibrationCali}
          onChange={(v) => (vibrationCali = v)}
          {t}
        />
        <TriStateToggle
          label={t('queue.bulkEdit.layerInspection')}
          value={layerInspect}
          onChange={(v) => (layerInspect = v)}
          {t}
        />
        <TriStateToggle
          label={t('queue.bulkEdit.timelapse')}
          value={timelapse}
          onChange={(v) => (timelapse = v)}
          {t}
        />
        <TriStateToggle label={t('queue.bulkEdit.useAms')} value={useAms} onChange={(v) => (useAms = v)} {t} />
        {#if hasDualNozzlePrinter}
          <TriStateToggle
            label={t('queue.bulkEdit.nozzleOffsetCali')}
            value={nozzleOffsetCali}
            onChange={(v) => (nozzleOffsetCali = v)}
            {t}
          />
        {/if}
      </div>
    </div>
  </div>
  <div class="flex justify-end gap-3 p-4 border-t border-bambu-dark-tertiary">
    <Button variant="secondary" onclick={onClose}>{t('common.cancel')}</Button>
    <Button onclick={handleSave} disabled={!hasChanges || isSaving}>
      {isSaving ? t('common.saving') : t('queue.bulkEdit.applyChanges')}
    </Button>
  </div>
</Modal>
