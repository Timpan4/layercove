import type { PrinterCamera } from '../../../api/client';
import { resolveMoonrakerCameraId } from '../../../utils/moonrakerCameras';
import { camera } from './live.svelte';

type CameraMediaKind = 'stream' | 'snapshot';

interface CameraSessionOptions {
  printerId: number;
  provider?: 'bambu' | 'moonraker';
  cameras: PrinterCamera[];
}

export function buildCameraMediaPath(
  printerId: number,
  cameraId: number | null,
  kind: CameraMediaKind,
  fps: number | undefined,
  bust: number,
): string {
  const cameraPath = cameraId ? `cameras/${cameraId}` : 'camera';
  const fpsParam = kind === 'stream' && fps !== undefined ? `fps=${fps}&` : '';
  return `/api/v1/printers/${printerId}/${cameraPath}/${kind}?${fpsParam}t=${bust}`;
}

export function cameraSessionFor(options: () => CameraSessionOptions) {
  let selected = $state<number | null>(null);
  const selectedCameraId = $derived.by(() => {
    const { provider, cameras } = options();
    return provider === 'moonraker' ? resolveMoonrakerCameraId(cameras, selected) : null;
  });
  const mediaUrl = (kind: CameraMediaKind, bust: number, fps?: number, id = selectedCameraId) =>
    camera.waitingForToken
      ? ''
      : camera.withToken(buildCameraMediaPath(options().printerId, id, kind, fps, bust));

  return {
    get selectedCameraId() {
      return selectedCameraId;
    },
    setSelectedCameraId(id: number | null) {
      selected = id;
    },
    get selectedCamera() {
      return options().cameras.find((c) => c.id === selectedCameraId);
    },
    get waitingForToken() {
      return camera.waitingForToken;
    },
    streamUrl: (fps: number, bust: number, id?: number | null) => mediaUrl('stream', bust, fps, id),
    snapshotUrl: (bust: number, id?: number | null) => mediaUrl('snapshot', bust, undefined, id),
  };
}
