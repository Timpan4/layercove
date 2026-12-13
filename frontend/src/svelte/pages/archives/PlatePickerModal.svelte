<script lang="ts">
  import { Layers, X } from '@lucide/svelte';
  import { t } from '../../i18n';
  import { auth } from '../../auth.svelte';
  import { currentMediaToken } from '../fleet/live.svelte';
  import Dialog from './Dialog.svelte';
  import type { PlateMetadata } from '../../../types/plates';
  import { withMediaToken } from '../../../api/client';
  import { formatDuration } from '../../../utils/date';

  interface PlatePickerModalProps {
    plates: PlateMetadata[];
    onSelect: (plateIndex: number) => void;
    onClose: () => void;
    intent?: 'preview' | 'slice';
    onSelectAll?: () => void;
  }
  let { plates, onSelect, onClose, intent = 'preview', onSelectAll }: PlatePickerModalProps = $props();
</script>

<Dialog label={$t('archives.platePicker.title')} {onClose}>
  <div
    class="w-full max-w-3xl max-h-[85vh] flex flex-col rounded-lg bg-bambu-dark-secondary border border-bambu-dark-tertiary/60"
  >
    <!-- Header -->
    <div
      class="flex-shrink-0 flex items-start justify-between gap-3 px-4 pt-4 pb-3 border-b border-bambu-dark-tertiary/40"
    >
      <div class="min-w-0">
        <h3 class="text-white font-medium">
          {intent === 'slice'
            ? $t('slice.platePickerTitle', { defaultValue: 'Select plates to slice' })
            : $t('archives.platePicker.title')}
        </h3>
        <p class="text-xs text-bambu-gray mt-1">
          {intent === 'slice'
            ? $t('slice.platePickerHint', {
                defaultValue: 'Choose one plate or all plates, then configure the slice.',
              })
            : $t('archives.platePicker.hint')}
        </p>
      </div>
      <button
        onclick={onClose}
        class="flex-shrink-0 text-bambu-gray hover:text-white transition-colors"
        aria-label={$t('common.close', 'Close')}
      >
        <X class="w-5 h-5" />
      </button>
    </div>
    <!-- Grid -->
    <div class="flex-1 overflow-y-auto p-4">
      {#if intent === 'slice' && onSelectAll}
        <button
          type="button"
          onclick={onSelectAll}
          class="w-full mb-2 p-2 rounded-lg border border-bambu-dark-tertiary bg-bambu-dark hover:border-bambu-gray text-sm text-white text-left"
        >
          {$t('slice.actionAll', { count: plates.length })}
        </button>
      {/if}
      <div class="grid grid-cols-1 sm:grid-cols-2 gap-2">
        {#each plates as plate (plate.index)}
          <button
            type="button"
            onclick={() => onSelect(plate.index)}
            class="flex items-center gap-2 p-2 rounded-lg border border-bambu-dark-tertiary bg-bambu-dark hover:border-bambu-gray transition-colors text-left"
          >
            {#if plate.has_thumbnail && plate.thumbnail_url != null}
              <img
                src={auth.authEnabled && !currentMediaToken()
                  ? undefined
                  : withMediaToken(plate.thumbnail_url)}
                alt={`Plate ${plate.index}`}
                class="w-12 h-12 rounded object-cover bg-bambu-dark-tertiary flex-shrink-0"
              />
            {:else}
              <div
                class="w-12 h-12 rounded bg-bambu-dark-tertiary flex items-center justify-center flex-shrink-0"
              >
                <Layers class="w-5 h-5 text-bambu-gray" />
              </div>
            {/if}
            <div class="min-w-0 flex-1">
              <p class="text-sm text-white font-medium truncate">
                {plate.name
                  ? `${$t('archives.platePicker.plateLabel', { index: plate.index })} — ${plate.name}`
                  : $t('archives.platePicker.plateLabel', { index: plate.index })}
              </p>
              <p class="text-xs text-bambu-gray truncate">
                {plate.objects.length > 0
                  ? plate.objects.slice(0, 3).join(', ') + (plate.objects.length > 3 ? '…' : '')
                  : plate.object_count != null && plate.object_count > 0
                    ? $t('archives.platePicker.objectCount', { count: plate.object_count })
                    : `${plate.filaments.length} filament${plate.filaments.length !== 1 ? 's' : ''}`}
                {plate.print_time_seconds != null ? ` • ${formatDuration(plate.print_time_seconds)}` : ''}
              </p>
            </div>
          </button>
        {/each}
      </div>
    </div>
  </div>
</Dialog>
