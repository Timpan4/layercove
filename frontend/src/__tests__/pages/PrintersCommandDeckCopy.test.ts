import { mount, unmount, flushSync, type ComponentProps } from 'svelte';
import { describe, expect, it, vi, onTestFinished } from 'vitest';
import PrintersPagePrototype from '../../svelte/pages/fleet/PrintersPagePrototype.svelte';

function deck(state: string, awaiting_plate_clear = false) {
  const props: ComponentProps<typeof PrintersPagePrototype> = {
    printers: [{
      printer: { id: 1, name: 'Test printer', model: 'P1S', provider: 'bambu', location: null, camera_rotation: 0, capabilities: { camera: false } },
      status: {
        connected: true, state, progress: 95, layer_num: 19, total_layers: 20,
        subtask_name: 'Curtain_hook.gcode', remaining_time: 3, awaiting_plate_clear,
        current_print: null, current_plate_id: null, gcode_file: null, stg_cur_name: null, temperatures: null,
        firmware_version: null, wifi_signal: null, wired_network: false, door_open: false,
        hms_errors: [], ams: [], vt_tray: [],
      },
    }],
    totalPrinters: 1, isLoading: false, search: '', statusFilter: 'all', locationFilter: 'all',
    availableLocations: [], hideOffline: false, sortBy: 'name', canAdd: false, production: true,
    onSearchChange: vi.fn(), onStatusFilterChange: vi.fn(), onLocationFilterChange: vi.fn(),
    onHideOfflineChange: vi.fn(), onSortChange: vi.fn(),
  };
  const component = mount(PrintersPagePrototype, { target: document.body, props });
  onTestFinished(() => unmount(component));
  flushSync();
}

describe('Command deck page copy', () => {
  it('titles the production dashboard "Printers" without the internal layout eyebrow', () => {
    deck('IDLE');
    expect(document.querySelector('h1')).toHaveTextContent('Printers');
    expect(document.body).not.toHaveTextContent('Fleet plus focus');
    expect(document.body).not.toHaveTextContent('Command deck');
  });

  it('hides the next action row while a print runs, because there is nothing to act on', () => {
    deck('RUNNING');
    expect(document.body).not.toHaveTextContent('Next best action');
    expect(document.body).not.toHaveTextContent('Monitor this print');
  });

  it('keeps the next action row when the printer is waiting for a job', () => {
    deck('IDLE');
    expect(document.body).toHaveTextContent('Next best action');
    expect(document.body).toHaveTextContent('Choose a file to print');
  });

  it('hides the machine state row when no notice needs attention', () => {
    deck('IDLE');
    expect(document.body).not.toHaveTextContent('Machine state');
    expect(document.body).not.toHaveTextContent('No action needed');
  });

  it('shows the machine state row when a notice needs attention', () => {
    deck('FINISH', true);
    expect(document.body).toHaveTextContent('Machine state');
    expect(document.body).toHaveTextContent('Build plate needs clearing');
  });
});
