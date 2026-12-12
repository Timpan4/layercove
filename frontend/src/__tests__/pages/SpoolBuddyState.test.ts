import { beforeEach, describe, it, expect } from 'vitest';
import { connectKiosk, kiosk } from '../../svelte/pages/inventory/kiosk.svelte';

function dispatchCustomEvent(name: string, detail: Record<string, unknown>) {
  window.dispatchEvent(new CustomEvent(name, { detail }));
}

describe('SpoolBuddy device events', () => {
  const initial = kiosk.sbState;
  let disconnect: () => void;
  beforeEach(() => {
    disconnect = connectKiosk();
    return () => {
      disconnect();
      kiosk.sbState = initial;
    };
  });

  it('starts with initial state', () => {
    expect(kiosk.sbState.weight).toBeNull();
    expect(kiosk.sbState.weightStable).toBe(false);
    expect(kiosk.sbState.rawAdc).toBeNull();
    expect(kiosk.sbState.matchedSpool).toBeNull();
    expect(kiosk.sbState.unknownTagUid).toBeNull();
    expect(kiosk.sbState.deviceOnline).toBe(false);
    expect(kiosk.sbState.deviceId).toBeNull();
  });

  it('WEIGHT_UPDATE sets weight, stable, rawAdc, deviceOnline=true', () => {
    dispatchCustomEvent('spoolbuddy-weight', {
      weight_grams: 250.5,
      stable: true,
      raw_adc: 12345,
      device_id: 'dev-1',
    });

    expect(kiosk.sbState.weight).toBe(250.5);
    expect(kiosk.sbState.weightStable).toBe(true);
    expect(kiosk.sbState.rawAdc).toBe(12345);
    expect(kiosk.sbState.deviceOnline).toBe(true);
    expect(kiosk.sbState.deviceId).toBe('dev-1');
  });

  it('WEIGHT_UPDATE handles nested data format', () => {
    dispatchCustomEvent('spoolbuddy-weight', {
      data: {
        weight_grams: 100,
        stable: false,
        raw_adc: 9999,
        device_id: 'dev-2',
      },
    });

    expect(kiosk.sbState.weight).toBe(100);
    expect(kiosk.sbState.weightStable).toBe(false);
    expect(kiosk.sbState.rawAdc).toBe(9999);
    expect(kiosk.sbState.deviceId).toBe('dev-2');
  });

  it('TAG_MATCHED sets matchedSpool and clears unknownTagUid', () => {
    // First set an unknown tag
    dispatchCustomEvent('spoolbuddy-unknown-tag', {
      tag_uid: 'AA:BB:CC',
      device_id: 'dev-1',
    });
    expect(kiosk.sbState.unknownTagUid).toBe('AA:BB:CC');

    // Now match a spool
    dispatchCustomEvent('spoolbuddy-tag-matched', {
      tag_uid: 'AA:BB:CC',
      device_id: 'dev-1',
      spool: {
        id: 42,
        material: 'PLA',
        subtype: 'Silk',
        color_name: 'Red',
        rgba: 'FF0000FF',
        brand: 'Bambu',
        label_weight: 1000,
        core_weight: 250,
        weight_used: 100,
      },
    });

    expect(kiosk.sbState.matchedSpool).not.toBeNull();
    expect(kiosk.sbState.matchedSpool!.id).toBe(42);
    expect(kiosk.sbState.matchedSpool!.material).toBe('PLA');
    expect(kiosk.sbState.matchedSpool!.subtype).toBe('Silk');
    expect(kiosk.sbState.matchedSpool!.color_name).toBe('Red');
    expect(kiosk.sbState.matchedSpool!.brand).toBe('Bambu');
    expect(kiosk.sbState.matchedSpool!.label_weight).toBe(1000);
    expect(kiosk.sbState.matchedSpool!.core_weight).toBe(250);
    expect(kiosk.sbState.matchedSpool!.weight_used).toBe(100);
    expect(kiosk.sbState.unknownTagUid).toBeNull();
  });

  it('UNKNOWN_TAG sets unknownTagUid and clears matchedSpool', () => {
    // First match a spool
    dispatchCustomEvent('spoolbuddy-tag-matched', {
      tag_uid: 'AA:BB:CC',
      device_id: 'dev-1',
      spool: {
        id: 1,
        material: 'PLA',
        label_weight: 1000,
        core_weight: 250,
        weight_used: 0,
      },
    });
    expect(kiosk.sbState.matchedSpool).not.toBeNull();

    // Now detect unknown tag
    dispatchCustomEvent('spoolbuddy-unknown-tag', {
      tag_uid: 'DD:EE:FF',
      device_id: 'dev-1',
    });

    expect(kiosk.sbState.unknownTagUid).toBe('DD:EE:FF');
    expect(kiosk.sbState.matchedSpool).toBeNull();
  });

  it('UNKNOWN_TAG with tray_uuid sets unknownTrayUuid', () => {
    dispatchCustomEvent('spoolbuddy-unknown-tag', {
      tag_uid: 'AABB1122334455FF',
      tray_uuid: 'DEADBEEFDEADBEEFDEADBEEFDEADBEEF',
      device_id: 'dev-1',
    });

    expect(kiosk.sbState.unknownTagUid).toBe('AABB1122334455FF');
    expect(kiosk.sbState.unknownTrayUuid).toBe('DEADBEEFDEADBEEFDEADBEEFDEADBEEF');
  });

  it('UNKNOWN_TAG without tray_uuid leaves unknownTrayUuid null', () => {
    dispatchCustomEvent('spoolbuddy-unknown-tag', {
      tag_uid: 'AABB1122',
      device_id: 'dev-1',
    });

    expect(kiosk.sbState.unknownTagUid).toBe('AABB1122');
    expect(kiosk.sbState.unknownTrayUuid).toBeNull();
  });

  it('TAG_MATCHED clears unknownTrayUuid', () => {
    // Set tray_uuid via unknown tag
    dispatchCustomEvent('spoolbuddy-unknown-tag', {
      tag_uid: 'AABB1122334455FF',
      tray_uuid: 'DEADBEEFDEADBEEFDEADBEEFDEADBEEF',
      device_id: 'dev-1',
    });
    expect(kiosk.sbState.unknownTrayUuid).toBe('DEADBEEFDEADBEEFDEADBEEFDEADBEEF');

    // Match resolves it
    dispatchCustomEvent('spoolbuddy-tag-matched', {
      tag_uid: 'AABB1122334455FF',
      device_id: 'dev-1',
      spool: {
        id: 5,
        material: 'PLA',
        label_weight: 1000,
        core_weight: 250,
        weight_used: 0,
      },
    });

    expect(kiosk.sbState.unknownTrayUuid).toBeNull();
    expect(kiosk.sbState.matchedSpool).not.toBeNull();
  });

  it('TAG_REMOVED clears unknownTrayUuid', () => {
    dispatchCustomEvent('spoolbuddy-unknown-tag', {
      tag_uid: 'AABB1122334455FF',
      tray_uuid: 'CAFEBABECAFEBABECAFEBABECAFEBABE',
      device_id: 'dev-1',
    });
    expect(kiosk.sbState.unknownTrayUuid).toBe('CAFEBABECAFEBABECAFEBABECAFEBABE');

    dispatchCustomEvent('spoolbuddy-tag-removed', { device_id: 'dev-1' });

    expect(kiosk.sbState.unknownTrayUuid).toBeNull();
    expect(kiosk.sbState.unknownTagUid).toBeNull();
  });

  it('TAG_REMOVED clears both matchedSpool and unknownTagUid', () => {
    // Set a matched spool
    dispatchCustomEvent('spoolbuddy-tag-matched', {
      tag_uid: 'AA:BB:CC',
      device_id: 'dev-1',
      spool: {
        id: 1,
        material: 'PLA',
        label_weight: 1000,
        core_weight: 250,
        weight_used: 0,
      },
    });
    expect(kiosk.sbState.matchedSpool).not.toBeNull();

    // Remove tag
    dispatchCustomEvent('spoolbuddy-tag-removed', { device_id: 'dev-1' });

    expect(kiosk.sbState.matchedSpool).toBeNull();
    expect(kiosk.sbState.unknownTagUid).toBeNull();
  });

  it('DEVICE_ONLINE sets deviceOnline=true', () => {
    expect(kiosk.sbState.deviceOnline).toBe(false);

    dispatchCustomEvent('spoolbuddy-online', { device_id: 'dev-1' });

    expect(kiosk.sbState.deviceOnline).toBe(true);
    expect(kiosk.sbState.deviceId).toBe('dev-1');
  });

  it('DEVICE_OFFLINE sets deviceOnline=false and clears weight/rawAdc', () => {
    // First get some weight data
    dispatchCustomEvent('spoolbuddy-weight', {
      weight_grams: 500,
      stable: true,
      raw_adc: 54321,
      device_id: 'dev-1',
    });
    expect(kiosk.sbState.weight).toBe(500);
    expect(kiosk.sbState.rawAdc).toBe(54321);
    expect(kiosk.sbState.deviceOnline).toBe(true);

    // Go offline
    dispatchCustomEvent('spoolbuddy-offline', { device_id: 'dev-1' });

    expect(kiosk.sbState.deviceOnline).toBe(false);
    expect(kiosk.sbState.weight).toBeNull();
    expect(kiosk.sbState.weightStable).toBe(false);
    expect(kiosk.sbState.rawAdc).toBeNull();
  });

  it('ignores device events after disconnect', () => {
    disconnect();
    dispatchCustomEvent('spoolbuddy-weight', { weight_grams: 401 });
    dispatchCustomEvent('spoolbuddy-tag-matched', { spool: { id: 2 } });
    dispatchCustomEvent('spoolbuddy-unknown-tag', { tag_uid: 'AA' });
    dispatchCustomEvent('spoolbuddy-online', { device_id: 'other' });
    expect(kiosk.sbState).toBe(initial);
  });
});
