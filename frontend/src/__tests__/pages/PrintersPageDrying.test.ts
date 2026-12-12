import { describe, it, expect } from 'vitest';
import { http, HttpResponse } from 'msw';
import { api } from '../../api/client';
import { server } from '../mocks/server';
import {
  DRYING_PRESETS, clampDryingTemperature, dryingDefaults, formatDryTime, isDryingModule, isTrayLoadedInThisAms,
} from '../../svelte/pages/fleet/PrintersPageData';

describe('DRYING_PRESETS structure', () => {
  const expectedFilaments = ['PLA', 'PETG', 'TPU', 'ABS', 'ASA', 'PA', 'PC', 'PVA'];

  it('contains all expected filament types', () => {
    for (const fil of expectedFilaments) {
      expect(DRYING_PRESETS).toHaveProperty(fil);
    }
  });

  it('has no unexpected filament types', () => {
    expect(Object.keys(DRYING_PRESETS).sort()).toEqual(expectedFilaments.sort());
  });

  it('n3f temps are all within 45-65 range', () => {
    for (const [fil, preset] of Object.entries(DRYING_PRESETS)) {
      expect(preset.n3f, `${fil} n3f temp`).toBeGreaterThanOrEqual(45);
      expect(preset.n3f, `${fil} n3f temp`).toBeLessThanOrEqual(65);
    }
  });

  it('n3s temps are all within 45-85 range', () => {
    for (const [fil, preset] of Object.entries(DRYING_PRESETS)) {
      expect(preset.n3s, `${fil} n3s temp`).toBeGreaterThanOrEqual(45);
      expect(preset.n3s, `${fil} n3s temp`).toBeLessThanOrEqual(85);
    }
  });

  it('all hours are between 1-24', () => {
    for (const [fil, preset] of Object.entries(DRYING_PRESETS)) {
      expect(preset.n3f_hours, `${fil} n3f_hours`).toBeGreaterThanOrEqual(1);
      expect(preset.n3f_hours, `${fil} n3f_hours`).toBeLessThanOrEqual(24);
      expect(preset.n3s_hours, `${fil} n3s_hours`).toBeGreaterThanOrEqual(1);
      expect(preset.n3s_hours, `${fil} n3s_hours`).toBeLessThanOrEqual(24);
    }
  });

  it('n3s temp is always >= n3f temp for same filament', () => {
    for (const [fil, preset] of Object.entries(DRYING_PRESETS)) {
      expect(preset.n3s, `${fil}: n3s should be >= n3f`).toBeGreaterThanOrEqual(preset.n3f);
    }
  });
});

describe('dry_time formatting', () => {
  it('formats >= 60 minutes as hours and minutes', () => {
    expect(formatDryTime(119)).toBe('1h 59m');
  });

  it('formats exactly 60 minutes as 1h 0m', () => {
    expect(formatDryTime(60)).toBe('1h 0m');
  });

  it('formats large values correctly', () => {
    expect(formatDryTime(750)).toBe('12h 30m');
  });

  it('formats < 60 minutes as minutes only', () => {
    expect(formatDryTime(42)).toBe('42m');
  });

  it('formats 1 minute', () => {
    expect(formatDryTime(1)).toBe('1m');
  });

  it('dry_time = 0 means not drying (shows 0m)', () => {
    // In the UI, dry_time > 0 gates whether the drying bar is shown at all,
    // so formatDryTime(0) would not be called. But the value itself means "not drying".
    expect(formatDryTime(0)).toBe('0m');
  });
});

describe('module type detection — drying button visibility', () => {
  it('shows for n3f (AMS 2 Pro)', () => {
    expect(isDryingModule('n3f')).toBe(true);
  });

  it('shows for n3s (AMS-HT)', () => {
    expect(isDryingModule('n3s')).toBe(true);
  });

  it('does not show for ams (original AMS)', () => {
    expect(isDryingModule('ams')).toBe(false);
  });

  it('does not show for empty string', () => {
    expect(isDryingModule('')).toBe(false);
  });

  it('does not show for unknown types', () => {
    expect(isDryingModule('unknown')).toBe(false);
  });
});

describe('temperature clamping', () => {
  describe('n3f (max 65)', () => {
    it('clamps value below minimum to 45', () => {
      expect(clampDryingTemperature(30, 'n3f')).toBe(45);
    });

    it('clamps value above maximum to 65', () => {
      expect(clampDryingTemperature(80, 'n3f')).toBe(65);
    });

    it('keeps value within range unchanged', () => {
      expect(clampDryingTemperature(55, 'n3f')).toBe(55);
    });

    it('keeps minimum boundary value', () => {
      expect(clampDryingTemperature(45, 'n3f')).toBe(45);
    });

    it('keeps maximum boundary value', () => {
      expect(clampDryingTemperature(65, 'n3f')).toBe(65);
    });
  });

  describe('n3s (max 85)', () => {
    it('clamps value below minimum to 45', () => {
      expect(clampDryingTemperature(10, 'n3s')).toBe(45);
    });

    it('clamps value above maximum to 85', () => {
      expect(clampDryingTemperature(100, 'n3s')).toBe(85);
    });

    it('keeps value within range unchanged', () => {
      expect(clampDryingTemperature(70, 'n3s')).toBe(70);
    });

    it('keeps minimum boundary value', () => {
      expect(clampDryingTemperature(45, 'n3s')).toBe(45);
    });

    it('keeps maximum boundary value', () => {
      expect(clampDryingTemperature(85, 'n3s')).toBe(85);
    });

    it('allows values above n3f max (e.g. 75)', () => {
      expect(clampDryingTemperature(75, 'n3s')).toBe(75);
    });
  });
});

describe('rotate tray option', () => {
  it('starts with rotation disabled on every new unit', () => {
    const first = dryingDefaults('n3f', 'PETG', DRYING_PRESETS);
    expect(first.rotateTray).toBe(false);
    first.rotateTray = true;
    const second = dryingDefaults('n3s', 'TPU', DRYING_PRESETS);
    expect(second).toEqual({ temp: 75, duration: 18, rotateTray: false });
    expect(first.rotateTray).toBe(true);
  });

  it.each([true, false])('sends rotate_tray=%s on the drying request', async rotate => {
    const requests: string[] = [];
    server.use(http.post('/api/v1/printers/1/drying/start', ({ request }) => {
      requests.push(new URL(request.url).search);
      return HttpResponse.json({ status: 'ok', ams_id: 0, temp: 55, duration: 4 });
    }));
    await api.startDrying(1, 0, 55, 4, 'PLA', rotate);
    expect(requests).toEqual([`?ams_id=0&temp=55&duration=4&filament=PLA&rotate_tray=${rotate}`]);
  });
});

describe('rotate tray gate (per-AMS tray.state === 11)', () => {
  // Loading one tray locks the entire unit even if tray_now has reset to idle.
  it('returns false when AMS id is null (modal closed)', () => {
    const ams = [{ id: 0, tray: [{ state: 11 }] }];
    expect(isTrayLoadedInThisAms(ams, null)).toBe(false);
  });

  it('returns false when targeted AMS not found in amsData', () => {
    const ams = [{ id: 0, tray: [{ state: 11 }] }];
    expect(isTrayLoadedInThisAms(ams, 1)).toBe(false);
  });

  it('returns false when all trays are empty (state=9)', () => {
    const ams = [{ id: 0, tray: [{ state: 9 }, { state: 9 }, { state: 9 }, { state: 9 }] }];
    expect(isTrayLoadedInThisAms(ams, 0)).toBe(false);
  });

  it('returns false when all trays have spools but none loaded (state=10)', () => {
    // The "all AMS have spools loaded" case the gate now catches correctly:
    // spool present in the slot, NOT threaded into the tube → rotation possible.
    const ams = [{ id: 0, tray: [{ state: 10 }, { state: 10 }, { state: 10 }, { state: 10 }] }];
    expect(isTrayLoadedInThisAms(ams, 0)).toBe(false);
  });

  it('returns true when ANY tray is loaded into tube (state=11)', () => {
    // H2D's typical post-print state: one tray's filament is still threaded out
    // into the feed tube even after the print finishes. tray_now=255 but
    // this tray's state stays at 11. The whole AMS is mechanically locked.
    const ams = [{ id: 0, tray: [{ state: 10 }, { state: 11 }, { state: 9 }, { state: 10 }] }];
    expect(isTrayLoadedInThisAms(ams, 0)).toBe(true);
  });

  it('returns true when targeted AMS-B has a loaded tray (per-AMS isolation)', () => {
    // AMS-A locked, AMS-B free; targeting AMS-A → true, targeting AMS-B → false
    const ams = [
      { id: 0, tray: [{ state: 11 }, { state: 9 }] },
      { id: 1, tray: [{ state: 10 }, { state: 10 }] },
    ];
    expect(isTrayLoadedInThisAms(ams, 0)).toBe(true);
    expect(isTrayLoadedInThisAms(ams, 1)).toBe(false);
  });

  it('returns false when targeted AMS has no trays array', () => {
    const ams = [{ id: 0 }];
    expect(isTrayLoadedInThisAms(ams, 0)).toBe(false);
  });

  it('treats missing state as not-loaded (conservative default-allow)', () => {
    // If firmware doesn't report a state field, default to allowing rotate.
    // The firmware-side dry_sf_reason check still rejects on the route side
    // if rotation is actually impossible, so being lenient here is safe.
    const ams = [{ id: 0, tray: [{ state: undefined }, { state: undefined }] }];
    expect(isTrayLoadedInThisAms(ams, 0)).toBe(false);
  });

  it('submission clamp: rotateTray collapses to false when gate is active', () => {
    // Mirrors:  rotateTray: dryingRotateTray && !isTrayLoadedInThisAms
    // A user enabling rotate before tray.state shifts to 11 (e.g. user loads
    // filament from the AMS UI while popover is open) sees the toggle disable,
    // and the submit also sends rotate_tray=false. Without the clamp, firmware
    // would reject with dry_sf_reason=[3] (ConsumableAtAmsOutlet) post-click.
    const userToggleState = true;
    const ams = [{ id: 0, tray: [{ state: 11 }, { state: 10 }] }];
    const trayLoaded = isTrayLoadedInThisAms(ams, 0);
    const submittedValue = userToggleState && !trayLoaded;
    expect(trayLoaded).toBe(true);
    expect(submittedValue).toBe(false);
  });

  it('submission clamp: rotateTray passes through when gate is inactive', () => {
    const userToggleState = true;
    const ams = [{ id: 0, tray: [{ state: 10 }, { state: 10 }] }];
    const trayLoaded = isTrayLoadedInThisAms(ams, 0);
    const submittedValue = userToggleState && !trayLoaded;
    expect(trayLoaded).toBe(false);
    expect(submittedValue).toBe(true);
  });
});
