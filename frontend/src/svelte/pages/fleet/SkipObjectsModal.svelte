<script lang="ts">
  import { onDestroy } from 'svelte';
  import { backdrop, activate } from './dom';

  import { queryKeys } from '../../../api/queryKeys';
  import { X, Loader2, Monitor, AlertCircle, Box, Maximize2 } from '@lucide/svelte';
  import { api, withMediaToken } from '../../../api/client';
  import ConfirmModal from './ConfirmModal.svelte';
  import { type SkipObjectsModalProps } from './SkipObjectsModalData';
  import SkipObjectsIcon from './SkipObjectsIcon.svelte';
  import { createQuery, createMutation } from './queries.svelte';
  import { t } from '../../i18n';
  import { hasPermission } from '../../auth.svelte';
  import { showToast } from '../../toast.svelte';
  import { inlineStyles } from './dom';

  let { printerId, isOpen, onClose }: SkipObjectsModalProps = $props();
  let pendingSkip = $state.raw<{
    id: number;
    name: string;
    printerId: number;
    job: string;
  } | null>(null);
  let enlarged = $state.raw(false);
  const statusQuery = createQuery(() => ({
    queryKey: queryKeys.printerStatus(printerId),
    queryFn: () => api.getPrinterStatus(printerId),
    refetchInterval: 30000,
    enabled: isOpen,
  }));
  const { data: status } = $derived(statusQuery.current);
  const objectsDataQuery = createQuery(() => ({
    queryKey: ['printableObjects', printerId],
    queryFn: () => api.getPrintableObjects(printerId),
    enabled: isOpen,
    refetchInterval: isOpen ? 5000 : false,
  }));
  const { data: objectsData, refetch: refetchObjects } = $derived(objectsDataQuery.current);
  const job = $derived(JSON.stringify([
    status?.current_archive_id, status?.current_plate_id, status?.current_print,
    status?.subtask_name, status?.gcode_file,
  ]));
  const canConfirm = $derived(
    isOpen && pendingSkip !== null && pendingSkip.printerId === printerId &&
    pendingSkip.job === job && status?.connected === true && statusQuery.current.isSuccess &&
    (status.state === 'RUNNING' || status.state === 'PAUSE') && (status.layer_num ?? 0) > 1 &&
    hasPermission('printers:control') && objectsDataQuery.current.isSuccess &&
    objectsData?.objects.some((obj) => obj.id === pendingSkip?.id && obj.name === pendingSkip?.name && !obj.skipped)
  );
  $effect(() => {
    if (!isOpen) enlarged = false;
    if (pendingSkip && !canConfirm) pendingSkip = null;
  });
  onDestroy(() => { pendingSkip = null; });
  let validating = $state(false);
  async function confirmSkip() {
    const selection = pendingSkip;
    if (!selection || !canConfirm || validating || skipObjectsMutation.isPending) return;
    validating = true;
    try {
      const [latest, objects] = await Promise.all([statusQuery.current.refetch(), refetchObjects()]);
      if (latest.isError || objects.isError) {
        showToast($t('printers.toast.failedToSkipObjects'), 'error');
      } else if (pendingSkip === selection && canConfirm) {
        skipObjectsMutation.mutate([selection.id]);
      }
    } finally {
      validating = false;
    }
  }
  const skipObjectsMutation = createMutation({
    mutationFn: (objectIds: number[]) => api.skipObjects(printerId, objectIds),
    onSuccess: (data) => {
      showToast(data.message || $t('printers.skipObjects.objectsSkipped'));
      pendingSkip = null;
      refetchObjects();
    },
    onError: (error: Error) => showToast(error.message || $t('printers.toast.failedToSkipObjects'), 'error'),
  });
</script>

{#if !!isOpen}
  <div
    role="dialog"
    aria-modal="true"
    aria-label={$t('printers.skipObjects.title')}
    class="fixed inset-0 z-50 flex items-center justify-center"
    use:backdrop={onClose}
    onkeydown={(e) => {
      if (e.key === 'Escape') {
        if (enlarged) enlarged = false;
        else onClose();
      }
    }}
    tabindex={-1}
    {@attach (el) => {
      el.focus();
    }}
  >
    <div class="absolute pointer-events-none inset-0 bg-black/50 z-0"></div>

    <div
      class="relative z-10 bg-white dark:bg-bambu-dark border border-gray-200 dark:border-bambu-dark-tertiary rounded-xl shadow-2xl w-[560px] max-h-[85vh] flex flex-col overflow-hidden"
    >
      <div
        class="flex items-center justify-between px-4 py-3 border-b border-gray-200 dark:border-bambu-dark-tertiary bg-gray-50 dark:bg-bambu-dark"
      >
        <div class="flex items-center gap-2">
          <SkipObjectsIcon className="w-4 h-4 text-bambu-green" />
          <span class="text-sm font-medium text-gray-900 dark:text-white">
            {$t('printers.skipObjects.title')}
          </span>
        </div>
        <button
          onclick={onClose}
          class="p-1 text-gray-500 dark:text-bambu-gray hover:text-gray-900 dark:hover:text-white rounded transition-colors"
        >
          <X class="w-4 h-4" />
        </button>
      </div>

      {#if !objectsData && objectsDataQuery.current.isError}
        <div role="alert" class="py-12 text-center">
          {objectsDataQuery.current.error.message || $t('common.error')}
          <button type="button" class="ml-2 underline" onclick={() => refetchObjects()}>{$t('common.retry')}</button>
        </div>
      {:else if !objectsData}<div class="flex items-center justify-center py-12">
          <Loader2 class="w-5 h-5 animate-spin text-bambu-gray" />
        </div>{:else}{#if objectsData.objects.length === 0}<div class="text-center py-8 px-4 text-bambu-gray">
            <p class="text-sm">{$t('printers.noObjectsFound')}</p>
            <p class="text-xs mt-1 opacity-70">{$t('printers.objectsLoadedOnPrintStart')}</p>
          </div>{:else}<div class="flex flex-col overflow-hidden">
            <div
              class="flex items-center gap-3 px-4 py-2.5 bg-blue-50 dark:bg-blue-500/10 border-b border-gray-200 dark:border-bambu-dark-tertiary"
            >
              <div
                class="flex-shrink-0 w-8 h-8 rounded-lg bg-blue-100 dark:bg-blue-500/20 flex items-center justify-center"
              >
                <Monitor class="w-4 h-4 text-blue-500 dark:text-blue-400" />
              </div>
              <div class="flex-1 min-w-0">
                <p class="text-xs text-blue-600 dark:text-blue-300">
                  {$t('printers.skipObjects.matchIdsInfo')}
                </p>
                <p class="text-[10px] text-blue-500/70 dark:text-blue-300/60">
                  {$t('printers.skipObjects.printerShowsIds')}
                </p>
              </div>
              <div class="flex-shrink-0 text-xs text-gray-500 dark:text-bambu-gray">
                {objectsData.skipped_count}/{objectsData.total}
                {$t('printers.skipObjects.skipped')}
              </div>
            </div>

            {#if (status?.layer_num ?? 0) <= 1}<div
                class="flex items-center gap-2 px-4 py-2 bg-amber-50 dark:bg-amber-500/10 border-b border-gray-200 dark:border-bambu-dark-tertiary"
              >
                <AlertCircle class="w-4 h-4 text-amber-500 dark:text-amber-400 flex-shrink-0" />
                <p class="text-xs text-amber-600 dark:text-amber-400">
                  {$t('printers.skipObjects.waitForLayer', {
                    layer: status?.layer_num ?? 0,
                  })}
                </p>
              </div>{/if}

            <div class="flex flex-1 overflow-hidden">
              <div
                class="w-52 flex-shrink-0 p-4 border-r border-gray-200 dark:border-bambu-dark-tertiary bg-gray-50 dark:bg-bambu-dark-secondary overflow-y-auto"
              >
                <div
                  role="button"
                  tabindex="0"
                  onkeydown={activate}
                  class="relative cursor-pointer group"
                  onclick={() => (enlarged = true)}
                >
                  {#if status?.cover_url}<img
                      src={withMediaToken(`${status.cover_url}?view=top`)}
                      alt={$t('printers.printPreview')}
                      class="w-full aspect-square object-contain rounded-lg bg-gray-900 dark:bg-gray-900 border border-gray-300 dark:border-gray-600"
                    />{:else}<div
                      class="w-full aspect-square rounded-lg bg-gray-100 dark:bg-bambu-dark flex items-center justify-center"
                    >
                      <Box class="w-8 h-8 text-gray-300 dark:text-bambu-gray/30" />
                    </div>{/if}

                  <div
                    class="absolute top-2 right-2 p-1 bg-black/60 rounded opacity-0 group-hover:opacity-100 transition-opacity"
                  >
                    <Maximize2 class="w-3.5 h-3.5 text-white" />
                  </div>

                  {#if objectsData.objects.length > 0}<div class="absolute inset-0 pointer-events-none">
                      {#each objectsData.objects as obj, idx (obj.id)}
                        {@const { x, y } = (() => {
                          let x: number, y: number;
                          if (obj.x != null && obj.y != null && objectsData.bbox_all) {
                            const [xMin, yMin, xMax, yMax] = objectsData.bbox_all;
                            const bboxWidth = xMax - xMin;
                            const bboxHeight = yMax - yMin;
                            const padding = 8;
                            const contentArea = 100 - padding * 2;
                            x = padding + ((obj.x - xMin) / bboxWidth) * contentArea;
                            y = padding + ((yMax - obj.y) / bboxHeight) * contentArea;
                            x = Math.max(5, Math.min(95, x));
                            y = Math.max(5, Math.min(95, y));
                          } else if (obj.x != null && obj.y != null) {
                            const buildPlate = 256;
                            x = (obj.x / buildPlate) * 100;
                            y = 100 - (obj.y / buildPlate) * 100;
                            x = Math.max(5, Math.min(95, x));
                            y = Math.max(5, Math.min(95, y));
                          } else {
                            const cols = Math.ceil(Math.sqrt(objectsData.objects.length));
                            const row = Math.floor(idx / cols);
                            const col = idx % cols;
                            const rows = Math.ceil(objectsData.objects.length / cols);
                            x = 15 + col * (70 / cols) + 35 / cols;
                            y = 15 + row * (70 / rows) + 35 / rows;
                          }
                          return { x, y };
                        })()}
                        <div
                          class={`absolute flex items-center justify-center w-6 h-6 rounded-full text-[10px] font-bold shadow-lg ${obj.skipped ? 'bg-red-500 text-white line-through' : 'bg-bambu-green text-black'}`}
                          style={inlineStyles({
                            left: `${x}%`,
                            top: `${y}%`,
                            transform: 'translate(-50%, -50%)',
                          })}
                          title={obj.name}
                        >
                          {obj.id}
                        </div>
                      {/each}
                    </div>{/if}

                  <div
                    class="absolute bottom-2 right-2 px-2 py-1 bg-white/90 dark:bg-black/80 rounded text-[10px] text-gray-700 dark:text-white shadow-sm"
                  >
                    {$t('printers.skipObjects.activeCount', {
                      count: objectsData.objects.filter((o) => !o.skipped).length,
                    })}
                  </div>
                </div>
              </div>

              <div class="flex-1 min-w-0 overflow-y-auto">
                {#each objectsData.objects as obj (obj.id)}
                  <div
                    class={`
                      flex items-center gap-3 px-4 py-3 border-b border-gray-200 dark:border-bambu-dark-tertiary/50 last:border-0
                      ${obj.skipped ? 'bg-red-50 dark:bg-red-500/10' : 'hover:bg-gray-50 dark:hover:bg-bambu-dark/50'}
                    `}
                  >
                    <div
                      class={`
                      w-12 h-12 flex-shrink-0 rounded-lg flex flex-col items-center justify-center
                      ${obj.skipped ? 'bg-red-100 dark:bg-red-500/20 border border-red-300 dark:border-red-500/40' : 'bg-green-100 dark:bg-bambu-green/20 border border-green-300 dark:border-bambu-green/40'}
                    `}
                    >
                      <span
                        class={`text-lg font-mono font-bold ${obj.skipped ? 'text-red-500 dark:text-red-400' : 'text-green-600 dark:text-bambu-green'}`}
                      >
                        {obj.id}
                      </span>
                      <span
                        class={`text-[8px] uppercase tracking-wider ${obj.skipped ? 'text-red-700/70 dark:text-red-400/60' : 'text-green-500/60 dark:text-bambu-green/60'}`}
                      >
                        ID
                      </span>
                    </div>

                    <div class="flex-1 min-w-0">
                      <span
                        class={`block text-sm truncate ${obj.skipped ? 'text-red-500 dark:text-red-400 line-through' : 'text-gray-900 dark:text-white'}`}
                      >
                        {obj.name}
                      </span>
                      {#if obj.skipped}<span class="text-[10px] text-red-700/70 dark:text-red-400/60">
                          {$t('printers.willBeSkipped')}
                        </span>{/if}
                    </div>

                    {#if !obj.skipped}<button
                        onclick={() =>
                          (pendingSkip = {
                            printerId,
                            job,
                            id: obj.id,
                            name: obj.name,
                          })}
                        disabled={skipObjectsMutation.isPending ||
                          (status?.layer_num ?? 0) <= 1 ||
                          !hasPermission('printers:control')}
                        class={`px-4 py-2 text-xs font-medium rounded-lg transition-colors ${(status?.layer_num ?? 0) <= 1 || !hasPermission('printers:control') ? 'bg-gray-100 dark:bg-bambu-dark text-gray-400 dark:text-bambu-gray/50 cursor-not-allowed' : 'bg-red-100 dark:bg-red-500/20 text-red-600 dark:text-red-400 hover:bg-red-200 dark:hover:bg-red-500/30 border border-red-300 dark:border-red-500/30'}`}
                        title={!hasPermission('printers:control')
                          ? $t('printers.permission.noControl')
                          : (status?.layer_num ?? 0) <= 1
                            ? $t('printers.skipObjects.waitForLayer', {
                                layer: status?.layer_num ?? 0,
                              })
                            : $t('printers.skipObjects.skip')}
                      >
                        {$t('printers.skipObjects.skip')}
                      </button>{:else}<span
                        class="px-4 py-2 text-xs text-red-500 dark:text-red-400/70 bg-red-100 dark:bg-red-500/10 rounded-lg"
                      >
                        {$t('printers.skipObjects.skipped')}
                      </span>{/if}
                  </div>
                {/each}
              </div>
            </div>
          </div>{/if}{/if}
    </div>
  </div>
  {#if pendingSkip}<ConfirmModal
      variant="warning"
      title={$t('printers.skipObjects.confirmTitle')}
      message={$t('printers.skipObjects.confirmMessage', {
        name: pendingSkip.name,
      })}
      confirmText={$t('printers.skipObjects.skip')}
      isLoading={validating || skipObjectsMutation.isPending}
      onConfirm={confirmSkip}
      onCancel={() => (pendingSkip = null)}
    />{/if}

  {#if enlarged && objectsData}<div
      class="fixed inset-0 bg-black/90 flex items-center justify-center z-60"
      use:backdrop={() => (enlarged = false)}
    >
      <button
        onclick={() => (enlarged = false)}
        class="absolute top-4 right-4 p-2 text-white/70 hover:text-white transition-colors"
      >
        <X class="w-6 h-6" />
      </button>
      <div class="relative max-w-[600px] max-h-[80vh] aspect-square">
        {#if status?.cover_url}<img
            src={withMediaToken(`${status.cover_url}?view=top`)}
            alt={$t('printers.printPreview')}
            class="w-full h-full object-contain rounded-lg bg-gray-900"
          />{:else}<div class="w-full h-full rounded-lg bg-gray-800 flex items-center justify-center">
            <Box class="w-16 h-16 text-gray-500" />
          </div>{/if}

        {#if objectsData.objects.length > 0}<div class="absolute inset-0 pointer-events-none">
            {#each objectsData.objects as obj, idx (obj.id)}
              {@const { x, y } = (() => {
                let x: number, y: number;
                if (obj.x != null && obj.y != null && objectsData.bbox_all) {
                  const [xMin, yMin, xMax, yMax] = objectsData.bbox_all;
                  const bboxWidth = xMax - xMin;
                  const bboxHeight = yMax - yMin;
                  const padding = 8;
                  const contentArea = 100 - padding * 2;
                  x = padding + ((obj.x - xMin) / bboxWidth) * contentArea;
                  y = padding + ((yMax - obj.y) / bboxHeight) * contentArea;
                  x = Math.max(5, Math.min(95, x));
                  y = Math.max(5, Math.min(95, y));
                } else if (obj.x != null && obj.y != null) {
                  const buildPlate = 256;
                  x = (obj.x / buildPlate) * 100;
                  y = 100 - (obj.y / buildPlate) * 100;
                  x = Math.max(5, Math.min(95, x));
                  y = Math.max(5, Math.min(95, y));
                } else {
                  const cols = Math.ceil(Math.sqrt(objectsData.objects.length));
                  const row = Math.floor(idx / cols);
                  const col = idx % cols;
                  const rows = Math.ceil(objectsData.objects.length / cols);
                  x = 15 + col * (70 / cols) + 35 / cols;
                  y = 15 + row * (70 / rows) + 35 / rows;
                }
                return { x, y };
              })()}
              <div
                class={`absolute flex items-center justify-center w-6 h-6 rounded-full text-[10px] font-bold shadow-lg ${obj.skipped ? 'bg-red-500 text-white line-through' : 'bg-bambu-green text-black'}`}
                style={inlineStyles({
                  left: `${x}%`,
                  top: `${y}%`,
                  transform: 'translate(-50%, -50%)',
                })}
                title={obj.name}
              >
                {obj.id}
              </div>
            {/each}
          </div>{/if}

        <div
          class="absolute bottom-2 right-2 px-2 py-1 bg-white/90 dark:bg-black/80 rounded text-[10px] text-gray-700 dark:text-white shadow-sm"
        >
          {$t('printers.skipObjects.activeCount', {
            count: objectsData.objects.filter((o) => !o.skipped).length,
          })}
        </div>
      </div>
    </div>{/if}
{/if}
