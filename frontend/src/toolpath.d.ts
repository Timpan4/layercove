declare module '*/gcode_viewer/js/toolpath.js' {
  import type * as Three from 'three';

  interface Layer {
    z: number;
    segments: Float32Array;
    tools: Uint8Array;
    offsets: Uint32Array;
    covered: Uint8Array;
  }
  export function contactShadow(three: typeof Three, layer: Layer, bounds: Three.Box3):
    Three.Mesh<Three.PlaneGeometry, Three.MeshBasicMaterial> | null;
  export function previewPixelRatio(width: number, height: number): number;
  export function readToolpath(response: Response, signal: AbortSignal, filamentColors?: string[]):
    Promise<{ layers: Layer[]; colors: number[] }>;
  export function beadMaterial(three: typeof Three, highlight?: boolean): Three.ShaderMaterial;
  export function layerMesh(three: typeof Three, layer: Layer, colors: number[], material: Three.ShaderMaterial):
    Three.Mesh<Three.InstancedBufferGeometry, Three.ShaderMaterial>;
}
