<script lang="ts">
  import { Box, Maximize2, Printer, Video } from '@lucide/svelte';
  import { api, withMediaToken } from '../../../../api/client';
  import { auth, hasPermission, hasAnyPermission } from '../../../auth.svelte';
  import { t } from '../../../i18n';
  import { getPrinterImage } from '../../../../utils/printer';
  import { currentMediaToken } from '../live.svelte';
  import { createQuery } from '../queries.svelte';
  import CameraTile from '../CameraTile.svelte';
  import ModelViewer from '../../files/ModelViewer.svelte';
  import { snapshotOnly, type FleetPrinter } from './overview';
  let { item, visible, expanded = false, inspect, camera, setCamera, live, snapshotMs }: {
    item: FleetPrinter; visible: boolean; expanded?: boolean; inspect: () => void;
    camera: boolean; setCamera: (on: boolean) => void; live: boolean; snapshotMs: number;
  } = $props();
  const printer = $derived(item.printer);
  const status = $derived(item.status);
  const canView = $derived(hasPermission('camera:view'));
  const available = $derived(!!status?.connected && canView &&
    (snapshotOnly(printer) || (printer.capabilities?.camera ?? printer.provider !== 'moonraker')));
  const showCamera = $derived(camera && available);
  const archive = $derived(hasAnyPermission('archives:read', 'archives:read_all', 'archives:read_own') ? status?.current_archive_id : null);
  const capabilities = createQuery(() => ({
    queryKey: ['archiveCapabilities', archive],
    queryFn: () => api.getArchiveCapabilities(archive!),
    enabled: visible && !!archive && !showCamera,
    staleTime: 300000, retry: false,
  }));
  const caps = $derived(capabilities.data);
  const cover = $derived(status?.cover_url);
  const name = $derived(status?.subtask_name || status?.current_print || status?.gcode_file);
  const src = $derived(!auth.loading && (!auth.authEnabled || currentMediaToken()) && cover
    ? withMediaToken(cover + (cover.includes('?') ? '&' : '?') + 'v=' + encodeURIComponent(name || String(archive ?? '')))
    : null);
  let failed = $state<string | null>(null);
  const hasCover = $derived(!!src && failed !== src);
  const model = $derived(!!archive && caps?.has_model);
  const label = $derived(model || hasCover ? $t('overview.model', 'Model') : $t('overview.printer', 'Printer'));
  const cameraLabel = $derived($t('overview.camera', 'Camera'));
  let start: { x: number; y: number } | null = null;
</script>

{#snippet fallback()}
  <img class="po-cover" loading="lazy" src={hasCover && src ? src : getPrinterImage(printer.model)}
    alt={hasCover ? name || printer.name : printer.model || printer.name}
    onerror={() => { if (hasCover) failed = src; }} />
{/snippet}
<div class="po-preview">
  <div class="po-window">
    {#if visible && showCamera}
      <CameraTile printerId={printer.id} provider={printer.provider} printerName={printer.name}
        cameraRotation={printer.camera_rotation} connected mode={live ? 'live' : 'snapshot'}
        snapshotIntervalMs={snapshotMs} onClick={expanded ? undefined : inspect} />
    {:else if visible && archive && caps?.has_model}
      <div class="po-object" role="group" aria-label={label}
        onpointerdown={e => start = { x: e.clientX, y: e.clientY }}
        onpointerup={e => {
          if (!expanded && start && Math.hypot(e.clientX - start.x, e.clientY - start.y) < 5) inspect();
          start = null;
        }}>
        <ModelViewer url={caps.has_source ? api.getSource3mfDownloadUrl(archive) : api.getArchiveDownload(archive)}
          fileType="3mf" compact={!expanded} selectedPlateId={status?.current_plate_id}
          filamentColors={caps.filament_colors} buildVolume={caps.build_volume} {fallback} className="po-object" />
      </div>
    {:else if expanded}
      {@render fallback()}
    {:else}
      <button class="po-image-button" aria-label={$t('overview.enlarge', 'Enlarge {{name}}', { name: printer.name })} onclick={inspect}>{@render fallback()}</button>
    {/if}
    {#if !expanded}
      <button class="po-enlarge" onclick={inspect} aria-label={$t('overview.expand', 'Expand {{name}}', { name: printer.name })}><Maximize2 /></button>
    {/if}
  </div>
  <div class="po-modes" role="group" aria-label={printer.name}>
    <button aria-pressed={!showCamera} aria-label={label} title={label} onclick={() => setCamera(false)}>
      {#if model || hasCover}<Box />{:else}<Printer />{/if}<span>{label}</span>
    </button>
    <button aria-pressed={showCamera} disabled={!available} aria-label={cameraLabel}
      title={!canView ? $t('printers.permission.noCamera') : available ? cameraLabel : $t('overview.noCamera', 'Camera unavailable')}
      onclick={() => setCamera(true)}><Video /><span>{cameraLabel}</span></button>
  </div>
</div>
