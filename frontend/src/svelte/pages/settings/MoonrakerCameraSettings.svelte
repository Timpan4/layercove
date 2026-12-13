<script lang="ts">
  import { History, Loader2, RefreshCw, RotateCw, Trash2, Undo2 } from '@lucide/svelte';
  import { api, type Printer, type PrinterCamera, type PrinterCameraUpdate } from '../../../api/client';
  import { t } from '../../i18n';
  import { auth, hasPermission } from '../../auth.svelte';
  import { queryClient, createQuery, createMutation as mutation } from '../inventory/query.svelte';

  interface Props {
    printer: Printer;
  }

  let { printer }: Props = $props();

  const authEnabled = $derived(auth.authEnabled);

  const canUpdate = $derived(!authEnabled || hasPermission('printers:update'));

  let error = $state.raw<string | null>(null);

  let manualEdits = $state.raw<Record<number, PrinterCameraUpdate>>({});

  const queryKey = $derived(['printerCameras', printer.id, canUpdate ? 'history' : 'active']);

  const camerasRequest = createQuery(() => ({
    queryKey,
    queryFn: () => api.listPrinterCameras(printer.id, canUpdate),
  }));
  const { data: cameras = [], isLoading } = $derived(camerasRequest.current);

  const refresh = mutation({
    mutationFn: () => api.syncPrinterCameras(printer.id),
    onSuccess: () => {
      error = null;
      void queryClient.invalidateQueries({ queryKey: ['printerCameras', printer.id] });
    },
    onError: (cause: Error) => (error = cause.message),
  });

  const update = mutation({
    mutationFn: ({ camera, patch }: { camera: PrinterCamera; patch: PrinterCameraUpdate }) =>
      api.updatePrinterCamera(printer.id, camera.id, patch),
    onSuccess: (_, { camera, patch }) => {
      error = null;
      const remaining = { ...manualEdits[camera.id] };
      for (const key of Object.keys(patch) as (keyof PrinterCameraUpdate)[]) {
        if (remaining[key] === patch[key]) delete remaining[key];
      }
      manualEdits = { ...manualEdits, [camera.id]: remaining };
      void queryClient.invalidateQueries({ queryKey: ['printerCameras', printer.id] });
    },
    onError: (cause: Error) => (error = cause.message),
  });

  const restore = mutation({
    mutationFn: (camera: PrinterCamera) => api.restorePrinterCameraAsManual(printer.id, camera.id),
    onSuccess: () => {
      error = null;
      void queryClient.invalidateQueries({ queryKey: ['printerCameras', printer.id] });
    },
    onError: (cause: Error) => (error = cause.message),
  });

  const remove = mutation({
    mutationFn: (camera: PrinterCamera) => api.deletePrinterCamera(printer.id, camera.id),
    onSuccess: () => {
      error = null;
      void queryClient.invalidateQueries({ queryKey: ['printerCameras', printer.id] });
    },
    onError: (cause: Error) => (error = cause.message),
  });

  const active = $derived(cameras.filter((camera) => !camera.history));

  const history = $derived(cameras.filter((camera) => camera.history));
</script>

{#snippet cameraRow(camera: PrinterCamera)}
  {@const compatible = camera.supported_live || camera.snapshot_available}
  <div class="space-y-2 rounded border border-bambu-dark-tertiary p-2">
    <div class="flex items-start justify-between gap-2">
      <div class="min-w-0">
        <div class="truncate text-sm font-medium text-white">{camera.name}</div>
        <div class="text-[11px] text-bambu-gray">
          {[camera.source, camera.service, camera.location].filter(Boolean).join(' · ')}
        </div>
      </div>
      <span
        class={`rounded px-1.5 py-0.5 text-[10px] ${compatible ? 'bg-bambu-green/20 text-bambu-green' : 'bg-amber-500/20 text-amber-400'}`}
      >
        {compatible ? camera.camera_type : $t('camera.moonraker.unsupported')}
      </span>
    </div>
    <div class="flex flex-wrap items-center gap-3 text-xs text-bambu-gray">
      <label class="flex items-center gap-1">
        <input
          type="radio"
          name={`primary-camera-${printer.id}`}
          checked={camera.is_primary}
          disabled={!canUpdate || !compatible || !camera.available}
          onchange={() => update.mutate({ camera, patch: { is_primary: true } })}
        />
        {$t('camera.moonraker.primary')}
      </label>
      <label class="flex items-center gap-1">
        <input
          type="checkbox"
          checked={camera.enabled}
          disabled={!canUpdate}
          onchange={(event) => update.mutate({ camera, patch: { enabled: event.currentTarget.checked } })}
        />
        {$t('common.enabled')}
      </label>
      <label class="flex items-center gap-1">
        <RotateCw class="h-3 w-3" />
        <select
          value={camera.rotation}
          disabled={!canUpdate}
          onchange={(event) =>
            update.mutate({
              camera,
              patch: { rotation: Number(event.currentTarget.value) as 0 | 90 | 180 | 270 },
            })}
          class="rounded bg-bambu-dark-secondary px-1 py-0.5 text-white"
        >
          {#each [0, 90, 180, 270] as rotation (rotation)}
            <option value={rotation}>{rotation}°</option>
          {/each}
        </select>
      </label>
      {#if !camera.available}<span class="text-amber-400">{$t('camera.unavailable')}</span>{/if}
      {#if !camera.source_enabled}<span class="text-amber-400">
          {$t('camera.moonraker.disabledInMoonraker')}
        </span>{/if}
    </div>
    {#if canUpdate && camera.source === 'manual'}<details class="text-xs text-bambu-gray">
        <summary class="cursor-pointer">{$t('camera.moonraker.editManual')}</summary>
        <div class="mt-2 space-y-2">
          <input
            aria-label={$t('common.name')}
            placeholder={camera.name}
            value={manualEdits[camera.id]?.name ?? ''}
            oninput={(event) =>
              (manualEdits = {
                ...manualEdits,
                [camera.id]: { ...manualEdits[camera.id], name: event.currentTarget.value },
              })}
            class="w-full rounded bg-bambu-dark-secondary px-2 py-1 text-white"
          />
          <input
            aria-label={$t('camera.moonraker.streamUrl')}
            placeholder={$t('camera.moonraker.newStreamOrSnapshotUrl')}
            value={manualEdits[camera.id]?.stream_url ?? ''}
            oninput={(event) =>
              (manualEdits = {
                ...manualEdits,
                [camera.id]: { ...manualEdits[camera.id], stream_url: event.currentTarget.value },
              })}
            class="w-full rounded bg-bambu-dark-secondary px-2 py-1 text-white"
          />
          <input
            aria-label={$t('camera.moonraker.snapshotUrl')}
            placeholder={$t('camera.moonraker.newSnapshotUrl')}
            value={manualEdits[camera.id]?.snapshot_url ?? ''}
            oninput={(event) =>
              (manualEdits = {
                ...manualEdits,
                [camera.id]: { ...manualEdits[camera.id], snapshot_url: event.currentTarget.value },
              })}
            class="w-full rounded bg-bambu-dark-secondary px-2 py-1 text-white"
          />
          <select
            aria-label={$t('common.type')}
            value={manualEdits[camera.id]?.camera_type ?? camera.camera_type}
            onchange={(event) =>
              (manualEdits = {
                ...manualEdits,
                [camera.id]: {
                  ...manualEdits[camera.id],
                  camera_type: event.currentTarget.value as 'mjpeg' | 'rtsp' | 'snapshot',
                },
              })}
            class="w-full rounded bg-bambu-dark-secondary px-2 py-1 text-white"
          >
            <option value="mjpeg">MJPEG</option>
            <option value="rtsp">RTSP</option>
            <option value="snapshot">Snapshot</option>
          </select>
          <button
            type="button"
            disabled={!Object.keys(manualEdits[camera.id] ?? {}).length}
            onclick={() => update.mutate({ camera, patch: manualEdits[camera.id] ?? {} })}
            class="rounded bg-bambu-green px-2 py-1 text-black disabled:opacity-40"
          >
            {$t('common.save')}
          </button>
        </div>
      </details>{/if}
    {#if canUpdate && camera.source === 'manual'}<button
        type="button"
        onclick={() => remove.mutate(camera)}
        class="flex items-center gap-1 text-xs text-red-400"
      >
        <Trash2 class="h-3 w-3" />
        {$t('common.remove')}
      </button>{/if}
  </div>
{/snippet}
<div class="space-y-3 rounded-lg bg-bambu-dark p-3">
  <div class="flex items-center justify-between gap-2">
    <div>
      <div class="text-sm font-medium text-white">{printer.name}</div>
      <div class="text-xs text-bambu-gray">{$t('camera.moonraker.title')}</div>
    </div>
    <button
      type="button"
      onclick={() => refresh.mutate()}
      disabled={!canUpdate || refresh.isPending}
      class="flex items-center gap-1 rounded bg-bambu-dark-secondary px-2 py-1 text-xs text-white disabled:opacity-50"
    >
      {#if refresh.isPending}<Loader2 class="h-3 w-3 animate-spin" />{:else}<RefreshCw class="h-3 w-3" />{/if}
      {$t('camera.moonraker.refresh')}
    </button>
  </div>
  {#if error}<div class="rounded bg-red-500/10 px-2 py-1 text-xs text-red-400">{error}</div>{/if}
  {#if camerasRequest.current.isError && !camerasRequest.current.data}
  <div role="alert" class="p-3 text-sm">
    {camerasRequest.current.error.message}
    <button class="ml-2 underline" onclick={() => camerasRequest.current.refetch()}>{$t('common.retry')}</button>
  </div>
{:else if isLoading}<div class="text-xs text-bambu-gray">
      {$t('common.loading')}
    </div>{:else}{#if active.length}<div class="space-y-2">
        {#each active as item}
          {@render cameraRow(item)}
        {/each}
      </div>{:else}<div class="text-xs text-bambu-gray">{$t('camera.moonraker.noCameras')}</div>{/if}{/if}
  {#if history.length > 0}<details class="border-t border-bambu-dark-tertiary pt-2">
      <summary class="flex cursor-pointer items-center gap-1 text-xs text-bambu-gray">
        <History class="h-3 w-3" />
        {$t('camera.moonraker.history', { count: history.length })}
      </summary>
      <div class="mt-2 space-y-2">
        {#each history as camera (camera.id)}
          <div class="rounded border border-bambu-dark-tertiary p-2 text-xs">
            <div class="font-medium text-white">{camera.name}</div>
            <div class="text-bambu-gray">
              {$t('camera.moonraker.lastSeen', { date: new Date(camera.last_seen_at).toLocaleString() })}
            </div>
            <div class="mt-2 flex gap-3">
              <button
                type="button"
                onclick={() => restore.mutate(camera)}
                class="flex items-center gap-1 text-bambu-green"
              >
                <Undo2 class="h-3 w-3" />
                {$t('camera.moonraker.restoreAsManual')}
              </button>
              <button
                type="button"
                onclick={() => remove.mutate(camera)}
                class="flex items-center gap-1 text-red-400"
              >
                <Trash2 class="h-3 w-3" />
                {$t('camera.moonraker.removeHistory')}
              </button>
            </div>
          </div>
        {/each}
      </div>
    </details>{/if}
</div>
