import type { PrintQueueItem } from '../../../api/client';
import { auth } from '../../auth.svelte';

export function canModify(resource: 'queue', action: 'update' | 'delete', createdById?: number | null) {
  return auth.authorization.resourceAction(resource, action, createdById).allowed;
}

export function formatWeight(g: number, useKg = false): string {
  if (useKg && g >= 1000) return `${(g / 1000).toFixed(1)}kg`;
  return `${Math.round(g)}g`;
}

export function isActivePrinterState(state?: string | null): boolean {
  return ['running', 'printing', 'pause', 'paused'].includes(state?.toLowerCase() ?? '');
}

export type QueueRow =
  | { kind: 'item'; item: PrintQueueItem }
  | { kind: 'batch'; batchId: number; batchName: string; items: PrintQueueItem[] };

export function groupRows(items: PrintQueueItem[], defaultName: string, limit = items.length) {
  const batches = new Map<number, PrintQueueItem[]>();
  const rows: QueueRow[] = [];
  for (const [index, item] of items.entries()) {
    if (item.batch_id == null) {
      if (index < limit) rows.push({ kind: 'item', item });
      continue;
    }
    const siblings = batches.get(item.batch_id);
    if (siblings) siblings.push(item);
    else if (index < limit) {
      const members = [item];
      batches.set(item.batch_id, members);
      rows.push({
        kind: 'batch',
        batchId: item.batch_id,
        batchName: item.batch_name || defaultName,
        items: members,
      });
    }
  }
  return rows;
}
