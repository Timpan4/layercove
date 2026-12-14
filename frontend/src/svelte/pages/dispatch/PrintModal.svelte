<script lang="ts">
  import { untrack } from 'svelte';
  import { AlertCircle, AlertTriangle, LoaderCircle, Pencil, Printer, X } from '@lucide/svelte';
  import { api, type PrintQueueItemCreate } from '../../../api/client';
  import { getBedTypeInfo } from '../../../utils/bedType';
  import { getCurrencySymbol } from '../../../utils/currency';
  import { formatDuration } from '../../../utils/date';
  import { hasPermission } from '../../auth.svelte';
  import { t } from '../../i18n';
  import { showToast } from '../../toast.svelte';
  import Button from '../../Button.svelte';
  import PlateSelector from './PlateSelector.svelte';
  import PrinterSelector from './PrinterSelector.svelte';
  import FilamentMapping from './FilamentMapping.svelte';
  import FilamentOverride from './FilamentOverride.svelte';
  import PrintOptionsPanel from './PrintOptions.svelte';
  import ScheduleOptionsPanel from './ScheduleOptions.svelte';
  import { resource } from './resource.svelte';
  import { modal } from './modal';
  import { printerData } from './printers.svelte';
  import { filamentLabels } from './filamentLabels.svelte';
  import { assignmentMap, mapFilaments, type ManualMappings } from './mapping';
  import { dispatch, dispatchable, initialOptions, initialSchedule, overridesForQueue, type Overrides, type MaterialCheck } from './dispatch';
  import type { PrintModalProps, FilamentReqsData, AssignmentMode } from './types';

  let { mode, archiveId, libraryFileId, archiveName, sliceEstimates, queueItem, suggestedPrinterId, initialSelectedPrinterIds,
    initialScheduleType, onClose, onSuccess, projectId, cleanupLibraryAfterDispatch }: PrintModalProps = $props();

  // Each mount represents a distinct dispatch. Never bind form edits back to
  // the queue row or to a caller's array of preselected printers.
  const item = untrack(() => mode === 'edit-queue-item' ? queueItem : undefined);
  const editing = $derived(mode === 'edit-queue-item');
  const source = $derived({ archive_id: archiveId, library_file_id: archiveId ? undefined : libraryFileId });
  let selected = $state<number[]>(item?.printer_id ? [item.printer_id] : untrack(() => [...new Set(initialSelectedPrinterIds ?? (suggestedPrinterId ? [suggestedPrinterId] : []))]));
  let chosen = $state<number[]>(item?.plate_id != null ? [item.plate_id] : []);
  let assignmentMode = $state<AssignmentMode>(item?.target_model ? 'model' : 'printer');
  let targetModel = $state(item?.target_model ?? null);
  let targetLocation = $state(item?.target_location ?? null);
  let options = $state(initialOptions(item));
  let schedule = $state(initialSchedule(item, untrack(() => initialScheduleType)));
  let quantity = $state(1);
  const savedMappings: ManualMappings = {};
  item?.ams_mapping?.forEach((tray, i) => { if (tray >= 0) savedMappings[i + 1] = tray; });
  let manual = $state<Record<number, ManualMappings>>(item?.printer_id ? { [item.printer_id]: savedMappings } : {});
  let custom = $state<Record<number, boolean>>({});
  const savedSlots = item?.filament_overrides ?? [];
  let overrides = $state<Overrides>(Object.fromEntries(savedSlots.map(slot => [slot.slot_id, { type: slot.type, color: slot.color }])));
  let force = $state<Record<number, boolean>>(Object.fromEntries(savedSlots.map(slot => [slot.slot_id, slot.force_color_match === true])));
  let confirmations = $state<Record<string, string>>({});
  let pending = $state(false);
  let submitProgress = $state({ current: 0, total: 0 });
  let errors = $state<string[]>([]);
  let warning = $state('');

  const settingsQuery = resource(() => true, () => api.getSettings());
  const settings = $derived(settingsQuery.data);
  const printerQuery = resource(() => true, () => api.getPrinters());
  const assignments = resource(() => assignmentMode === 'printer' ? true : null, () => api.getAssignments());
  const archive = resource(() => archiveId ?? null, id => api.getArchive(id));
  const file = resource(() => source.library_file_id ?? null, id => api.getLibraryFile(id));
  const slicedForModel = $derived(archive.data?.sliced_for_model || file.data?.sliced_for_model || null);
  const artifactKind = $derived.by(() => {
    const kind = (file.data?.metadata ?? archive.data?.extra_data)?.destination_artifact_kind;
    if (kind === 'klipper_gcode' || kind === 'bambu_3mf') return kind;
    return (file.data?.filename ?? archive.data?.filename ?? archiveName).toLowerCase().endsWith('.gcode') ? 'klipper_gcode' : null;
  });
  const printers = $derived((printerQuery.data ?? []).filter(printer => (editing || printer.is_active)
    && (!artifactKind || printer.provider === (artifactKind === 'klipper_gcode' ? 'moonraker' : 'bambu'))));
  const printerById = $derived(new Map(printers.map(printer => [printer.id, printer])));
  const fleet = printerData(() => initialSelectedPrinterIds?.length && selected.length ? [] : printers, () => selected);
  const singlePrinter = $derived(selected.length === 1 ? printerById.get(selected[0]) : undefined);
  const byModel = $derived(assignmentMode === 'model');
  let externalSpool = $state(false);
  const canChooseSpool = $derived(!editing && !byModel && singlePrinter?.provider === 'bambu'
    && singlePrinter.capabilities?.ams !== false);
  const useAms = $derived(item?.use_ams ?? !(canChooseSpool && externalSpool));
  const dualNozzle = $derived(byModel ? ['H2D', 'H2DPRO', 'H2C', 'X2D'].includes((targetModel ?? '').toUpperCase().replace(/[\s-]/g, ''))
    : selected.some(id => printerById.get(id)?.nozzle_count === 2));

  const plateQuery = resource(() => archiveId ?? libraryFileId ?? null, async id => archiveId
    ? api.getArchivePlates(id) : api.getLibraryFilePlates(id));
  const plates = $derived(plateQuery.data?.plates ?? []);
  const multiPlate = $derived(plateQuery.data?.is_multi_plate ?? false);
  const plateId = $derived(chosen.length === 1 ? chosen[0] : null);
  const bed = $derived(getBedTypeInfo((plates.find(p => p.index === plateId) ?? plates[0])?.bed_type));
  const requirements = resource(() => {
    const id = archiveId ?? libraryFileId;
    if (!id || plateQuery.loading || (multiPlate && plateId === null)) return null;
    return { id, plate: plateId ?? undefined, archive: Boolean(archiveId) };
  }, async (key): Promise<FilamentReqsData> => key.archive
    ? api.getArchiveFilamentRequirements(key.id, key.plate) : api.getLibraryFileFilamentRequirements(key.id, key.plate));
  const unavailable = $derived(plateQuery.error ?? requirements.error);
  const available = resource(() => byModel && targetModel ? { model: targetModel, location: targetLocation } : null,
    key => api.getAvailableFilaments(key.model, key.location ?? undefined));
  const labels = filamentLabels(() => requirements.data);

  $effect(() => {
    if (settings && !editing) {
      options = initialOptions(undefined, settings);
      schedule.staggerGroupSize = settings.stagger_group_size ?? 2;
      schedule.staggerIntervalMinutes = settings.stagger_interval_minutes ?? 5;
    }
  });
  $effect(() => {
    if (plates.length && item?.plate_id == null) chosen = [plates[0].index];
  });
  $effect(() => {
    if (!printerQuery.data || file.loading || archive.loading) return;
    const valid = selected.filter(id => printerById.has(id));
    if (valid.length !== selected.length) selected = valid;
    if (!editing && !byModel && !valid.length && printers.length === 1 && !suggestedPrinterId && !initialSelectedPrinterIds?.length) {
      selected = [printers[0].id];
    }
    if (targetModel && !printers.some(p => p.model === targetModel)) targetModel = null;
  });

  function selectPrinters(ids: number[]) {
    selected = ids;
    externalSpool = false;
    manual = {};
    custom = {};
    confirmations = {};
  }
  function selectPlates(ids: number[]) {
    chosen = ids;
    manual = {};
    custom = {};
    overrides = {};
    force = {};
    confirmations = {};
  }
  function selectModel(model: string | null) {
    targetModel = model;
    targetLocation = null;
    overrides = {};
    force = {};
    confirmations = {};
  }

  const mappings = $derived(new Map(selected.map(id => [id, mapFilaments(
    requirements.data, fleet.statuses.get(id), manual[id] ?? {}, settings?.prefer_lowest_filament, fleet.inventory.get(id),
  )])));
  const singleMapping = $derived(singlePrinter ? mappings.get(singlePrinter.id) : undefined);
  const spools = $derived(new Map(selected.map(id => [id, assignmentMap(assignments.data, id)])));
  const loading = $derived(printerQuery.loading || settingsQuery.loading || file.loading || archive.loading
    || plateQuery.loading || requirements.loading || (!byModel && selected.some(id =>
      !fleet.statuses.has(id) || !fleet.inventory.has(id) || fleet.refreshing.has(id))));
  function mappingFor(id: number) {
    if (!useAms) return null;
    const printer = printerById.get(id);
    if (printer?.capabilities?.ams === false || (!printer?.capabilities && printer?.provider === 'moonraker')) return undefined;
    return mappings.get(id)?.mapping;
  }

  const targets = $derived.by(() => {
    const ids = byModel ? [null] : selected;
    const plateIds = multiPlate ? plates.filter(p => chosen.includes(p.index)).map(p => p.index) : [plateId];
    return plateIds.flatMap(plate => ids.map(id => {
      const printer = id === null ? targetModel : printerById.get(id)?.name;
      const label = `${printer ?? ''}${multiPlate ? ' · Plate ' + plate : ''}`;
      const request: PrintQueueItemCreate = {
        ...source, printer_id: id, plate_id: plate,
        target_model: byModel ? targetModel : null, target_location: byModel ? targetLocation : null,
        ams_mapping: id === null ? undefined : mappingFor(id),
        use_ams: useAms, nozzle_mapping: item?.nozzle_mapping,
      };
      return { label, request, key: JSON.stringify(request) };
    }));
  });

  // One check for every printer/plate pair. A changed mapping hides previous
  // results immediately, and old responses cannot confirm a different request.
  const checks = resource(() => !byModel && !loading && targets.length ? targets : null, async current =>
    Promise.all(current.map(async target => {
      try {
        return { check: await api.checkPrintMaterial(target.request) };
      } catch (error) {
        return { error };
      }
    })));
  const singleCheck = $derived(singlePrinter ? checks.data?.[0]?.check : undefined);
  function confirmed(key: string, check?: MaterialCheck) {
    return check?.confirmation_key && confirmations[key] === check.confirmation_key ? check.confirmation_key : undefined;
  }
  const materialReady = $derived(byModel || targets.every(({ key }, i) => {
    const check = checks.data?.[i]?.check;
    return check && !check.blocking.length && (!check.confirmation_key || confirmed(key, check));
  }));
  const scheduleValid = $derived(schedule.scheduleType !== 'scheduled' || Number.isFinite(Date.parse(schedule.scheduledTime)));
  const canSubmit = $derived(!pending && !loading && !assignments.loading && scheduleValid && materialReady && targets.length > 0
    && Boolean(archiveId || libraryFileId) && (!editing || Boolean(item))
    && (byModel ? targetModel && printers.some(p => p.model === targetModel) : selected.every(id => printerById.has(id))));

  function deficits() {
    if (editing || byModel || settings?.disable_filament_warnings) return [];
    const lines: string[] = [];
    for (const id of selected) {
      if (!mappingFor(id)) continue;
      for (const row of mappings.get(id)?.rows ?? []) {
        if (!row.loaded) continue;
        const spool = spools.get(id)?.get(row.loaded.globalTrayId)?.spool;
        if (!spool || !(spool.label_weight > 0) || !(spool.weight_used >= 0)) continue;
        const remaining = Math.max(0, spool.label_weight - spool.weight_used);
        if (remaining < row.used_grams) {
          lines.push($t('printModal.insufficientFilamentLine', {
            printer: printerById.get(id)?.name, slot: row.loaded.label,
            required: Math.round(row.used_grams), remaining: Math.round(remaining),
          }));
        }
      }
    }
    return lines;
  }

  async function submit(skipFilamentCheck = false) {
    if (!canSubmit) return;
    if (!skipFilamentCheck) {
      const lines = deficits();
      if (lines.length) {
        warning = [$t('printModal.insufficientFilamentMessage'), ...lines].join('\n');
        return;
      }
    }
    warning = '';
    errors = [];
    pending = true;
    const total = targets.length;
    submitProgress = { current: 0, total };
    try {
      errors = await dispatch({
        targets: targets.map((target, i) => ({ ...target, confirmation: confirmed(target.key, checks.data?.[i]?.check) })),
        schedule: { ...schedule }, print: { ...options }, archiveName, projectId, cleanupLibraryAfterDispatch,
        editId: item?.id, quantity: byModel || selected.length === 1 ? quantity : 1, skipFilamentCheck,
        overrides: overridesForQueue(requirements.data, overrides, force, byModel),
      }, current => submitProgress = { current, total });
      const success = total - errors.length;
      if (success) window.dispatchEvent(new Event('layercove:queue-updated'));
      if (errors.length) {
        showToast(success ? `${success} succeeded, ${errors.length} failed` : `Failed: ${errors[0]}`, 'error');
        return;
      }
      let later = false;
      if (!editing && schedule.scheduleType === 'asap' && !byModel) {
        const statuses = await Promise.allSettled(selected.map(id => api.getPrinterStatus(id)));
        later = statuses.some(result => result.status === 'rejected' || !dispatchable(result.value));
      }
      showToast(editing ? 'Queue item updated' : later ? $t('queue.printQueuedWillStartWhenIdle')
        : success > 1 ? $t('queue.itemsQueued', { count: success })
        : byModel ? `Queued for any ${targetModel}` : $t('queue.printQueued'));
      onSuccess?.();
      onClose();
    } catch (error) {
      errors = [error instanceof Error ? error.message : String(error)];
    } finally {
      pending = false;
    }
  }

  const action = $derived(schedule.scheduleType === 'queue' ? $t('printModal.queue') : $t('common.print'));
  const title = $derived(editing ? $t('queue.editQueueItem') : action);
  const Icon = $derived(editing ? Pencil : Printer);
  const progressText = $derived(submitProgress.total > 1
    ? $t(editing ? 'queue.savingProgress' : 'queue.addingProgress', submitProgress)
    : $t(editing ? 'common.saving' : 'queue.adding'));

  function close() {
    if (!pending) onClose();
  }
</script>

<dialog use:modal aria-label={title} oncancel={event => { event.preventDefault(); close(); }}
  onpointerdown={event => { if (event.target === event.currentTarget) close(); }}
  class="m-auto w-[calc(100%-2rem)] max-w-2xl max-h-[90vh] overflow-y-auto rounded-xl border border-bambu-dark-tertiary bg-bambu-dark-secondary text-white card-shadow backdrop:bg-black/70">
  <div class="flex items-center justify-between p-4 border-b border-bambu-dark-tertiary">
    <div class="flex items-center gap-2">
      <Icon class="w-5 h-5 text-bambu-green" />
      <h2 class="text-lg font-semibold text-white">{title}</h2>
    </div>
    <Button variant="ghost" size="sm" onclick={close} disabled={pending} aria-label={$t('common.close')}>
      <X class="w-5 h-5" />
    </Button>
  </div>
  <form onsubmit={event => { event.preventDefault(); void submit(); }}>
    <fieldset class="min-w-0 p-4 space-y-4" disabled={pending}>
      <p class="text-sm text-bambu-gray">
        <span class="block mb-1">Print Job</span>
        <span class="text-white font-medium truncate block">{archiveName}</span>
      </p>
      {#if sliceEstimates}
        {@const { print_time_seconds: seconds, filament_used_g: grams } = sliceEstimates}
        <div class="space-y-2">
          <p class="text-xs text-bambu-gray-light">Estimates cover the complete slice.{multiPlate ? ' Plate selections below may change the printed time and filament.' : ''}</p>
          <section aria-label="Slice estimates" class="shrink-0 text-sm text-white">
            <dl class="flex flex-wrap gap-x-6 gap-y-2">
              <div><dt class="text-bambu-gray-light">Estimated time</dt><dd>{Number.isFinite(seconds) && seconds > 0 ? seconds < 60 ? `${seconds}s` : formatDuration(seconds) : 'Unavailable'}</dd></div>
              <div><dt class="text-bambu-gray-light">Estimated filament</dt><dd>{Number.isFinite(grams) && grams > 0 ? `${grams} g` : 'Unavailable'}</dd></div>
            </dl>
          </section>
        </div>
      {/if}
      {#if bed}
        <p class="flex items-center gap-1.5 text-xs text-bambu-gray -mt-2" title={bed.label}>
          <img src={bed.icon} alt="" class="w-4 h-4 object-contain flex-shrink-0" />
          <span class="truncate">{bed.label}</span>
        </p>
      {/if}
      {#if multiPlate && plates.length > 1}
        <PlateSelector {plates} {chosen} {editing} select={selectPlates} />
      {/if}
      {#if printerQuery.error}
        <p role="alert" class="text-red-400">{printerQuery.error.message}
          <button type="button" class="underline" onclick={printerQuery.refresh}>{$t('common.retry')}</button>
        </p>
      {:else if !initialSelectedPrinterIds?.length || !selected.length}
        <PrinterSelector {printers} {selected} {editing} {fleet} {slicedForModel} loading={printerQuery.loading}
          bind:assignmentMode {targetModel} bind:targetLocation {selectModel} {selectPrinters}
          {mappings} bind:custom bind:manual defaultExpanded={settings?.per_printer_mapping_expanded ?? false} />
      {/if}

      {#if byModel && targetModel && requirements.data && available.data?.length}
        <FilamentOverride filaments={requirements.data.filaments} available={available.data} {labels} bind:overrides bind:force />
      {/if}
      {#if slicedForModel && !byModel && singlePrinter?.model && slicedForModel !== singlePrinter.model}
        <div class="p-3 mb-2 bg-yellow-50 dark:bg-yellow-500/10 border border-yellow-300 dark:border-yellow-500/30 rounded-lg flex items-center gap-2">
          <AlertTriangle class="w-4 h-4 text-yellow-600 dark:text-yellow-400 flex-shrink-0" />
          <span class="text-sm text-yellow-700 dark:text-yellow-400">File was sliced for {slicedForModel}, but printing on {singlePrinter.model}</span>
        </div>
      {/if}
      {#if unavailable}
        <div class="flex items-start gap-2 p-3 mb-2 bg-orange-50 dark:bg-orange-500/10 border border-orange-300 dark:border-orange-500/30 rounded-lg text-sm">
          <AlertCircle class="w-4 h-4 text-orange-600 dark:text-orange-400 mt-0.5 flex-shrink-0" />
          <p class="text-orange-700 dark:text-orange-400">
            {archiveId ? 'Archive data unavailable. The source file may have been deleted. Filament mapping is disabled.' : unavailable.message}
          </p>
        </div>
      {/if}
      {#if canChooseSpool}
        <label class="flex items-center gap-2 cursor-pointer text-sm py-2">
          <input type="checkbox" class="accent-bambu-green" checked={externalSpool} disabled={pending}
            onchange={event => {
              externalSpool = event.currentTarget.checked;
              confirmations = {};
              force = {};
            }} />
          Use external spool
        </label>
      {/if}
      {#if !byModel && singlePrinter && singleMapping?.status && singleMapping.rows.length && !unavailable && useAms && singleCheck?.supports_ams !== false}
        {#key singlePrinter.id}
          <FilamentMapping printerId={singlePrinter.id} mapping={singleMapping} {fleet} {labels} bind:manual bind:force
            externalSpool={singleCheck?.external_spool} materialUnknown={singleCheck?.material_unknown}
            defaultExpanded={Boolean(initialSelectedPrinterIds?.length || settings?.per_printer_mapping_expanded)}
            spools={spools.get(singlePrinter.id)} currencySymbol={getCurrencySymbol(settings?.currency || 'USD')}
            defaultCostPerKg={settings?.default_filament_cost ?? 0} />
        {/key}
      {/if}

      {#if byModel}
        <p class="text-sm text-yellow-700 dark:text-yellow-400">
          Filament and nozzle checks run when a printer is assigned. Jobs needing confirmation stay in the queue until you check and confirm that printer.
        </p>
      {:else}
        {#each targets as target, index (target.key)}
          {@const result = checks.data?.[index]}
          {@const check = result?.check}
          {#if result && !check}
            <div role="alert" class="text-sm text-red-400">
              Could not check filament and nozzle for {target.label}.
              <button type="button" onclick={checks.refresh} class="ml-2 underline">Retry check</button>
            </div>
          {:else if !check}
            <p role="status" class="text-sm text-bambu-gray">Checking filament and nozzle for {target.label}…</p>
          {:else}
            <div class="p-3 space-y-2 rounded-lg bg-bambu-dark-secondary text-sm">
              <h4 class="font-medium">{check.external_spool ? 'External spool' : 'Filament and nozzle'} · {target.label}</h4>
              {#if !check.supports_ams || !useAms}
                {#each check.filaments as filament}
                  <p>Required material: <span>{filament.type || 'Unknown'}</span></p>
                {/each}
              {/if}
              {#each check.blocking as message}<p role="alert" class="text-red-400">{message} Printing is blocked.</p>{/each}
              {#each check.advisories as message}<p class="text-yellow-700 dark:text-yellow-400">{message}</p>{/each}
              {#if check.confirmation_key}
                {@const key = check.confirmation_key}
                <label class="flex items-start gap-2 cursor-pointer">
                  <input type="checkbox" class="mt-1 accent-bambu-green" checked={confirmations[target.key] === key}
                    onchange={event => confirmations[target.key] = event.currentTarget.checked ? key : ''} />
                  <span>I loaded the required filament and checked the nozzle for {target.label}</span>
                </label>
              {/if}
              {#if !check.blocking.length && !check.advisories.length}
                <p class="text-bambu-green">Reported filament and nozzle match the file.</p>
              {/if}
            </div>
          {/if}
        {/each}
      {/if}

      {#if !editing || selected.length || (byModel && targetModel)}
        <PrintOptionsPanel bind:options defaultExpanded={Boolean(initialSelectedPrinterIds?.length)} {dualNozzle} />
      {/if}
      {#if !editing && (byModel || selected.length <= 1)}
        <div class="flex items-center gap-3">
          <label for="printQuantity" class="text-sm text-bambu-gray whitespace-nowrap">{$t('queue.quantity', 'Quantity')}</label>
          <input id="printQuantity" type="number" min="1" max="999" required bind:value={quantity}
            class="w-20 px-2 py-1 text-sm bg-bambu-dark border border-bambu-dark-tertiary rounded text-white focus:outline-none focus:ring-1 focus:ring-bambu-green" />
          {#if quantity > 1}
            <span class="text-xs text-bambu-gray">{$t('queue.quantityHint', 'Creates {{count}} queue items', { count: quantity })}</span>
          {/if}
        </div>
      {/if}
      <ScheduleOptionsPanel bind:options={schedule} dateFormat={settings?.date_format || 'system'}
        timeFormat={settings?.time_format || 'system'} canControlPrinter={hasPermission('printers:control')}
        showStagger={!editing && !byModel && selected.length > 1} printerCount={selected.length}
        hasGcodeSnippets={Boolean(settings?.gcode_snippets)} />
      {#each errors as error}
        <div role="alert" class="mb-4 p-3 bg-red-100 dark:bg-red-500/20 border border-red-500/50 rounded-lg text-sm text-red-700 dark:text-red-400">{error}</div>
      {/each}
      <div class="flex gap-3 pt-2">
        <Button variant="secondary" onclick={close} class="flex-1" disabled={pending}>{$t('common.cancel')}</Button>
        <Button type="submit" disabled={!canSubmit} class="flex-1">
          {#if pending}
            <LoaderCircle class="w-4 h-4 animate-spin" />{progressText}
          {:else}
            <Icon class="w-4 h-4" />{editing ? $t('common.save') : action}
          {/if}
        </Button>
      </div>
    </fieldset>
  </form>
</dialog>

{#if warning}
  <dialog use:modal aria-labelledby="insufficient-title" oncancel={() => warning = ''}
    class="m-auto w-full max-w-md rounded-xl bg-bambu-dark-secondary border border-bambu-dark-tertiary p-6 text-white backdrop:bg-black/70">
    <h3 id="insufficient-title" class="font-semibold text-lg text-yellow-400">{$t('printModal.insufficientFilamentTitle')}</h3>
    <p class="mt-3 whitespace-pre-line text-sm">{warning}</p>
    <div class="flex gap-3 mt-6">
      <Button variant="secondary" onclick={() => warning = ''}>{$t('common.cancel')}</Button>
      <Button onclick={() => submit(true)}>{$t('printModal.printAnyway')}</Button>
    </div>
  </dialog>
{/if}
