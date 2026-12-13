<script lang="ts">
  import { Loader2, RotateCcw, ZoomIn, ZoomOut } from '@lucide/svelte';
  import { t } from '../../i18n';
  import Button from '../../Button.svelte';
  import * as THREE from 'three';
  import { OrbitControls } from 'three/examples/jsm/controls/OrbitControls.js';
  import { STLLoader } from 'three/examples/jsm/loaders/STLLoader.js';
  import type { SlicerModelTransform } from '../../../api/client';
  import { getAuthToken } from '../../../api/client';
  import { type Parsed3MFData, parse3MF, disposeGroup, buildModelGroup } from './modelGeometry';
  interface BuildVolume {
    origin?: [number, number];
    outline?: Array<[number, number]>;
    x: number;
    y: number;
    z: number;
  }

  const DEFAULT_BUILD_VOLUME: BuildVolume = { x: 256, y: 256, z: 256 };

  type ModelViewerProps = ({ url: string; file?: never } | { file: File; url?: never }) & {
    studio?: boolean;
    edits?: Array<{ id: string; visible: boolean; transform: SlicerModelTransform }>;
    compact?: boolean;
    fallback?: import('svelte').Snippet;
    fileType?: string;
    buildVolume?: BuildVolume;
    showBuildPlate?: boolean;
    filamentColors?: string[];
    selectedPlateId?: number | null;
    centerOnBed?: boolean;
    className?: string;
  };
  let {
    studio = false,
    edits,
    compact = false,
    fallback,
    url,
    file,
    fileType,
    buildVolume = DEFAULT_BUILD_VOLUME,
    showBuildPlate = true,
    filamentColors,
    selectedPlateId = null,
    centerOnBed,
    className = '',
  }: ModelViewerProps = $props();
  let containerRef = $state<HTMLDivElement | null>(null);
  let sceneRef: THREE.Scene | null = null;
  let cameraRef: THREE.PerspectiveCamera | null = null;
  let controlsRef: OrbitControls | null = null;
  let modelGroupRef: THREE.Group | null = null;
  let draw: (() => void) | undefined;
  let plateRef: THREE.Mesh | null = null;
  let gridRef: THREE.GridHelper | null = null;
  let loading = $state(true);
  let error = $state<string | null>(null);
  let parsedData = $state.raw<Parsed3MFData | null>(null);
  let stlGeometry = $state.raw<THREE.BufferGeometry | null>(null);

  function fitModel(resetDirection = true) {
    const camera = cameraRef;
    const controls = controlsRef;
    const group = modelGroupRef;
    if (!camera || !controls || !group) return;
    const bounds = new THREE.Box3().setFromObject(group);
    if (bounds.isEmpty()) return;
    if (compact && plateRef?.visible) bounds.expandByObject(plateRef);
    const sphere = bounds.getBoundingSphere(new THREE.Sphere());
    if (sphere.radius <= 0) return;
    const verticalHalfFov = THREE.MathUtils.degToRad(camera.fov / 2);
    const horizontalHalfFov = Math.atan(Math.tan(verticalHalfFov) * camera.aspect);
    const fitDistance = sphere.radius / Math.sin(Math.min(verticalHalfFov, horizontalHalfFov)) * (compact ? 0.89 : studio ? 1.37 : 1);
    const distance = resetDirection
      ? fitDistance
      : Math.max(fitDistance, camera.position.distanceTo(controls.target));
    const direction = resetDirection
      ? (compact ? new THREE.Vector3(0.55, 0.69, 1) : new THREE.Vector3(0.7, 0.5, 0.7)).normalize()
      : camera.position.clone().sub(controls.target).normalize();
    camera.position.copy(sphere.center).addScaledVector(direction, distance);
    controls.target.copy(sphere.center);
    controls.update();
    draw?.();
  }
  $effect(() => {
    const target = file ?? url;
    if (!containerRef || target == null) return;

    const container = containerRef;
    const width = container.clientWidth;
    const height = container.clientHeight;

    // Scene
    const scene = new THREE.Scene();
    scene.background = compact || studio ? null : new THREE.Color(0x1a1a1a);
    sceneRef = scene;

    // Camera
    const camera = new THREE.PerspectiveCamera(compact ? 20 : 45, width / height, 0.1, 10000);
    if (compact) camera.setViewOffset(width, height, 0, height * 0.06, width, height);
    camera.position.set(150, 150, 150);
    cameraRef = camera;

    // Renderer
    let renderer: THREE.WebGLRenderer;
    try {
      renderer = new THREE.WebGLRenderer({ antialias: true, alpha: compact || studio });
    } catch (err) {
      error = err instanceof Error ? err.message : $t('modelViewer.errors.failedToLoad');
      loading = false;
      return;
    }
    renderer.setSize(width, height);
    renderer.setPixelRatio(compact || studio ? Math.min(window.devicePixelRatio, 2) : window.devicePixelRatio);
    container.appendChild(renderer.domElement);

    // Controls
    const controls = new OrbitControls(camera, renderer.domElement);
    controls.enableDamping = !compact;
    controls.enableZoom = !compact;
    controls.enablePan = !compact;
    if (compact) renderer.domElement.style.touchAction = 'pan-y';
    controls.dampingFactor = 0.05;
    controlsRef = controls;

    // Lights
    const ambientLight = new THREE.AmbientLight(0xffffff, compact || studio ? 0.85 : 0.6);
    scene.add(ambientLight);

    const directionalLight = new THREE.DirectionalLight(0xffffff, compact || studio ? 2.4 : 0.8);
    directionalLight.position.set(compact || studio ? -60 : 100, 100, 100);
    scene.add(directionalLight);

    const directionalLight2 = new THREE.DirectionalLight(0xffffff, compact || studio ? 1.6 : 0.4);
    directionalLight2.position.set(compact ? 100 : -100, 50, -100);
    scene.add(directionalLight2);

    // Changing the selected printer only replaces the bed, never the renderer or the model download.
    $effect(() => {
      // Grid - use the larger dimension for the grid size
      const gridSize = Math.max(buildVolume.x, buildVolume.y);
      const gridDivisions = Math.ceil(gridSize / (studio ? 10 : 16));
      const gridHelper = new THREE.GridHelper(gridSize, gridDivisions, compact || studio ? 0x758697 : 0x444444, compact || studio ? 0x657484 : 0x333333);
      gridHelper.visible = showBuildPlate;
      scene.add(gridHelper);
      gridRef = gridHelper;

      // Build plate indicator
      const plateGeometry = compact
        ? new THREE.BoxGeometry(buildVolume.x, buildVolume.y, 3)
        : buildVolume.outline
        ? new THREE.ShapeGeometry(
            new THREE.Shape(
              buildVolume.outline.map(
                ([x, y]) =>
                  new THREE.Vector2(
                    x - (buildVolume.origin?.[0] ?? 0) - buildVolume.x / 2,
                    -(y - (buildVolume.origin?.[1] ?? 0) - buildVolume.y / 2),
                  ),
              ),
            ),
          )
        : new THREE.PlaneGeometry(buildVolume.x, buildVolume.y);
      const plateMaterial = compact ? new THREE.MeshPhongMaterial({ color: 0x637185, shininess: 12 }) : new THREE.MeshBasicMaterial({
        color: studio ? 0x3b454e : 0x00ae42,
        transparent: true,
        opacity: studio ? 0.95 : 0.15,
        side: THREE.DoubleSide,
      });
      const plate = new THREE.Mesh(plateGeometry, plateMaterial);
      plate.visible = showBuildPlate;
      plate.rotation.x = -Math.PI / 2;
      plate.position.y = -0.5; // Slightly below Y=0 so models sit on top
      scene.add(plate);
      plateRef = plate;
      return () => {
        scene.remove(gridHelper, plate);
        gridHelper.dispose();
        plateGeometry.dispose();
        plateMaterial.dispose();
      };
    });

    // Inline cards only draw when the scene or orbit changes.
    let animationId = 0;
    const animate = () => {
      animationId = requestAnimationFrame(animate);
      controls.update();
      renderer.render(scene, camera);
    };
    if (compact) {
      draw = () => renderer.render(scene, camera);
      controls.addEventListener('change', draw);
    } else animate();

    loading = true;
    error = null;
    parsedData = null;
    stlGeometry = null;
    const controller = new AbortController();
    const { signal } = controller;
    const name = typeof target === 'string' ? target.split('?')[0] : target.name;
    const normalizedType = (fileType || name.split('.').pop() || '').toLowerCase();
    async function readModel(source: File | string) {
      if (typeof source !== 'string') return source.arrayBuffer();
      const token = getAuthToken();
      const response = await fetch(source, {
        signal,
        headers: token && !source.startsWith('blob:') ? { Authorization: 'Bearer ' + token } : {},
      });
      if (!response.ok) throw new Error($t('modelViewer.errors.failedToLoad'));
      return response.arrayBuffer();
    }
    async function loadModel(source: File | string) {
      try {
        if (!['stl', '3mf', 'gcode.3mf'].includes(normalizedType))
          throw new Error($t('modelViewer.errors.unsupportedFormat'));
        const buffer = await readModel(source);
        if (signal.aborted) return;
        if (normalizedType === 'stl') {
          const geometry = new STLLoader().parse(buffer);
          geometry.computeVertexNormals();
          geometry.rotateX(-Math.PI / 2);
          stlGeometry = geometry;
        } else {
          const data = await parse3MF(buffer);
          if (signal.aborted) return;
          if (!data.objects.size) throw new Error($t('modelViewer.errors.noMeshes'));
          parsedData = data;
        }
      } catch (err) {
        if (!signal.aborted) {
          error = err instanceof Error ? err.message : String(err);
          loading = false;
        }
      }
    }
    void loadModel(target);
    // Handle resize (window + container)
    const handleResize = () => {
      if (!container) return;
      const w = container.clientWidth;
      const h = container.clientHeight;
      if (w === 0 || h === 0) return;
      camera.aspect = w / h;
      if (compact) camera.setViewOffset(w, h, 0, h * 0.06, w, h);
      camera.updateProjectionMatrix();
      renderer.setSize(w, h);
      fitModel(false);
    };
    window.addEventListener('resize', handleResize);
    const resizeObserver = new ResizeObserver(() => {
      handleResize();
    });
    resizeObserver.observe(container);

    return () => {
      window.removeEventListener('resize', handleResize);
      resizeObserver.disconnect();
      cancelAnimationFrame(animationId);
      controller.abort();
      if (draw) controls.removeEventListener('change', draw);
      draw = undefined;
      controls.dispose();
      if (modelGroupRef) disposeGroup(modelGroupRef);
      sceneRef = null;
      cameraRef = null;
      controlsRef = null;
      renderer.dispose();
      container.removeChild(renderer.domElement);
      modelGroupRef = null;
      plateRef = null;
      gridRef = null;
    };
  });

  $effect(() => {
    if (!sceneRef || !cameraRef || !controlsRef) return;
    if (!parsedData && !stlGeometry) return;

    if (modelGroupRef) {
      sceneRef.remove(modelGroupRef);
      disposeGroup(modelGroupRef);
    }

    const isStlModel = !!stlGeometry;
    const group = isStlModel
      ? (() => {
          const materialColor = filamentColors?.[0] || (studio ? '#fa793d' : '#00ae42');
          const material = new THREE.MeshPhongMaterial({
            color: new THREE.Color(materialColor),
            shininess: 30,
          });
          const mesh = new THREE.Mesh(stlGeometry!, material);
          const stlGroup = new THREE.Group();
          if (studio) {
            const pivot = new THREE.Group();
            const center = new THREE.Box3().setFromObject(mesh).getCenter(new THREE.Vector3());
            mesh.position.sub(center);
            pivot.position.copy(center);
            pivot.add(mesh);
            stlGroup.add(pivot);
          } else stlGroup.add(mesh);
          return stlGroup;
        })()
      : buildModelGroup(parsedData!, selectedPlateId ?? null, filamentColors, studio);
    modelGroupRef = group;
    sceneRef.add(group);

    // Get bounding box to position model
    const box = new THREE.Box3().setFromObject(group);
    if (box.isEmpty()) {
      error = $t('modelViewer.errors.noMeshes');
      loading = false;
      return;
    }
    const center = box.getCenter(new THREE.Vector3());

    // Always place models on the build plate (Y=0)
    group.position.y = -box.min.y;

    const selectedPlateBounds =
      !isStlModel && selectedPlateId != null && parsedData!.buildItems.length > 0
        ? parsedData!.plateBounds.get(selectedPlateId)
        : undefined;
    const selectedPlateOffset =
      !isStlModel && selectedPlateId != null ? parsedData!.plateOffsets.get(selectedPlateId) : undefined;
    // Orca centers standalone STL imports even without --arrange. The
    // arrangement choice preserves saved placement only for project formats.
    const shouldCenterOnPlate =
      isStlModel ||
      (centerOnBed ??
        (parsedData!.buildItems.length === 0 ||
          (selectedPlateId != null && !selectedPlateBounds && !selectedPlateOffset)));
    const centerOffsetX = shouldCenterOnPlate ? -center.x : 0;
    const centerOffsetZ = shouldCenterOnPlate ? -center.z : 0;

    let plateOffsetX = 0;
    let plateOffsetZ = 0;
    if (!isStlModel && selectedPlateId != null && parsedData!.buildItems.length > 0 && selectedPlateBounds) {
      const plateBox = new THREE.Box3().setFromObject(group);
      plateOffsetX = plateBox.min.x - selectedPlateBounds.minX;
      plateOffsetZ = plateBox.min.z - selectedPlateBounds.minY;
    }

    const plateCenterX = showBuildPlate ? (buildVolume.origin?.[0] ?? 0) + buildVolume.x / 2 : 0;
    const plateCenterZ = showBuildPlate ? (buildVolume.origin?.[1] ?? 0) + buildVolume.y / 2 : 0;

    if (compact || centerOnBed === true) {
      group.position.x = plateCenterX - center.x;
      group.position.z = plateCenterZ - center.z;
    } else if (
      !isStlModel &&
      selectedPlateId != null &&
      parsedData!.buildItems.length > 0 &&
      selectedPlateBounds
    ) {
      group.position.x = centerOffsetX - plateOffsetX;
      group.position.z = centerOffsetZ - plateOffsetZ;
    } else if (!isStlModel && selectedPlateId != null && selectedPlateOffset) {
      group.position.x = centerOffsetX + (plateCenterX - selectedPlateOffset.offsetX);
      group.position.z = centerOffsetZ + (plateCenterZ - selectedPlateOffset.offsetY);
    } else if (shouldCenterOnPlate) {
      group.position.x = centerOffsetX + plateCenterX;
      group.position.z = centerOffsetZ + plateCenterZ;
    } else {
      group.position.x = centerOffsetX;
      group.position.z = centerOffsetZ;
    }

    if (plateRef) {
      plateRef.position.x = plateCenterX;
      plateRef.position.z = plateCenterZ;
    }

    if (gridRef) {
      gridRef.position.x = plateCenterX;
      gridRef.position.z = plateCenterZ;
    }

    // Only the compact display plate follows the object size. Keep the
    // real bed dimensions and slicer placement in the full viewer.
    if (compact && plateRef && gridRef) {
      const size = box.getSize(new THREE.Vector3());
      const side = Math.max(size.x * 1.35, size.z * 1.35, size.y * 1.45, 1);
      plateRef.scale.set(side / buildVolume.x, side / buildVolume.y, side / 180);
      plateRef.position.y = -1.6 * side / 180;
      gridRef.scale.setScalar(side / Math.max(buildVolume.x, buildVolume.y));
    }
    if (studio) {
      let framedPlate: number | null | undefined;
      const parts = group.children.map(part => ({ part, center: part.position.clone() }));
      // Apply edits to the existing meshes, keeping the camera and GPU buffers.
      $effect(() => {
        const byId = new Map(edits?.map(edit => [edit.id, edit]));
        for (const { part, center } of parts) {
          const edit = isStlModel ? edits?.[0] : byId.get(part.name);
          part.visible = edit?.visible ?? true;
          part.position.copy(center);
          part.rotation.set(0, 0, 0);
          part.scale.setScalar(1);
          if (!edit) continue;
          const { position, rotation, scale } = edit.transform;
          // STLLoader's X rotation maps Y to -Z. The project parser swaps Y and Z.
          const sign = isStlModel ? -1 : 1;
          part.position.x += position[0];
          part.position.y += position[2];
          part.position.z += sign * position[1];
          const radians = THREE.MathUtils.degToRad;
          part.rotation.set(-sign * radians(rotation[0]), -sign * radians(rotation[2]), -radians(rotation[1]), 'YZX');
          part.scale.set(scale[0], scale[2], scale[1]);
        }
        if (framedPlate !== selectedPlateId) {
          framedPlate = selectedPlateId;
          fitModel();
        }
      });
    } else {
      fitModel();
    }
    loading = false;
  });

  const resetView = () => fitModel();

  const zoom = (factor: number) => {
    if (cameraRef) {
      if (controlsRef)
        cameraRef.position.sub(controlsRef.target).multiplyScalar(factor).add(controlsRef.target);
    }
  };
</script>

<div class={`relative ${className}`}>
  <div bind:this={containerRef} class="w-full h-full min-h-0"></div>

  {#if loading}<div class="absolute inset-0 flex items-center justify-center bg-bambu-dark/80">
      <Loader2 class="w-8 h-8 text-bambu-green animate-spin" />
    </div>{/if}

  {#if error && fallback}{@render fallback()}{:else if error}<div class="absolute inset-0 flex items-center justify-center bg-bambu-dark/80">
      <p class="text-red-400">{error}</p>
    </div>{/if}

  {#if !compact && !loading && !error}<div class="absolute bottom-4 right-4 flex gap-2">
      <Button variant="secondary" size="sm" onclick={() => zoom(0.8)} aria-label={$t('modelViewer.zoomIn')}>
        <ZoomIn class="lucide-zoom-in w-4 h-4" />
      </Button>
      <Button variant="secondary" size="sm" onclick={() => zoom(1.25)} aria-label={$t('modelViewer.zoomOut')}>
        <ZoomOut class="w-4 h-4" />
      </Button>
      <Button variant="secondary" size="sm" onclick={resetView} aria-label={$t('modelViewer.resetView')}>
        <RotateCcw class="w-4 h-4" />
      </Button>
    </div>{/if}
</div>
