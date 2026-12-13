import type { PresetRef, PrintQueueItem, SliceRequest, SliceResponse } from '../../../api/client';

/**
 * Mode of operation for the PrintModal.
 * - 'create': Create a print queue item from an archive or library file
 * - 'edit-queue-item': Edit existing queue item (all options + existing values)
 */
export type PrintModalMode = 'create' | 'edit-queue-item';

/**
 * Props for the unified PrintModal component.
 *
 * Either archiveId or libraryFileId must be provided.
 * - archiveId: For reprinting/queueing archives
 * - libraryFileId: For printing library files directly
 */
export interface PrintModalProps {
  /** Modal operation mode */
  mode: PrintModalMode;
  /** Archive ID to print (mutually exclusive with libraryFileId) */
  archiveId?: number;
  /** Library file ID to print (mutually exclusive with archiveId) */
  libraryFileId?: number;
  /** Display name for the print */
  archiveName: string;
  /** Slicer estimates for the completed artifact shown in this handoff. */
  sliceEstimates?: Pick<SliceResponse, 'print_time_seconds' | 'filament_used_g'>;
  /** Existing queue item (only for edit-queue-item mode) */
  queueItem?: PrintQueueItem;
  /** Pre-select specific printers when opening the modal */
  suggestedPrinterId?: number;
  initialSelectedPrinterIds?: number[];
  /** Initial scheduling choice for new queue items. */
  initialScheduleType?: ScheduleType;
  /** Handler for closing the modal */
  onClose: () => void;
  /** Handler for successful operation */
  onSuccess?: () => void;
  /** Project ID to associate the resulting archive with (only when triggered from project view) */
  projectId?: number;
  /** Delete the LibraryFile after dispatch — used by the Printers-page Direct-Print flow
   *  so transient uploads don't linger in File Manager. Only applies to library-file prints. */
  cleanupLibraryAfterDispatch?: boolean;
}

/**
 * Print options that can be configured for a print job.
 */
export type PreheatOverride = 'inherit' | 'on' | 'off';

export interface PrintOptions {
  bed_levelling: boolean;
  flow_cali: boolean;
  vibration_cali: boolean;
  layer_inspect: boolean;
  timelapse: boolean;
  nozzle_offset_cali: boolean;
  // Per-item preheat / heat-soak override (#1468). 'inherit' uses the global
  // Settings → Workflow toggle; 'on' / 'off' force the per-print decision.
  // chamber_target_override is non-null to bypass the per-filament-type
  // derivation with an explicit °C target.
  preheat_override: PreheatOverride;
  preheat_chamber_target_override: number | null;
}

/**
 * Default print options values.
 */
export const DEFAULT_PRINT_OPTIONS: PrintOptions = {
  bed_levelling: true,
  flow_cali: false,
  vibration_cali: true,
  layer_inspect: false,
  timelapse: false,
  nozzle_offset_cali: true,
  preheat_override: 'inherit',
  preheat_chamber_target_override: null,
};

/**
 * Schedule type for queue items.
 */
export type ScheduleType = 'asap' | 'queue' | 'scheduled';

/**
 * Schedule options for queue items.
 */
export interface ScheduleOptions {
  scheduleType: ScheduleType;
  scheduledTime: string;
  requireManualStart: boolean;
  requirePreviousSuccess: boolean;
  autoOffAfter: boolean;
  gcodeInjection: boolean;
  staggerEnabled: boolean;
  staggerGroupSize: number;
  staggerIntervalMinutes: number;
}

/**
 * Default schedule options values.
 */
export const DEFAULT_SCHEDULE_OPTIONS: ScheduleOptions = {
  scheduleType: 'asap',
  scheduledTime: '',
  requireManualStart: false,
  requirePreviousSuccess: false,
  autoOffAfter: false,
  gcodeInjection: false,
  staggerEnabled: false,
  staggerGroupSize: 2,
  staggerIntervalMinutes: 5,
};

/**
 * Plate information from a multi-plate 3MF file.
 */
export interface PlateInfo {
  index: number;
  name: string | null;
  has_thumbnail: boolean;
  thumbnail_url: string | null;
  objects: string[];
  filaments: Array<{
    type: string;
    color: string;
  }>;
  print_time_seconds: number | null;
  filament_used_grams: number | null;
  bed_type?: string | null;  // Build plate type for this plate, e.g. "Textured PEI Plate" (#1281)
}

/**
 * Assignment mode for queue items.
 * - 'printer': Assign to specific printer(s)
 * - 'model': Assign to any printer of a specific model (load balancing)
 */
export type AssignmentMode = 'printer' | 'model';

/**
 * Filament requirement data structure.
 */
export interface FilamentReqsData {
  filaments: Array<{
    slot_id: number;
    type: string;
    color: string;
    used_grams: number;
    used_meters: number;
    nozzle_id?: number;
    /** Bambu SKU code from the 3MF (e.g. `GFA01` = Bambu PLA Matte, `P4d64437`
     *  = user custom). Used to resolve the "original" filament label in
     *  FilamentOverride against the builtin + cloud user-preset maps. #1718. */
    tray_info_idx?: string;
  }>;
}

export interface CatalogFilamentSlot {
  slot_id?: number;
  type: string;
  color: string;
  used_in_plate?: boolean;
}

export interface ResolvedCatalogSliceSelection {
  destinationArtifactKind: NonNullable<SliceRequest['destination_artifact_kind']>;
  printerId: number;
  bindingId: number;
  processProfileId: number;
  filamentProfileIds: number[];
  printerPreset: PresetRef;
  processPreset: PresetRef;
  filamentPresets: PresetRef[];
  acknowledgement: Record<string, unknown> | null;
  evidence: Record<string, unknown>;
}

export interface CatalogSelectionInput {
  filamentSlots: CatalogFilamentSlot[];
  embeddedProcess?: string | null;
}

export interface CatalogSliceSelectorProps {
  selection: import('./catalogSliceSelection.svelte').CatalogSliceSelectionState;
  filamentSlots: CatalogFilamentSlot[];
  disabled?: boolean;
}

export interface TrackedJob {
  id: number;
  kind: 'libraryFile' | 'archive';
  sourceName: string;
}
