import { api, type PrintQueueItem, type PrintQueueItemCreate, type PrintQueueItemUpdate, type PrinterStatus } from '../../../api/client';
import { isPlaceholderDate } from '../../../utils/amsHelpers';
import { parseUTCDate, toDateTimeLocalValue } from '../../../utils/date';
import { getColorName } from '../../../utils/colors';
import { DEFAULT_PRINT_OPTIONS, DEFAULT_SCHEDULE_OPTIONS, type FilamentReqsData, type PrintOptions, type ScheduleOptions, type ScheduleType } from './types';

export type Overrides = Record<number, { type: string; color: string }>;
export type MaterialCheck = Awaited<ReturnType<typeof api.checkPrintMaterial>>;

export function initialOptions(item?: PrintQueueItem, settings?: Awaited<ReturnType<typeof api.getSettings>>): PrintOptions {
  return {
    bed_levelling: item?.bed_levelling ?? settings?.default_bed_levelling ?? DEFAULT_PRINT_OPTIONS.bed_levelling,
    flow_cali: item?.flow_cali ?? settings?.default_flow_cali ?? DEFAULT_PRINT_OPTIONS.flow_cali,
    vibration_cali: item?.vibration_cali ?? settings?.default_vibration_cali ?? DEFAULT_PRINT_OPTIONS.vibration_cali,
    layer_inspect: item?.layer_inspect ?? settings?.default_layer_inspect ?? DEFAULT_PRINT_OPTIONS.layer_inspect,
    timelapse: item?.timelapse ?? settings?.default_timelapse ?? DEFAULT_PRINT_OPTIONS.timelapse,
    nozzle_offset_cali: item?.nozzle_offset_cali ?? settings?.default_nozzle_offset_cali ?? DEFAULT_PRINT_OPTIONS.nozzle_offset_cali,
    preheat_override: item?.preheat_override ?? DEFAULT_PRINT_OPTIONS.preheat_override,
    preheat_chamber_target_override: item?.preheat_chamber_target_override ?? null,
  };
}

export function initialSchedule(item?: PrintQueueItem, type?: ScheduleType): ScheduleOptions {
  if (!item) return { ...DEFAULT_SCHEDULE_OPTIONS, scheduleType: type ?? DEFAULT_SCHEDULE_OPTIONS.scheduleType };
  const time = item.scheduled_time && !isPlaceholderDate(item.scheduled_time) ? parseUTCDate(item.scheduled_time) : null;
  return {
    ...DEFAULT_SCHEDULE_OPTIONS,
    scheduleType: time ? 'scheduled' : 'queue',
    scheduledTime: time ? toDateTimeLocalValue(time) : '',
    requireManualStart: item.manual_start,
    requirePreviousSuccess: item.require_previous_success,
    autoOffAfter: item.auto_off_after,
    gcodeInjection: item.gcode_injection ?? false,
  };
}

export function overridesForQueue(
  requirements: FilamentReqsData | undefined, overrides: Overrides, force: Record<number, boolean>, model: boolean,
) {
  const slots = requirements?.filaments ?? Object.entries(overrides).map(([id, value]) => ({ slot_id: Number(id), ...value }));
  const items = slots.flatMap(slot => {
    const id = slot.slot_id;
    const override = overrides[id];
    if (!force[id] && !(model && override)) return [];
    const { type, color } = override ?? slot;
    return [{ slot_id: id, type, color, color_name: getColorName(color), force_color_match: force[id] ?? false }];
  });
  return items.length ? items : undefined;
}

export function dispatchable(status: PrinterStatus) {
  return status.connected && !status.awaiting_plate_clear && !status.ams?.some(ams => ams.dry_time > 0)
    && ['IDLE', 'FINISH', 'FAILED'].includes(status.state ?? '');
}

export interface QueueTarget {
  label: string;
  request: PrintQueueItemCreate;
  confirmation?: string;
}

export interface DispatchPlan {
  targets: QueueTarget[];
  schedule: ScheduleOptions;
  print: PrintOptions;
  overrides: PrintQueueItemCreate['filament_overrides'];
  archiveName: string;
  projectId?: number;
  cleanupLibraryAfterDispatch?: boolean;
  editId?: number;
  quantity: number;
  skipFilamentCheck: boolean;
}

// Queue writes are ordered by plate, then printer. Each ASAP queue has its own
// position counter because inserting every item at the front reverses a batch.
export async function dispatch(plan: DispatchPlan, progress: (current: number) => void) {
  const { targets, schedule, quantity, editId } = plan;
  const printers = new Set(targets.map(target => target.request.printer_id));
  const scheduled = schedule.scheduleType === 'scheduled' ? new Date(schedule.scheduledTime).getTime() : undefined;
  const baseTime = scheduled ?? Date.now();
  const stagger = editId === undefined && schedule.staggerEnabled && schedule.scheduleType !== 'queue' && printers.size > 1;
  let batchId: number | undefined;
  if (editId === undefined && targets.length > 1 && printers.size === 1) {
    const name = plan.archiveName.replace(/(\.gcode)?\.3mf$/i, '') || 'Batch';
    const { archive_id, library_file_id } = targets[0].request;
    try {
      batchId = (await api.createBatch({ name: `${name} · ${targets.length} plates`, archive_id, library_file_id })).id;
    } catch {
      // Grouping is optional. Still queue the individual plates.
    }
  }

  const errors: string[] = [];
  const positions = new Map<number | null | undefined, number>();
  for (const [index, target] of targets.entries()) {
    progress(index + 1);
    const { archive_id, library_file_id, ...routing } = target.request;
    const group = stagger ? Math.floor((index % printers.size) / schedule.staggerGroupSize) : 0;
    const when = group ? baseTime + group * schedule.staggerIntervalMinutes * 60_000 : scheduled;
    const data: PrintQueueItemUpdate = {
      ...routing,
      ...plan.print,
      material_confirmation: target.confirmation,
      require_previous_success: schedule.requirePreviousSuccess,
      auto_off_after: schedule.autoOffAfter,
      gcode_injection: schedule.gcodeInjection,
      manual_start: schedule.scheduleType === 'queue' && schedule.requireManualStart,
      scheduled_time: when == null ? undefined : new Date(when).toISOString(),
      filament_overrides: plan.overrides,
    };
    try {
      if (editId !== undefined && index === 0) {
        await api.updateQueueItem(editId, {
          ...data, scheduled_time: data.scheduled_time ?? null, filament_overrides: plan.overrides ?? null,
        });
      } else {
        const create: PrintQueueItemCreate = {
          ...data, archive_id, library_file_id,
          project_id: plan.projectId, cleanup_library_after_dispatch: plan.cleanupLibraryAfterDispatch,
          batch_id: batchId, quantity: quantity > 1 ? quantity : undefined,
          skip_filament_check: plan.skipFilamentCheck || undefined,
        };
        if (schedule.scheduleType === 'asap') {
          const position = positions.get(create.printer_id) ?? 1;
          create.insert_at_top = true;
          create.insert_position = position;
          positions.set(create.printer_id, position + quantity);
        }
        await api.addToQueue(create);
      }
    } catch (error) {
      errors.push(`${target.label}: ${error instanceof Error ? error.message : String(error)}`);
    }
  }
  return errors;
}
