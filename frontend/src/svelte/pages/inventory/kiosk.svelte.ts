import { spoolbuddyApi } from '../../../api/client';
import { createQuery } from './query.svelte';

export interface MatchedSpool {
  id: number;
  tag_uid: string;
  material: string;
  subtype: string | null;
  color_name: string | null;
  rgba: string | null;
  brand: string | null;
  label_weight: number;
  core_weight: number;
  weight_used: number;
}

export interface SpoolBuddyState {
  weight: number | null;
  weightStable: boolean;
  weightDeviceId: string | null;
  rawAdc: number | null;
  matchedSpool: MatchedSpool | null;
  unknownTagUid: string | null;
  unknownTrayUuid: string | null;
  deviceOnline: boolean;
  deviceId: string | null;
}

type Action =
  | { type: 'WEIGHT_UPDATE'; weight: number; stable: boolean; rawAdc: number | null; deviceId: string }
  | { type: 'TAG_MATCHED'; spool: MatchedSpool; deviceId: string }
  | { type: 'UNKNOWN_TAG'; tagUid: string; trayUuid: string | null; deviceId: string }
  | { type: 'TAG_REMOVED'; deviceId: string }
  | { type: 'DEVICE_ONLINE'; deviceId: string }
  | { type: 'DEVICE_OFFLINE'; deviceId: string };

const initialState: SpoolBuddyState = {
  weight: null,
  weightStable: false,
  weightDeviceId: null,
  rawAdc: null,
  matchedSpool: null,
  unknownTagUid: null,
  unknownTrayUuid: null,
  deviceOnline: false,
  deviceId: null,
};

function reducer(state: SpoolBuddyState, action: Action): SpoolBuddyState {
  if (action.deviceId && state.deviceId && action.deviceId !== state.deviceId) {
    if (action.type === 'TAG_REMOVED' || action.type === 'DEVICE_OFFLINE') return state;
    // Never combine a scan, ADC sample or online state from two devices.
    state = { ...initialState };
  }
  switch (action.type) {
    case 'WEIGHT_UPDATE':
      return {
        ...state,
        weight: action.weight,
        weightStable: action.stable,
        weightDeviceId: action.deviceId || null,
        rawAdc: action.rawAdc,
        deviceId: action.deviceId,
        deviceOnline: true,
      };
    case 'TAG_MATCHED':
      return {
        ...state,
        matchedSpool: action.spool,
        unknownTagUid: null,
        unknownTrayUuid: null,
        deviceId: action.deviceId,
      };
    case 'UNKNOWN_TAG':
      return {
        ...state,
        matchedSpool: null,
        unknownTagUid: action.tagUid,
        unknownTrayUuid: action.trayUuid ?? null,
        deviceId: action.deviceId,
      };
    case 'TAG_REMOVED':
      return {
        ...state,
        matchedSpool: null,
        unknownTagUid: null,
        unknownTrayUuid: null,
      };
    case 'DEVICE_ONLINE':
      return {
        ...state,
        deviceOnline: true,
        deviceId: action.deviceId,
      };
    case 'DEVICE_OFFLINE':
      return {
        ...state,
        deviceOnline: false,
        weight: null,
        weightStable: false,
        weightDeviceId: null,
        rawAdc: null,
      };
    default:
      return state;
  }
}

type Alert = { type: 'warning' | 'error' | 'info'; message: string };

export const kiosk = $state({
  selectedPrinterId: null as number | null,
  alert: null as Alert | null,
  displayBrightness: 100,
  sbState: initialState,
});

// A freshly opened kiosk can see an online device before its first socket
// event. Observe the same cache entry that the kiosk frame polls.
export function observeKioskState() {
  const devices = createQuery(() => ({
    queryKey: ['spoolbuddy-devices'],
    queryFn: spoolbuddyApi.getDevices,
  }));
  const current = $derived({
    ...kiosk.sbState,
    deviceOnline: kiosk.sbState.deviceOnline || !!devices.current.data?.find((device, _, list) =>
      kiosk.sbState.deviceId ? device.device_id === kiosk.sbState.deviceId : list.length === 1)?.online,
  });
  return {
    get current() {
      return current;
    },
  };
}

export function connectKiosk() {
  const dispatch = (action: Action) => {
    kiosk.sbState = reducer(kiosk.sbState, action);
  };
  const handleWeight = (e: Event) => {
    const detail = (e as CustomEvent).detail;
    dispatch({
      type: 'WEIGHT_UPDATE',
      weight: detail.weight_grams ?? detail.data?.weight_grams,
      stable: detail.stable ?? detail.data?.stable ?? false,
      rawAdc: detail.raw_adc ?? detail.data?.raw_adc ?? null,
      deviceId: detail.device_id ?? detail.data?.device_id ?? '',
    });
  };

  const handleTagMatched = (e: Event) => {
    const detail = (e as CustomEvent).detail;
    const spool = detail.spool ?? detail.data?.spool;
    if (spool) {
      dispatch({
        type: 'TAG_MATCHED',
        spool: {
          id: spool.id,
          tag_uid: detail.tag_uid ?? detail.data?.tag_uid ?? '',
          material: spool.material ?? '',
          subtype: spool.subtype ?? null,
          color_name: spool.color_name ?? null,
          rgba: spool.rgba ?? null,
          brand: spool.brand ?? null,
          label_weight: spool.label_weight ?? 0,
          core_weight: spool.core_weight ?? 0,
          weight_used: spool.weight_used ?? 0,
        },
        deviceId: detail.device_id ?? detail.data?.device_id ?? '',
      });
    }
  };

  const handleUnknownTag = (e: Event) => {
    const detail = (e as CustomEvent).detail;
    dispatch({
      type: 'UNKNOWN_TAG',
      tagUid: detail.tag_uid ?? detail.data?.tag_uid ?? '',
      trayUuid: detail.tray_uuid ?? detail.data?.tray_uuid ?? null,
      deviceId: detail.device_id ?? detail.data?.device_id ?? '',
    });
  };

  const handleTagRemoved = (e: Event) => {
    const detail = (e as CustomEvent).detail;
    dispatch({
      type: 'TAG_REMOVED',
      deviceId: detail.device_id ?? detail.data?.device_id ?? '',
    });
  };

  const handleOnline = (e: Event) => {
    const detail = (e as CustomEvent).detail;
    dispatch({
      type: 'DEVICE_ONLINE',
      deviceId: detail.device_id ?? detail.data?.device_id ?? '',
    });
  };

  const handleOffline = (e: Event) => {
    const detail = (e as CustomEvent).detail;
    dispatch({
      type: 'DEVICE_OFFLINE',
      deviceId: detail.device_id ?? detail.data?.device_id ?? '',
    });
  };

  window.addEventListener('spoolbuddy-weight', handleWeight);
  window.addEventListener('spoolbuddy-tag-matched', handleTagMatched);
  window.addEventListener('spoolbuddy-unknown-tag', handleUnknownTag);
  window.addEventListener('spoolbuddy-tag-removed', handleTagRemoved);
  window.addEventListener('spoolbuddy-online', handleOnline);
  window.addEventListener('spoolbuddy-offline', handleOffline);

  return () => {
    window.removeEventListener('spoolbuddy-weight', handleWeight);
    window.removeEventListener('spoolbuddy-tag-matched', handleTagMatched);
    window.removeEventListener('spoolbuddy-unknown-tag', handleUnknownTag);
    window.removeEventListener('spoolbuddy-tag-removed', handleTagRemoved);
    window.removeEventListener('spoolbuddy-online', handleOnline);
    window.removeEventListener('spoolbuddy-offline', handleOffline);
  };
}
