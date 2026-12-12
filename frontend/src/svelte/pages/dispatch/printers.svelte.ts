import { SvelteMap, SvelteSet } from 'svelte/reactivity';
import { untrack } from 'svelte';
import { api, type Printer, type PrinterStatus } from '../../../api/client';
import { showToast } from '../../toast.svelte';

export function printerData(printers: () => Printer[], selected: () => number[]) {
  const statuses = new SvelteMap<number, PrinterStatus | undefined>();
  const inventory = new SvelteMap<number, Map<number, number> | undefined>();
  const refreshing = new SvelteSet<number>();
  const loadingStatus = new Set<number>();
  const loadingInventory = new Set<number>();

  async function loadStatus(id: number, refresh = false) {
    if (loadingStatus.has(id)) return;
    loadingStatus.add(id);
    try {
      if (refresh) {
        refreshing.add(id);
        await api.refreshPrinterStatus(id);
        // Give the printer a chance to publish the requested MQTT snapshot.
        await new Promise(resolve => setTimeout(resolve, 500));
      }
      statuses.set(id, await api.getPrinterStatus(id));
    } catch (error) {
      // Status may be missing while offline. The server still checks material.
      if (!statuses.has(id)) statuses.set(id, undefined);
      if (refresh) showToast(error instanceof Error ? error.message : String(error), 'error');
    } finally {
      loadingStatus.delete(id);
      refreshing.delete(id);
    }
  }

  async function loadInventory(id: number) {
    if (loadingInventory.has(id)) return;
    loadingInventory.add(id);
    try {
      const result = await api.getInventoryRemain(id);
      inventory.set(id, new Map(Object.entries(result.inventory_remain_g).map(([tray, grams]) => [Number(tray), grams])));
    } catch {
      // Printers without inventory use their own reported remaining percentage.
      inventory.set(id, undefined);
    } finally {
      loadingInventory.delete(id);
    }
  }

  $effect(() => {
    const visible = printers();
    const ids = selected();
    untrack(() => {
      for (const printer of visible) if (!statuses.has(printer.id)) void loadStatus(printer.id);
      for (const id of ids) {
        if (!statuses.has(id)) void loadStatus(id);
        if (!inventory.has(id)) void loadInventory(id);
      }
    });
  });
  return { statuses, inventory, refreshing, refresh: (id: number) => loadStatus(id, true) };
}

export type PrinterData = ReturnType<typeof printerData>;
