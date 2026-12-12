<script lang="ts">
  import { dismissOutside } from './dialog';
  import { X } from '@lucide/svelte';
  import { type InventorySpool } from '../../../api/client';
  import SpoolIcon from './SpoolIcon.svelte';
  import { spoolColorString } from '../../../utils/colors';
  import { t as translations } from '../../i18n';

  interface LinkSpoolModalProps {
    isOpen: boolean;
    onClose: () => void;
    tagId: string;
    untaggedSpools: InventorySpool[];
    onLink: (spool: InventorySpool) => void;
  }
  let { isOpen, onClose, tagId, untaggedSpools, onLink }: LinkSpoolModalProps = $props();
  const t = $derived($translations);
  let selectedSpool = $state.raw<InventorySpool | null>(null);
  const handleClose = () => {
    selectedSpool = null;
    onClose();
  };
  // Handle escape key
  const handleKeyDown = (e: KeyboardEvent) => {
    if (e.key === 'Escape') {
      handleClose();
    }
  };
  $effect(() => {
    if (!isOpen) return;
    const previous = document.body.style.overflow;
    document.addEventListener('keydown', handleKeyDown);
    document.body.style.overflow = 'hidden';
    return () => {
      document.removeEventListener('keydown', handleKeyDown);
      document.body.style.overflow = previous;
    };
  });
  const handleConfirm = () => {
    if (selectedSpool) {
      onLink(selectedSpool);
      selectedSpool = null;
    }
  };
</script>

{#if isOpen}<div
    class="fixed inset-0 z-50 flex items-center justify-center bg-black/70 animate-fade-in"
    use:dismissOutside={handleClose}
  >
    <div class="bg-zinc-800 rounded-xl shadow-2xl w-full max-w-lg mx-4 animate-slide-up">
      <div class="flex items-center justify-between px-5 py-4 border-b border-zinc-700">
        <div>
          <h2 class="text-base font-semibold text-zinc-100">
            {t('spoolbuddy.dashboard.linkTagTitle', 'Link Tag to Spool')}
          </h2>
          <p class="text-sm text-zinc-500 font-mono">{tagId}</p>
        </div>
        <button
          aria-label={t('common.close')}
          onclick={handleClose}
          class="p-2 rounded-lg text-zinc-500 hover:text-zinc-300 hover:bg-zinc-700 transition-colors"
          ><X class="w-5 h-5" />
        </button>
      </div>

      <div class="px-5 py-4 space-y-3 max-h-[400px] overflow-y-auto">
        <p class="text-sm text-zinc-400">
          {t('spoolbuddy.dashboard.selectSpool', 'Select a spool to link this tag to:')}
        </p>
        {#if untaggedSpools.length === 0}<div class="text-center py-8 text-zinc-500">
            {t('spoolbuddy.dashboard.noUntagged', 'No spools without tags found')}
          </div>{:else}<div class="space-y-2">
            {#each untaggedSpools as spool (spool.id)}
              <button
                type="button"
                onclick={() => (selectedSpool = spool)}
                class={`w-full flex items-center gap-3 p-3 rounded-lg border-2 transition-all text-left ${
                  selectedSpool?.id === spool.id
                    ? 'border-green-500 bg-green-500/10'
                    : 'border-zinc-700 hover:border-green-500/50 hover:bg-zinc-700/50'
                }`}
              >
                <SpoolIcon color={spoolColorString(spool.rgba)} isEmpty={false} size={40} />
                <div class="flex-1 min-w-0">
                  <div class="flex items-center gap-2">
                    <div class="font-medium text-zinc-100 truncate">
                      {spool.color_name || 'Unknown color'}
                    </div>
                    <span class="text-[10px] font-mono text-zinc-500 shrink-0">#{spool.id}</span>
                  </div>
                  <div class="text-sm text-zinc-400 truncate">
                    {spool.brand} &bull; {spool.material}
                    {#if spool.subtype}{` ${spool.subtype}`}{/if}
                  </div>
                </div>
                <div class="text-sm font-mono text-zinc-500">
                  {Math.max(0, spool.label_weight - spool.weight_used)}g
                </div>
              </button>
            {/each}
          </div>{/if}
      </div>

      <div class="flex justify-end gap-2 px-5 py-4 border-t border-zinc-700">
        <button
          onclick={handleClose}
          class="px-4 py-2.5 rounded-lg text-sm font-medium bg-zinc-700 text-zinc-300 hover:bg-zinc-600 transition-colors min-h-[44px]"
        >
          {t('common.cancel', 'Cancel')}
        </button>
        <button
          onclick={handleConfirm}
          disabled={!selectedSpool}
          class="px-4 py-2.5 rounded-lg text-sm font-medium bg-green-600 text-white hover:bg-green-700 disabled:opacity-40 disabled:cursor-not-allowed transition-colors min-h-[44px]"
        >
          {t('spoolbuddy.dashboard.linkTag', 'Link Tag')}
        </button>
      </div>
    </div>
  </div>{/if}
