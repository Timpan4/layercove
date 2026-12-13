export type TFunction = (key: string, options?: Record<string, unknown>) => string;

export type ProfileTab = 'cloud' | 'orca_cloud' | 'local' | 'kprofiles' | 'catalog';

export type LoginStep = 'email' | 'code' | 'token';

export type PresetType = 'all' | 'filament' | 'printer' | 'process';
// Extract metadata from preset name or inherits field
export function extractMetadata(
  name: string,
  inherits?: string,
): {
  printer: string | null;
  nozzle: string | null;
  layerHeight: string | null;
  filamentType: string | null;
} {
  const searchIn = `${name} ${inherits || ''}`;

  // Extract printer (e.g., "X1C", "P1S", "A1", "H2D")
  const printerMatch = searchIn.match(
    /@?\s*(?:BBL\s+)?(?:Bambu\s+Lab\s+)?([XPAH][1-9][A-Z]?(?:\s*(?:Carbon|mini))?|H2D)/i,
  );
  const printer = printerMatch ? printerMatch[1].trim() : null;

  // Extract nozzle size (e.g., "0.4 nozzle", "0.6mm")
  const nozzleMatch = searchIn.match(/(\d+\.?\d*)\s*(?:mm\s*)?nozzle|nozzle\s*(\d+\.?\d*)/i);
  const nozzle = nozzleMatch ? (nozzleMatch[1] || nozzleMatch[2]) + 'mm' : null;

  // Extract layer height (e.g., "0.20mm", "0.08mm Extra Fine")
  const layerMatch = searchIn.match(/(\d+\.?\d*)mm\s*(?:Standard|Fine|Extra Fine|Draft|Quality)?/i);
  const layerHeight = layerMatch ? layerMatch[1] + 'mm' : null;

  // Extract filament type (e.g., "PLA", "PETG", "ABS", "TPU")
  const filamentMatch = searchIn.match(
    /\b(PLA|PETG|ABS|ASA|TPU|PC|PA|PVA|HIPS|PP|PET(?:-?CF)?|PA(?:-?CF)?|PLA(?:-?CF)?)\b/i,
  );
  const filamentType = filamentMatch ? filamentMatch[1].toUpperCase() : null;

  return { printer, nozzle, layerHeight, filamentType };
}
// Check if preset is user-created (editable)
export function isUserPreset(settingId: string): boolean {
  return /^(P[FPM]US|PF\d|PP\d)/.test(settingId);
}
// ============================================================================
// PRESET DETAIL MODAL
// ============================================================================

// Format JSON for display, converting escaped newlines to real newlines in string values
export function formatJsonForDisplay(obj: unknown, indent = 0): string {
  const spaces = '  '.repeat(indent);

  if (obj === null) return 'null';
  if (obj === undefined) return 'undefined';

  if (typeof obj === 'string') {
    // Convert escaped newlines to actual newlines for readability
    if (obj.includes('\\n') || obj.includes('\n')) {
      const formatted = obj.replace(/\\n/g, '\n').replace(/\\"/g, '"').replace(/\\t/g, '\t');
      // For multi-line strings, show them nicely indented
      const lines = formatted.split('\n');
      if (lines.length > 1) {
        return '"""\n' + lines.map((l) => spaces + '  ' + l).join('\n') + '\n' + spaces + '"""';
      }
    }
    return JSON.stringify(obj);
  }

  if (typeof obj === 'number' || typeof obj === 'boolean') {
    return String(obj);
  }

  if (Array.isArray(obj)) {
    if (obj.length === 0) return '[]';
    const items = obj.map((item) => spaces + '  ' + formatJsonForDisplay(item, indent + 1));
    return '[\n' + items.join(',\n') + '\n' + spaces + ']';
  }

  if (typeof obj === 'object') {
    const entries = Object.entries(obj);
    if (entries.length === 0) return '{}';
    const items = entries.map(
      ([key, val]) => spaces + '  ' + JSON.stringify(key) + ': ' + formatJsonForDisplay(val, indent + 1),
    );
    return '{\n' + items.join(',\n') + '\n' + spaces + '}';
  }

  return String(obj);
}
// ============================================================================
// TEMPLATES
// ============================================================================
export type EditorTab = 'common' | 'fields' | 'json';

export interface CustomTemplate {
  id: string;
  name: string;
  description: string;
  type: 'filament' | 'print' | 'printer';
  settings: Record<string, unknown>;
  showInModal?: boolean; // If true, show in add/edit preset modals
}
export function isSettings(value: unknown): value is Record<string, unknown> {
  return value !== null && typeof value === 'object' && !Array.isArray(value);
}

// A damaged browser entry must not make all other templates unusable.
export function loadCustomTemplates(): CustomTemplate[] {
  try {
    const stored = localStorage.getItem('bambusy_preset_templates');
    const parsed: unknown = stored ? JSON.parse(stored) : [];
    if (!Array.isArray(parsed)) return [];
    return parsed.filter(
      (value: unknown): value is CustomTemplate =>
        isSettings(value) &&
        typeof value.id === 'string' &&
        typeof value.name === 'string' &&
        typeof value.description === 'string' &&
        (value.type === 'filament' || value.type === 'print' || value.type === 'printer') &&
        isSettings(value.settings) &&
        (value.showInModal === undefined || typeof value.showInModal === 'boolean'),
    );
  } catch {
    return [];
  }
}
// Save custom templates to localStorage
export function saveCustomTemplates(templates: CustomTemplate[]) {
  localStorage.setItem('bambusy_preset_templates', JSON.stringify(templates));
}
// ============================================================================
// DIFF MODAL - Compare two presets or preset vs base
// ============================================================================
export type DiffEntry = {
  key: string;
  left: unknown;
  right: unknown;
  status: 'added' | 'removed' | 'changed' | 'same';
};
