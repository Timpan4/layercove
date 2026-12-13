<script lang="ts">
  import { onMount } from 'svelte';
  import { api, type Printer } from '../api/client';
  import { getAmsLabel } from '../utils/amsHelpers';
  import { getSwatchStyle } from '../utils/colors';
  import { queryClient } from './pages/fleet/queries.svelte';
  import { t } from './i18n';
  import { theme } from './theme.svelte';
  import { showToast } from './toast.svelte';
  import Button from './Button.svelte';
  import Modal from './Modal.svelte';

  interface Slot {
    printer_id: number;
    ams_id: number;
    tray_id: number;
    tray_count?: number;
    tray_type: string;
    tray_color?: string;
    tray_sub_brands?: string;
  }
  let slots = $state<Slot[]>([]);
  let saving = $state(false);
  const current = $derived(slots[0]);

  onMount(() => {
    function unknown(event: Event) {
      if (!(event instanceof CustomEvent)) return;
      const slot: Slot = event.detail;
      if (
        !slot?.tray_type ||
        slots.some(
          (item) =>
            item.printer_id === slot.printer_id &&
            item.ams_id === slot.ams_id &&
            item.tray_id === slot.tray_id,
        )
      )
        return;
      slots.push(slot);
    }
    window.addEventListener('unknown-tag', unknown);
    return () => window.removeEventListener('unknown-tag', unknown);
  });

  function close() {
    if (!saving) slots.shift();
  }

  async function add() {
    if (!current || saving) return;
    const { printer_id, ams_id, tray_id } = current;
    saving = true;
    try {
      const create = theme.settings?.spoolman_enabled
        ? api.createSpoolmanSpoolFromSlot
        : api.createSpoolFromSlot;
      await create({ printer_id, ams_id, tray_id });
      slots.shift();
      showToast($t('inventory.addToInventorySuccess'));
      for (const key of [
        'inventory-spools',
        'spool-assignments',
        'spoolman-inventory-spools',
        'spoolman-slot-assignments',
        'linked-spools',
      ]) {
        void queryClient.invalidateQueries({ queryKey: [key] });
      }
    } catch (error) {
      showToast(error instanceof Error ? error.message : $t('inventory.addToInventoryFailed'), 'error');
    } finally {
      saving = false;
    }
  }
</script>

{#if current}
  {@const printer = queryClient
    .getQueryData<Printer[]>(['printers'])
    ?.find((item) => item.id === current.printer_id)}
  {@const location = [
    printer?.name ?? 'Printer ' + current.printer_id,
    getAmsLabel(current.ams_id, current.tray_count ?? 4),
    $t('inventory.unknownSpoolSlot', 'Slot') + ' ' + (current.tray_id + 1),
  ].join(' • ')}
  <Modal label={$t('inventory.unknownSpoolTitle')} {close}>
    <div class="p-6 space-y-4">
      <h2 class="text-lg font-semibold text-white">{$t('inventory.unknownSpoolTitle')}</h2>
      <p>{$t('inventory.unknownSpoolMessage', { location })}</p>
      <div
        class="flex items-center gap-3 p-3 rounded-lg bg-bambu-dark-secondary border border-bambu-dark-tertiary"
      >
        {#if current.tray_color}
          {@const swatch = getSwatchStyle(current.tray_color)}
          <div
            class="w-8 h-8 rounded-full border border-black/20 flex-shrink-0"
            style:background-color={swatch.backgroundColor}
            style:background-image={swatch.backgroundImage}
            style:background-size={swatch.backgroundSize}
          ></div>
        {/if}
        <div class="min-w-0 flex-1">
          <p class="text-white text-sm font-medium truncate">
            {current.tray_sub_brands ?? ''}
            {current.tray_type}
          </p>
          {#if current.tray_color}<p class="text-xs text-bambu-gray font-mono uppercase">
              #{current.tray_color.replace(/^#/, '').slice(0, 6)}
            </p>{/if}
        </div>
      </div>
      <div class="flex justify-end gap-3">
        <Button variant="secondary" onclick={close}>{$t('common.cancel')}</Button>
        <Button disabled={saving} onclick={add}>
          {$t(saving ? 'inventory.addToInventoryPending' : 'inventory.addToInventory')}
        </Button>
      </div>
    </div>
  </Modal>
{/if}
