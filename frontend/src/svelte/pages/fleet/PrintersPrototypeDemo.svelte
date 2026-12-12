<script lang="ts">
  import PrintersPagePrototype from './PrintersPagePrototype.svelte';
  import { getState, type PrototypePrinter, type SortOption } from './PrintersPagePrototypeData';

  // Demo IDs must never open a live printer camera.
  const noCamera = { camera_rotation: 0, capabilities: { camera: false } };
  const demoPrinters: PrototypePrinter[] = [
    {
      printer: { id: 1, name: "DOGGE'S PRINTER", model: 'P1S', location: 'Dogge Home', provider: 'bambu', ...noCamera },
      status: {
        connected: true,
        state: 'FINISH',
        progress: 100,
        remaining_time: 0,
        layer_num: 418,
        total_layers: 418,
        current_print: null,
        subtask_name: 'Voron cable clip set',
        current_plate_id: 1,
        gcode_file: null,
        stg_cur_name: 'Print finished',
        temperatures: { nozzle: 27, nozzle_target: 0, bed: 25, bed_target: 0, chamber: 29 },
        firmware_version: '01.10.00.00',
        wifi_signal: -49,
        wired_network: false,
        door_open: false,
        awaiting_plate_clear: true,
        hms_errors: [],
        ams: [{
          id: 0,
          tray: [
            { id: 0, tray_color: 'E8E8E8FF', tray_type: 'PLA', tray_sub_brands: 'PLA Basic', remain: 25 },
            { id: 1, tray_color: '252525FF', tray_type: 'PLA', tray_sub_brands: 'PLA Matte', remain: 82 },
            { id: 2, tray_color: null, tray_type: null, tray_sub_brands: null, remain: 0 },
            { id: 3, tray_color: '7C3AEDFF', tray_type: 'PLA', tray_sub_brands: 'PLA Basic', remain: 64 },
          ],
        }],
        vt_tray: [],
      },
    },
    {
      printer: { id: 2, name: 'Tim Voron', model: null, location: 'Timpa Home', provider: 'moonraker', ...noCamera },
      status: {
        connected: true,
        state: 'IDLE',
        progress: 0,
        remaining_time: 0,
        layer_num: null,
        total_layers: null,
        current_print: null,
        subtask_name: null,
        current_plate_id: null,
        gcode_file: null,
        stg_cur_name: null,
        temperatures: { nozzle: 22, nozzle_target: 0, bed: 23, bed_target: 0 },
        firmware_version: 'Moonraker',
        wifi_signal: null,
        wired_network: true,
        door_open: false,
        awaiting_plate_clear: false,
        hms_errors: [],
        ams: [],
        vt_tray: [{ id: 254, tray_color: 'F59E0BFF', tray_type: 'PETG', tray_sub_brands: 'External spool', remain: 71 }],
      },
    },
  ];

  let search = $state('');
  let statusFilter = $state('all');
  let locationFilter = $state('all');
  let hideOffline = $state(false);
  let sortBy = $state<SortOption>('name');

  function sortKey({ printer, status }: PrototypePrinter) {
    if (sortBy === 'status') return getState(status, printer.provider !== 'moonraker');
    return printer[sortBy === 'eta' ? 'name' : sortBy] ?? '';
  }

  const printers = $derived.by(() => {
    const query = search.trim().toLowerCase();
    return demoPrinters.filter(({ printer, status }) => {
      const state = getState(status, printer.provider !== 'moonraker');
      return (!query || [printer.name, printer.model, printer.location].some(value => value?.toLowerCase().includes(query)))
        && (statusFilter === 'all' || state === statusFilter || (statusFilter === 'error' && state === 'problem'))
        && (locationFilter === 'all' || printer.location === locationFilter)
        && (!hideOffline || status?.connected);
    }).sort((left, right) => sortBy === 'eta'
      ? (left.status?.remaining_time ?? Infinity) - (right.status?.remaining_time ?? Infinity)
      : sortKey(left).localeCompare(sortKey(right)));
  });
</script>

<PrintersPagePrototype
  {printers}
  totalPrinters={demoPrinters.length}
  isLoading={false}
  {search}
  {statusFilter}
  {locationFilter}
  availableLocations={['Dogge Home', 'Timpa Home']}
  {hideOffline}
  {sortBy}
  canAdd
  onSearchChange={value => search = value}
  onStatusFilterChange={value => statusFilter = value}
  onLocationFilterChange={value => locationFilter = value}
  onHideOfflineChange={() => hideOffline = !hideOffline}
  onSortChange={value => sortBy = value}
/>
