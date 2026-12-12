import { api } from '../../../api/client';
import { getColorName } from '../../../utils/colors';
import { resource } from './resource.svelte';
import type { FilamentReqsData } from './types';

export function filamentLabels(source: () => FilamentReqsData | undefined) {
  const labels = resource(() => source()?.filaments ?? null, async slots => {
    // All label lookups are optional. The raw type and closest color remain
    // usable for offline printers and when cloud profiles are unavailable.
    const [factory, custom] = await Promise.allSettled([api.getBuiltinFilaments(), api.getFilamentIdMap()]);
    const names = new Map<string, string>();
    if (factory.status === 'fulfilled') {
      for (const item of factory.value) if (item.filament_id) names.set(item.filament_id, item.name);
    }
    if (custom.status === 'fulfilled') {
      for (const [id, name] of Object.entries(custom.value)) if (name) names.set(id, name);
    }
    return Promise.all(slots.map(async slot => {
      const resolvedName = names.get(slot.tray_info_idx ?? '') || slot.type;
      const parts = resolvedName.trim().split(/\s+/);
      const material = parts.length > 1 ? parts.slice(1).join(' ') : resolvedName.trim();
      const color = slot.color ? await api.getColorByMaterial(slot.color, material).catch(() => null) : null;
      return { resolvedName, colorLabel: color?.color_name || getColorName(slot.color) };
    }));
  });
  return (index: number) => labels.data?.[index];
}
