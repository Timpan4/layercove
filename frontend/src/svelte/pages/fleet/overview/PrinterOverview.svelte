<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { ArrowDownAZ, ArrowUpAZ, ChartSpline, ChevronRight, FolderOpen, Layers, ListChecks, Plus, Search, SlidersHorizontal, X } from '@lucide/svelte';
  import { api, type PrintQueueItem } from '../../../../api/client';
  import { auth, hasPermission, hasAnyPermission } from '../../../auth.svelte';
  import { t } from '../../../i18n';
  import { formatDuration } from '../../../../utils/date';
  import { createQuery } from '../queries.svelte';
  import { currentMediaToken } from '../live.svelte';
  import { colorCode, defaults, fieldLabels, fieldNames, jobTitle, savedFields, type Cursor, type OverviewProps } from './overview';
  import ModelViewer from '../../files/ModelViewer.svelte';
  import PrinterTile from './PrinterTile.svelte';
  import OverviewDialog from './OverviewDialog.svelte';
  import './overview.css';

  const states = ['error', 'paused', 'printing', 'finished', 'idle', 'offline'] as const;
  const sorts = ['name', 'status', 'model', 'location', 'eta'] as const;
  let props: OverviewProps = $props();
  let fields = $state.raw(savedFields());
  let chosen = $state.raw(savedFields());
  let labels = $derived(fieldLabels($t));
  const saved = localStorage.getItem('printerOverviewMinutes');
  let minutes = $state(saved === '0' || saved === '60' ? Number(saved) : 15);
  let filters = $state(false);
  let searching = $state(false);
  let picker = $state(false);
  let file = $state<File | null>(null);
  let objectUrl = $state('');
  let cameras = $state.raw<number[]>([]);
  let search = $state<HTMLInputElement>();
  let input: HTMLInputElement;
  let hover = $state<number | null>(null);
  const cursor: Cursor = { get time() { return hover; }, move(time) { hover = time; } };
  const canQueue = $derived(hasAnyPermission('queue:read', 'queue:read_all', 'queue:read_own'));
  const queue = createQuery(() => ({
    queryKey: ['queue', 'overview', 'pending'],
    queryFn: () => api.getQueue(undefined, 'pending'),
    enabled: canQueue,
    refetchInterval: 30000,
  }));
  const jobs = $derived(canQueue ? queue.data?.filter(job => job.status === 'pending').sort((a,b) => a.position - b.position) : undefined);
  const filtered = $derived(props.statusFilter !== 'all' || props.locationFilter !== 'all' || props.hideOffline);
  const historyEnabled = $derived(hasPermission('printer_sensor_history:read') && (fields.includes('bed') || fields.includes('nozzle')));
  const connected = $derived(new Set(props.printers.filter(item => item.status?.connected).map(item => item.printer.id)));
  const live = $derived(new Set(cameras.filter(id => connected.has(id)).slice(-props.maxLive)));
  const searchLabel = $derived($t('overview.search', 'Search printers'));
  const filterLabel = $derived($t('overview.filters', 'Filter and sort'));
  const fieldsLabel = $derived($t('overview.fields', 'Card fields'));
  const openLabel = $derived($t('overview.open', 'Open model'));
  const rangeLabel = $derived($t('overview.history', 'Temperature history'));

  onMount(() => {
    searching = !!props.search;
    if (props.initialSelectedPrinterId == null) return;
    const card = document.getElementById('overview-printer-' + props.initialSelectedPrinterId);
    card?.scrollIntoView({ block: 'nearest' });
    card?.querySelector<HTMLButtonElement>('h2 button')?.focus({ preventScroll: true });
  });
  $effect(() => {
    if (!file) return;
    const url = URL.createObjectURL(file);
    objectUrl = url;
    return () => URL.revokeObjectURL(url);
  });
  function clear() {
    props.onSearchChange('');
    props.onStatusFilterChange('all');
    props.onLocationFilterChange('all');
    if (props.hideOffline) props.onHideOfflineChange();
  }
  function thumbnail(job: PrintQueueItem) {
    if (auth.authEnabled && !currentMediaToken()) return;
    const { plate_id: plate, archive_id: archive, library_file_id: library } = job;
    if (archive && job.archive_thumbnail && !job.archive_deleted) return plate != null
      ? api.getArchivePlateThumbnail(archive, plate) : api.getArchiveThumbnail(archive);
    if (library && job.library_file_thumbnail) return plate != null
      ? api.getLibraryFilePlateThumbnail(library, plate) : api.getLibraryFileThumbnailUrl(library);
  }
</script>

<div class="po-page">
  <div class="po-toolbar">
    <div><h1>{$t('printers.title')}</h1>
      <div class="po-counts">
        {#each states as state}
          {#if props.counts[state]}
            <button data-state={state} aria-pressed={props.statusFilter === state} onclick={() => {
              if (state === 'offline' && props.hideOffline) props.onHideOfflineChange();
              props.onStatusFilterChange(state === props.statusFilter ? 'all' : state);
            }}><i></i>{props.counts[state]} {$t('printers.status.' + state).toLocaleLowerCase()}</button>
          {/if}
        {/each}
      </div>
    </div>
    <div class="po-actions">
      <button class="po-icon" aria-label={searchLabel} title={searchLabel} aria-expanded={searching} onclick={async () => {
        searching = !searching;
        if (!searching) props.onSearchChange('');
        else { await tick(); search?.focus(); }
      }}>{#if searching}<X />{:else}<Search />{/if}</button>
      <button class="po-icon" aria-label={filterLabel} title={filterLabel} aria-expanded={filters} data-active={filtered}
        onclick={() => filters = !filters}><SlidersHorizontal /></button>
      {#if historyEnabled}
        <label class="po-range" title={rangeLabel}><ChartSpline />
          <select aria-label={rangeLabel} value={String(minutes)} onchange={e => {
            minutes = Number(e.currentTarget.value);
            localStorage.setItem('printerOverviewMinutes', String(minutes));
            cursor.move(null);
          }}>
            <option value="15">15 min</option><option value="60">60 min</option><option value="0">{$t('common.off')}</option>
          </select>
        </label>
      {/if}
      <button title={fieldsLabel} aria-label={fieldsLabel} onclick={() => { chosen = [...fields]; picker = true; }}>
        <ListChecks /><span>{fieldsLabel}</span>
      </button>
      <button class="po-open" title={openLabel} aria-label={openLabel} onclick={() => input.click()}><FolderOpen /><span>{openLabel}</span></button>
      <input hidden bind:this={input} type="file" accept=".stl,.3mf" onchange={() => {
        file = input.files?.[0] ?? null;
        input.value = '';
      }} />
      {#if props.canAdd}
        <button class="po-primary" aria-label={$t('printers.addPrinter')} onclick={props.onAddPrinter}>
          <Plus /><span>{$t('printers.addPrinter')}</span>
        </button>
      {/if}
    </div>
  </div>
  {#if searching}
    <input bind:this={search} class="po-search" aria-label={searchLabel} type="search" placeholder={searchLabel}
      value={props.search} oninput={e => props.onSearchChange(e.currentTarget.value)} />
  {/if}
  {#if filters}
    <div class="po-filters">
      <select aria-label={$t('printers.sort.status')} value={props.statusFilter} onchange={e => props.onStatusFilterChange(e.currentTarget.value)}>
        <option value="all">{$t('printers.filter.allStatuses')}</option>
        {#each states as state}<option value={state}>{$t('printers.status.' + state)}</option>{/each}
      </select>
      {#if props.availableLocations.length}
        <select aria-label={labels.location} value={props.locationFilter} onchange={e => props.onLocationFilterChange(e.currentTarget.value)}>
          <option value="all">{$t('printers.filter.allLocations')}</option>
          {#each props.availableLocations as loc}<option value={loc}>{loc}</option>{/each}
        </select>
      {/if}
      <select aria-label={$t('common.sort')} value={props.sortBy} onchange={e => {
        const sort = sorts.find(s => s === e.currentTarget.value);
        if (sort) props.onSortChange(sort);
      }}>{#each sorts as sort}<option value={sort}>{$t('printers.sort.' + sort)}</option>{/each}</select>
      <button onclick={props.onReverse} aria-label={$t('overview.reverse', 'Reverse order')}>
        {#if props.ascending}<ArrowDownAZ />{:else}<ArrowUpAZ />{/if}
      </button>
      <button aria-pressed={props.hideOffline} onclick={props.onHideOfflineChange}>{$t('printers.hideOffline')}</button>
      {#if filtered}<button onclick={clear}>{$t('overview.clearFilters', 'Clear filters')}</button>{/if}
    </div>
  {/if}
  {#if props.isLoading}
    <p>{$t('common.loading')}</p>
  {:else if !props.printers.length}
    <div class="po-empty">
      {#if props.totalPrinters}
        {$t('overview.noMatch', 'No printers match these filters.')}<button onclick={clear}>{$t('overview.clearFilters', 'Clear filters')}</button>
      {:else}{$t('printers.noPrintersConfigured')}{/if}
    </div>
  {:else}
    <div class="po-grid">
      {#each props.printers as item (item.printer.id)}
        {@const id = item.printer.id}
        {@const next = jobs?.find(job => job.printer_id === id)}
        <PrinterTile {item} {fields} {labels} {cursor} minutes={historyEnabled ? minutes : 0}
          selected={id === props.initialSelectedPrinterId} single={props.printers.length === 1} onControls={props.onOpenControls}
          timeFormat={props.timeFormat} inventory={props.inventory} next={next && jobTitle(next)}
          camera={cameras.includes(id)} setCamera={on => {
            const rest = cameras.filter(key => key !== id);
            cameras = on ? [...rest, id] : rest;
          }} live={live.has(id)} snapshotMs={props.snapshotMs} />
      {/each}
    </div>
  {/if}
  {#if jobs}
    <section class="po-queue">
      <div><h2>{$t('overview.upNext', 'Up next')}</h2><a href="/queue">{$t('overview.manage', 'Manage queue')}</a></div>
      {#each jobs.slice(0, 3) as job (job.id)}
        {@const image = thumbnail(job)}
        <a href="/queue">
          {#if image}<img loading="lazy" src={image} alt="" onerror={e => e.currentTarget.setAttribute('hidden', '')} />{:else}<Layers />{/if}
          <div><strong>{jobTitle(job)}</strong>
            <small>{job.printer_name || job.target_model || $t('overview.unassigned', 'Unassigned')}</small>
          </div>
          <span>{#if job.filament_type}<i style:background-color={colorCode(job.filament_color)}></i>{job.filament_type}{/if}</span>
          <time>{formatDuration(job.print_time_seconds)}</time>
          <ChevronRight />
        </a>
      {:else}<p>{$t('overview.emptyQueue', 'No upcoming jobs')}</p>{/each}
    </section>
  {/if}
  {#if picker}
    <OverviewDialog title={fieldsLabel} close={() => picker = false}>
      <p>{$t('overview.choose', 'Choose what appears under each ring. Nozzle and bed include history when trends are on.')}</p>
      <div class="po-checks">
        {#each fieldNames as key}
          <label>{labels[key]}<input type="checkbox" checked={chosen.includes(key)} onchange={e =>
            chosen = e.currentTarget.checked ? [...chosen,key] : chosen.filter(k => k !== key)} /></label>
        {/each}
      </div>
      <footer>
        <button onclick={() => chosen = [...defaults]}>{$t('common.reset')}</button>
        <button class="po-primary" disabled={!chosen.length} onclick={() => {
          fields = chosen;
          picker = false;
          localStorage.setItem('printerOverviewFields', JSON.stringify(fields));
        }}>{$t('overview.apply', 'Apply to all')}</button>
      </footer>
    </OverviewDialog>
  {/if}
  {#if file}
    <OverviewDialog title={file.name} close={() => { file = null; objectUrl = ''; }} wide>
      {#if objectUrl}<ModelViewer url={objectUrl} fileType={file.name.split('.').pop()} centerOnBed className="po-local-model" />{/if}
    </OverviewDialog>
  {/if}
</div>
