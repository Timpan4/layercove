import { preferences } from '../utils/browserStorage';
import type { Permission } from '../api/client';
import {
  isExternalSidebarItemId,
  saveHiddenSidebarSystemItemIds,
  saveSidebarOrder,
} from '../utils/sidebarLayout';
import { defaultNavItems } from './pages/settings/navigation';

export const defaultOrder = defaultNavItems.map((item) => item.id);
export const navPermissions = new Map<string, Permission[]>([
  ['archives', ['archives:read', 'archives:read_own', 'archives:read_all']],
  ['queue', ['queue:read', 'queue:read_own', 'queue:read_all']],
  ['files', ['library:read', 'library:read_own', 'library:read_all']],
  ['stats', ['stats:read']],
  ['profiles', ['kprofiles:read']],
  ['maintenance', ['maintenance:read']],
  ['projects', ['projects:read']],
  ['inventory', ['inventory:read']],
  ['makerworld', ['makerworld:view']],
  ['notifications', ['notifications:user_email']],
  ['settings', ['settings:read']],
]);

export function applyDefaults(raw: string, userId?: number) {
  const key = userId === undefined ? 'sidebarDefaultApplied' : 'sidebarDefaultApplied_' + userId;
  if (preferences.getItem(key)) return;
  let data: unknown;
  try {
    data = JSON.parse(raw);
  } catch {
    return;
  }
  if (!data || typeof data !== 'object') return;
  const order: unknown = Array.isArray(data) ? data : 'order' in data ? data.order : null;
  if (!Array.isArray(order)) return;
  const ids = order.filter(
    (id): id is string =>
      typeof id === 'string' && (defaultOrder.includes(id) || isExternalSidebarItemId(id)),
  );
  if (!ids.length) return;
  const hidden = 'hiddenSystemItemIds' in data ? data.hiddenSystemItemIds : [];
  saveSidebarOrder(ids);
  if (Array.isArray(hidden)) {
    saveHiddenSidebarSystemItemIds(
      hidden.filter(
        (id): id is string => typeof id === 'string' && id !== 'settings' && defaultOrder.includes(id),
      ),
    );
  }
  preferences.setItem(key, '1');
}
