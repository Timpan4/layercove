import * as THREE from 'three';
import { OrbitControls } from 'three/examples/jsm/controls/OrbitControls.js';
import { beadMaterial, contactShadow, layerMesh, previewPixelRatio, readToolpath } from '../../../gcode_viewer/js/toolpath.js';

export interface BuildVolume {
  x: number;
  y: number;
  z: number;
  origin?: [number, number];
}

export function createToolpathPreview(canvas: HTMLCanvasElement, bed?: BuildVolume) {
  const renderer = new THREE.WebGLRenderer({ canvas, antialias: true });
  const scene = new THREE.Scene();
  scene.background = new THREE.Color(0x171b22);
  const camera = new THREE.PerspectiveCamera(38, 1, 0.1, 10000);
  camera.up.set(0, 0, 1);
  camera.position.set(1, -1.4, 1);
  const controls = new OrbitControls(camera, canvas);
  const material = beadMaterial(THREE);
  const highlight = beadMaterial(THREE, true);
  let shadow: ReturnType<typeof contactShadow> = null;
  const layers: ReturnType<typeof layerMesh>[] = [];
  const render = () => renderer.render(scene, camera);
  controls.addEventListener('change', render);

  const grid = bed && new THREE.GridHelper(bed.x, Math.max(1, Math.round(bed.x / 10)), 0x8097ad, 0x8097ad);
  if (grid && bed) {
    grid.rotation.x = Math.PI / 2;
    grid.scale.z = bed.y / bed.x;
    grid.position.set(bed.x / 2 + (bed.origin?.[0] ?? 0), bed.y / 2 + (bed.origin?.[1] ?? 0), -0.05);
    grid.material.transparent = true;
    grid.material.opacity = 0.16;
    scene.add(grid);
  }

  let fitDistance = 0;
  function fitScale() {
    return Math.sin(Math.atan(Math.tan(THREE.MathUtils.degToRad(camera.fov / 2)) * Math.min(camera.aspect, 1)));
  }

  function resize() {
    const rect = canvas.parentElement?.getBoundingClientRect();
    if (!rect?.width || !rect.height) return;
    renderer.setPixelRatio(previewPixelRatio(rect.width, rect.height));
    renderer.setSize(rect.width, rect.height, false);
    const oldScale = fitScale();
    camera.aspect = rect.width / rect.height;
    if (fitDistance) {
      // Preserve the user's zoom relative to the fit when rotating a phone.
      camera.position.sub(controls.target).multiplyScalar(oldScale / fitScale()).add(controls.target);
    }
    camera.updateProjectionMatrix();
    render();
  }

  async function load(response: Response, signal: AbortSignal, filamentColors?: string[]) {
    const path = await readToolpath(response, signal, filamentColors);
    signal.throwIfAborted();
    const bounds = new THREE.Box3();
    for (const layer of path.layers) {
      const mesh = layerMesh(THREE, layer, path.colors, material);
      layers.push(mesh);
      scene.add(mesh);
      if (mesh.geometry.boundingBox) bounds.union(mesh.geometry.boundingBox);
    }
    if (bounds.isEmpty()) throw new Error('No printable toolpaths found');
    if (bed && layers[0].geometry.boundingBox) {
      shadow = contactShadow(THREE, path.layers[0], layers[0].geometry.boundingBox);
      if (shadow) scene.add(shadow);
    }
    const sphere = bounds.getBoundingSphere(new THREE.Sphere());
    fitDistance = (sphere.radius + 0.5) / fitScale();
    controls.target.copy(sphere.center);
    camera.position.set(1, -1.4, 1).setLength(fitDistance).add(sphere.center);
    controls.update();
    return layers.length;
  }

  function showLayers(count: number) {
    layers.forEach((mesh, i) => {
      mesh.visible = i < count;
      mesh.material = i === count - 1 && count < layers.length ? highlight : material;
    });
    render();
  }

  function dispose() {
    controls.removeEventListener('change', render);
    controls.dispose();
    grid?.dispose();
    shadow?.material.map?.dispose();
    shadow?.material.dispose();
    shadow?.geometry.dispose();
    for (const mesh of layers) mesh.geometry.dispose();
    material.dispose();
    highlight.dispose();
    renderer.dispose();
  }

  return { load, resize, showLayers, dispose };
}
