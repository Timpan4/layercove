<script lang="ts">
  import { Loader2, ChevronDown, ArrowRightLeft } from '@lucide/svelte';
  import { api, multiVirtualPrinterApi } from '../../../api/client';
  import Card from './Card.svelte';
  import CardContent from './CardContent.svelte';
  import Button from '../../Button.svelte';
  import { t } from '../../i18n';
  import { showToast } from '../../toast.svelte';
  import { queryClient, createQuery, createMutation as mutation } from '../inventory/query.svelte';

  type Mode = 'archive' | 'review' | 'queue' | 'proxy';

  const MODE_LABELS: Record<string, string> = {
    archive: 'archive',
    review: 'review',
    queue: 'queue',
    proxy: 'proxy',
  };

  interface VirtualPrinterAddDialogProps {
    onClose: () => void;
  }

  let { onClose }: VirtualPrinterAddDialogProps = $props();

  let name = $state('');

  let mode = $state.raw<Mode>('archive');

  let targetPrinterId = $state.raw<number | null>(null);

  const printersRequest = createQuery(() => ({
    queryKey: ['printers'],
    queryFn: api.getPrinters,
  }));
  const { data: printers } = $derived(printersRequest.current);

  const createMutation = mutation({
    mutationFn: () =>
      multiVirtualPrinterApi.create({
        name: name.trim() || 'Bambuddy',
        mode,
        target_printer_id: mode === 'proxy' ? (targetPrinterId ?? undefined) : undefined,
      }),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['virtual-printers'] });
      showToast($t('virtualPrinter.toast.created'));
      onClose();
    },
    onError: (error: Error) => {
      showToast(error.message || $t('virtualPrinter.toast.failedToCreate'), 'error');
    },
  });
  function focusName(field: HTMLInputElement) {
    field.focus();
  }
</script>

<div
  role="presentation"
  class="fixed inset-0 bg-black/50 flex items-center justify-center z-50 p-4"
  onclick={onClose}
>
  <Card className="w-full max-w-md" onclick={(e: MouseEvent) => e.stopPropagation()}>
    <CardContent className="p-6 space-y-4">
      <h3 class="text-lg font-semibold text-white">{$t('virtualPrinter.addDialog.title')}</h3>

      <!-- Name -->
      <div>
        <label for="virtual-printer-name" class="text-sm text-white font-medium block mb-1">
          {$t('virtualPrinter.addDialog.name')}
        </label>
        <input
          id="virtual-printer-name"
          type="text"
          value={name}
          oninput={(e) => (name = e.currentTarget.value)}
          placeholder="Bambuddy"
          class="w-full bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-md px-3 py-2 text-white text-sm placeholder-bambu-gray"
          use:focusName
        />
      </div>

      <!-- Mode -->
      <div>
        <span class="text-sm text-white font-medium block mb-1">{$t('virtualPrinter.mode.title')}</span>
        <div class="grid grid-cols-2 gap-2">
          {#each ['archive', 'review', 'queue', 'proxy'] as const as m (m)}
            <button
              onclick={() => (mode = m)}
              class={`p-2 rounded-lg border text-left transition-colors ${
                mode === m
                  ? m === 'proxy'
                    ? 'border-blue-500 bg-blue-500/10'
                    : 'border-bambu-green bg-bambu-green/10'
                  : 'border-bambu-dark-tertiary hover:border-bambu-gray'
              }`}
            >
              <div class="flex items-center gap-1.5 text-white text-xs font-medium">
                {#if m === 'proxy'}<ArrowRightLeft class="w-3 h-3" />{/if}
                {$t(`virtualPrinter.mode.${MODE_LABELS[m]}`)}
              </div>
              <div class="text-[10px] text-bambu-gray">
                {$t(`virtualPrinter.mode.${MODE_LABELS[m]}Desc`)}
              </div>
            </button>
          {/each}
        </div>
      </div>

      <!-- Target Printer - only for proxy mode -->
      {#if mode === 'proxy'}<div>
          <label for="settings-title" class="text-sm text-white font-medium block mb-1">
            {$t('virtualPrinter.targetPrinter.title')}
          </label>
          <div class="relative">
            <select
              id="settings-title"
              value={targetPrinterId ?? ''}
              onchange={(e) => {
                const id = parseInt(e.currentTarget.value, 10);
                targetPrinterId = isNaN(id) ? null : id;
              }}
              class="w-full bg-bambu-dark-secondary border border-bambu-dark-tertiary rounded-md px-3 py-2 text-white text-sm appearance-none cursor-pointer pr-10"
            >
              <option value="">{$t('virtualPrinter.targetPrinter.placeholder')}</option>
              {#each printers ?? [] as p (p.id)}
                <option value={p.id}>{p.name} ({p.ip_address})</option>
              {/each}
            </select>
            <ChevronDown
              class="absolute right-3 top-1/2 -translate-y-1/2 w-4 h-4 text-bambu-gray pointer-events-none"
            />
          </div>
        </div>{/if}

      <p class="text-xs text-bambu-gray">
        {$t('virtualPrinter.addDialog.hint')}
      </p>

      <!-- Actions -->
      <div class="flex gap-3 pt-2">
        <Button variant="secondary" onclick={onClose} class="flex-1" disabled={createMutation.isPending}>
          {$t('common.cancel')}
        </Button>
        <Button
          variant="primary"
          onclick={() => createMutation.mutate()}
          class="flex-1"
          disabled={createMutation.isPending}
        >
          {#if createMutation.isPending}<Loader2 class="w-4 h-4 animate-spin" />{:else}{$t(
              'virtualPrinter.addDialog.create',
            )}{/if}
        </Button>
      </div>
    </CardContent>
  </Card>
</div>
