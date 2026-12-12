import { type InventorySpool } from '../../../api/client';

/** Subset of InventorySpool fields the bulk-edit modal can patch.
 *  Mirrors the agreed set discussed for #1795 — flat per-spool fields only;
 *  K-profile editing stays per-spool.
 */
export type EditableField =
  | 'material'
  | 'subtype'
  | 'brand'
  | 'color_name'
  | 'rgba'
  | 'location_id'
  | 'slicer_filament_name'
  | 'slicer_filament'
  | 'cost_per_kg'
  | 'note'
  | 'label_weight'
  | 'core_weight'
  | 'category'
  | 'low_stock_threshold_pct';

export type FieldSpec = {
  id: EditableField;
  /** searchable = custom dropdown with text input + filtered options (free text allowed).
   *  searchableClosed = same but no custom value (must pick from list — used for storage_location).
   *  text = plain text input.
   *  number = number input.
   *  color = colour picker + hex input.
   *  textarea = multi-line text. */
  type: 'searchable' | 'searchableClosed' | 'text' | 'number' | 'color' | 'textarea';
  labelKey: string;
  min?: number;
  max?: number;
  step?: number;
  /** Hex pattern for the rgba field. */
  pattern?: string;
};

export const FIELDS: FieldSpec[] = [
  { id: 'material', type: 'searchable', labelKey: 'inventory.material' },
  { id: 'subtype', type: 'searchable', labelKey: 'inventory.subtype' },
  { id: 'brand', type: 'searchable', labelKey: 'inventory.brand' },
  { id: 'color_name', type: 'text', labelKey: 'inventory.colorName' },
  { id: 'rgba', type: 'color', labelKey: 'inventory.color', pattern: '^[0-9A-Fa-f]{6}([0-9A-Fa-f]{2})?$' },
  { id: 'location_id', type: 'searchableClosed', labelKey: 'inventory.storageLocation' },
  { id: 'slicer_filament_name', type: 'searchable', labelKey: 'inventory.slicerFilamentName' },
  { id: 'slicer_filament', type: 'searchable', labelKey: 'inventory.slicerFilament' },
  { id: 'cost_per_kg', type: 'number', labelKey: 'inventory.costPerKg', min: 0, step: 0.01 },
  { id: 'note', type: 'textarea', labelKey: 'inventory.note' },
  { id: 'label_weight', type: 'number', labelKey: 'inventory.labelWeight', min: 1, step: 1 },
  { id: 'core_weight', type: 'number', labelKey: 'inventory.coreWeight', min: 0, step: 1 },
  { id: 'category', type: 'searchable', labelKey: 'inventory.category' },
  {
    id: 'low_stock_threshold_pct',
    type: 'number',
    labelKey: 'inventory.lowStockThresholdOverride',
    min: 1,
    max: 99,
    step: 1,
  },
];

export interface BulkEditSpoolsModalProps {
  isOpen: boolean;
  selectedCount: number;
  isPending: boolean;
  availableLocations: Array<{ id: number; name: string }>;
  /** Materials seen in the user's inventory — combined with the MATERIALS constant for suggestions. */
  availableMaterials: string[];
  availableSubtypes: string[];
  availableBrands: string[];
  availableCategories: string[];
  availableSlicerFilaments: string[];
  availableSlicerFilamentNames: string[];
  onClose: () => void;
  onApply: (
    patch: Partial<Omit<InventorySpool, 'id' | 'archived_at' | 'created_at' | 'updated_at' | 'k_profiles'>>,
  ) => void;
}

export interface Option {
  value: string;
  label: string;
}

export interface SearchableSelectProps {
  id: string;
  value: string;
  onChange: (next: string) => void;
  options: Option[];
  /** When true the user can also type a value not present in the option list. */
  allowCustom: boolean;
  placeholderKey?: string;
  disabled?: boolean;
}

export function combineUnique(...lists: string[][]): string[] {
  const set = new Set<string>();
  for (const list of lists)
    for (const v of list) {
      const trimmed = v?.trim();
      if (trimmed) set.add(trimmed);
    }
  return Array.from(set).sort((a, b) => a.localeCompare(b));
}
