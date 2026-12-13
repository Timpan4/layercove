import { describe, expect, it, afterEach } from 'vitest';
import { setStreamToken, type PrinterCamera } from '../../api/client';
import { auth } from '../../svelte/auth.svelte';
import { buildCameraMediaPath, cameraSessionFor } from '../../svelte/pages/fleet/camera.svelte';

afterEach(() => {
  setStreamToken(null);
  auth.loading = true;
});

function camera(id: number, overrides: Partial<PrinterCamera> = {}): PrinterCamera {
  return {
    id,
    printer_id: 7,
    source: 'moonraker',
    source_uid: `camera-${id}`,
    name: `Camera ${id}`,
    location: null,
    service: null,
    camera_type: 'mjpeg',
    source_enabled: true,
    enabled: true,
    is_primary: false,
    rotation: 0,
    sort_order: id,
    available: true,
    supported_live: true,
    snapshot_available: true,
    history: false,
    first_seen_at: '',
    last_seen_at: '',
    missing_since: null,
    ...overrides,
  };
}

describe('buildCameraMediaPath', () => {
  it('builds selected-camera and legacy fallback paths', () => {
    expect(buildCameraMediaPath(7, 12, 'stream', 9, 42)).toBe(
      '/api/v1/printers/7/cameras/12/stream?fps=9&t=42',
    );
    expect(buildCameraMediaPath(7, null, 'snapshot', undefined, 42)).toBe(
      '/api/v1/printers/7/camera/snapshot?t=42',
    );
  });
});

describe('cameraSessionFor', () => {
  it('selects the usable primary camera and owns tokenized media URLs', () => {
    const cameras = [camera(1, { available: false }), camera(2, { is_primary: true })];
    const session = cameraSessionFor(() => ({ printerId: 7, provider: 'moonraker', cameras }));
    expect(session.streamUrl(15, 99)).toBe('');
    auth.loading = false;
    setStreamToken('scoped-token');
    expect(session.selectedCameraId).toBe(2);
    expect(session.streamUrl(15, 99)).toBe(
      '/api/v1/printers/7/cameras/2/stream?fps=15&t=99&token=scoped-token',
    );

    session.setSelectedCameraId(1);
    expect(session.selectedCameraId).toBe(2);
  });
});
