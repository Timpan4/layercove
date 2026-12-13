<script lang="ts">
  import { dismissOutside } from './dialog';
  import { X, Loader2, Search, Link } from '@lucide/svelte';
  import { api, type UnlinkedSpool } from '../../../api/client';
  import Button from '../../Button.svelte';
  import { createQuery, createMutation, queryClient } from './query.svelte';
  import { showToast } from '../../toast.svelte';
  import { styles } from './styles';
  import { t as translations } from '../../i18n';

  interface LinkSpoolModalProps {
    isOpen: boolean;
    onClose: () => void;
    tagUid: string;
    trayUuid: string;
    printerId: number;
    amsId: number;
    trayId: number;
  }
  let { isOpen, onClose, tagUid, trayUuid, printerId, amsId, trayId }: LinkSpoolModalProps = $props();
  const t = $derived($translations);
  let search = $state.raw('');
  const spoolTag = $derived(trayUuid || tagUid);
  const spoolsQuery = createQuery(() => ({
    queryKey: ['unlinked-spools'],
    queryFn: api.getUnlinkedSpools,
    enabled: isOpen,
  }));
  const { data: spools, isLoading } = $derived(spoolsQuery.current);
  // Filter Spoolman unlinked spools matching search
  const filteredSpools = $derived.by(() => {
    if (!spools) return [];
    return spools.filter((s: UnlinkedSpool) => {
      if (!search) return true;
      const q = search.toLowerCase();
      return (
        (s.filament_name && s.filament_name.toLowerCase().includes(q)) ||
        (s.filament_vendor && s.filament_vendor.toLowerCase().includes(q)) ||
        (s.filament_material && s.filament_material.toLowerCase().includes(q)) ||
        String(s.id).includes(q)
      );
    });
  });
  const linkMutation = createMutation({
    mutationFn: (spoolId: number) =>
      api.linkSpool(spoolId, {
        spoolTag: spoolTag!,
        printerId,
        amsId,
        trayId,
      }),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['unlinked-spools'] });
      queryClient.invalidateQueries({ queryKey: ['linked-spools'] });
      queryClient.invalidateQueries({ queryKey: ['spoolman-slot-assignments'] });
      showToast(t('spoolman.linkSuccess'), 'success');
      onClose();
    },
    onError: (err: Error) => {
      showToast(err.message || t('spoolman.linkFailed'), 'error');
    },
  });
</script>

{#if isOpen}<div class="fixed inset-0 z-50 flex items-center justify-center">
    <div class="absolute inset-0 bg-black/60 backdrop-blur-sm" use:dismissOutside={onClose}></div>
    <div
      class="relative bg-bambu-dark-secondary rounded-xl shadow-xl w-full max-w-md mx-4 max-h-[80vh] flex flex-col border border-bambu-dark-tertiary"
    >
      <div class="flex items-center justify-between p-4 border-b border-white/10">
        <div>
          <h3 class="text-lg font-semibold text-white flex items-center gap-2">
            <Link class="w-5 h-5 text-bambu-green" />
            {t('spoolman.selectSpool')}
          </h3>
          <p class="text-xs text-bambu-gray mt-1">
            AMS {amsId} T{trayId} &middot; Printer #{printerId}
          </p>
        </div>
        <button
          aria-label={t('common.close')}
          onclick={onClose}
          class="p-1 text-bambu-gray hover:text-white rounded transition-colors"
          ><X class="w-5 h-5" />
        </button>
      </div>

      <div class="p-4 border-b border-white/10">
        <div class="relative">
          <Search class="absolute left-3 top-1/2 -translate-y-1/2 w-4 h-4 text-bambu-gray" />
          <input
            type="text"
            value={search}
            oninput={(e) => (search = e.currentTarget.value)}
            placeholder={t('inventory.searchSpools')}
            class="w-full pl-9 pr-3 py-2 bg-bambu-dark rounded-lg border border-white/10 text-white text-sm placeholder:text-bambu-gray focus:outline-none focus:border-bambu-green"
          />
        </div>
        {#if trayUuid || tagUid}<p
            class="text-xs text-bambu-gray mt-2 font-mono truncate"
            title={trayUuid || tagUid}
          >
            Tag: {trayUuid || tagUid}
          </p>{/if}
      </div>

      <div class="flex-1 overflow-y-auto p-2 min-h-0">
        {#if isLoading}<div class="flex justify-center py-8">
            <Loader2 class="w-6 h-6 animate-spin text-bambu-green" />
          </div>{:else if filteredSpools.length === 0}<p class="text-center text-bambu-gray py-8 text-sm">
            {t('inventory.noSpoolsMatch')}
          </p>{:else}{#each filteredSpools as spool (spool.id)}
            <button
              onclick={() => linkMutation.mutate(spool.id)}
              disabled={linkMutation.isPending || !spoolTag}
              class="w-full flex items-center gap-3 p-3 rounded-lg hover:bg-white/5 transition-colors text-left"
            >
              <span
                class="w-6 h-6 rounded-full border border-black/20 flex-shrink-0"
                use:styles={{
                  backgroundColor: spool.filament_color_hex ? `#${spool.filament_color_hex}` : '#808080',
                }}
              ></span>
              <div class="flex-1 min-w-0">
                <div class="text-sm text-white font-medium truncate">
                  {spool.filament_name || t('spoolman.spoolId')}
                </div>
                <div class="text-xs text-bambu-gray truncate">
                  {spool.filament_vendor ? `${spool.filament_vendor} · ` : ''}
                  {spool.filament_material || 'Unknown'} &middot; #{spool.id}
                </div>
              </div>
              <span class="text-xs text-bambu-gray">
                {spool.remaining_weight != null ? `${Math.round(spool.remaining_weight)}g` : '—'}
              </span>
            </button>
          {/each}{/if}
      </div>

      <div class="p-4 border-t border-white/10 flex justify-end">
        <Button variant="ghost" onclick={onClose}>
          {t('inventory.cancel') || 'Cancel'}
        </Button>
      </div>
    </div>
  </div>{/if}
