<script lang="ts">
  import { dismissOutside } from './dialog';
  import { type InventorySpool } from '../../../api/client';
  import InventorySpoolInfoCard from './InventorySpoolInfoCard.svelte';
  import { type SlotInfo, assignmentLabel } from './SpoolBuddyInventoryPageTypes';

  let {
    spool,
    assignment,
    sbState,
    onSyncWeight,
    onAssignToAms,
    onUnassignFromAms,
    onClose,
  }: {
    spool: InventorySpool;
    assignment?: SlotInfo;
    sbState: import('./kiosk.svelte').SpoolBuddyState;
    onSyncWeight: () => void;
    onAssignToAms: () => void;
    onUnassignFromAms?: () => void;
    onClose: () => void;
  } = $props();
  const useLiveScaleWeight = $derived(sbState.deviceOnline && sbState.weight !== null);
  const modalScaleWeight = $derived(useLiveScaleWeight ? Math.round(sbState.weight as number) : null);
  const persistedGrossWeight = $derived(
    spool.last_scale_weight != null ? Math.round(spool.last_scale_weight) : null,
  );
</script>

<div class="fixed inset-0 z-50 bg-black/70 flex items-center justify-center p-4" use:dismissOutside={onClose}>
  <div
    class="w-full max-w-md bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-2xl p-4 overflow-y-auto max-h-[90vh]"
  >
    <div class="space-y-3">
      {#if assignment}<div class="flex items-center justify-center gap-2">
          <span class="px-2.5 py-1 rounded-md text-xs font-bold bg-bambu-green/20 text-bambu-green">
            {assignmentLabel(assignment)}
          </span>
          {#if assignment.printer_name}<span class="text-xs text-zinc-400">{assignment.printer_name}</span
            >{/if}
        </div>{/if}
      <div class="flex justify-center">
        <InventorySpoolInfoCard
          {spool}
          liveScaleWeight={modalScaleWeight}
          {persistedGrossWeight}
          {onSyncWeight}
          {onAssignToAms}
          isAssigned={!!assignment}
          {onUnassignFromAms}
          {onClose}
          className="max-w-md"
        />
      </div>
    </div>
  </div>
</div>
