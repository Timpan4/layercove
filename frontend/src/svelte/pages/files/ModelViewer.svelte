<script lang="ts">
  import { Loader2, RotateCcw, ZoomIn, ZoomOut } from '@lucide/svelte';
  import { t } from '../../i18n';
  import Button from '../../Button.svelte';
  import * as THREE from 'three';
  import { OrbitControls } from 'three/examples/jsm/controls/OrbitControls.js';
  import { STLLoader } from 'three/examples/jsm/loaders/STLLoader.js';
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

  interface ModelViewerProps {
    url: string;
    fileType?: string;
    buildVolume?: BuildVolume;
    showBuildPlate?: boolean;
    filamentColors?: string[];
    selectedPlateId?: number | null;
    centerOnBed?: boolean;
    className?: string;
  }
  let {
    url,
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
    const sphere = bounds.getBoundingSphere(new THREE.Sphere());
    if (sphere.radius <= 0) return;
    const verticalHalfFov = THREE.MathUtils.degToRad(camera.fov / 2);
    const horizontalHalfFov = Math.atan(Math.tan(verticalHalfFov) * camera.aspect);
    const fitDistance = sphere.radius / Math.sin(Math.min(verticalHalfFov, horizontalHalfFov));
    const distance = resetDirection
      ? fitDistance
      : Math.max(fitDistance, camera.position.distanceTo(controls.target));
    const direction = resetDirection
      ? new THREE.Vector3(0.7, 0.5, 0.7).normalize()
      : camera.position.clone().sub(controls.target).normalize();
    camera.position.copy(sphere.center).addScaledVector(direction, distance);
    controls.target.copy(sphere.center);
    controls.update();
  }
  $effect(() => {
    if (!containerRef) return;

    const container = containerRef;
    const width = container.clientWidth;
    const height = container.clientHeight;

    // Scene
    const scene = new THREE.Scene();
    scene.background = new THREE.Color(0x1a1a1a);
    sceneRef = scene;

    // Camera
    const camera = new THREE.PerspectiveCamera(45, width / height, 0.1, 10000);
    camera.position.set(150, 150, 150);
    cameraRef = camera;

    // Renderer
    let renderer: THREE.WebGLRenderer;
    try {
      renderer = new THREE.WebGLRenderer({ antialias: true });
    } catch (err) {
      error = err instanceof Error ? err.message : $t('modelViewer.errors.failedToLoad');
      loading = false;
      return;
    }
    renderer.setSize(width, height);
    renderer.setPixelRatio(window.devicePixelRatio);
    container.appendChild(renderer.domElement);

    // Controls
    const controls = new OrbitControls(camera, renderer.domElement);
    controls.enableDamping = true;
    controls.dampingFactor = 0.05;
    controlsRef = controls;

    // Lights
    const ambientLight = new THREE.AmbientLight(0xffffff, 0.6);
    scene.add(ambientLight);

    const directionalLight = new THREE.DirectionalLight(0xffffff, 0.8);
    directionalLight.position.set(100, 100, 100);
    scene.add(directionalLight);

    const directionalLight2 = new THREE.DirectionalLight(0xffffff, 0.4);
    directionalLight2.position.set(-100, 50, -100);
    scene.add(directionalLight2);

    // Grid - use the larger dimension for the grid size
    const gridSize = Math.max(buildVolume.x, buildVolume.y);
    const gridDivisions = Math.ceil(gridSize / 16);
    const gridHelper = new THREE.GridHelper(gridSize, gridDivisions, 0x444444, 0x333333);
    gridHelper.visible = showBuildPlate;
    scene.add(gridHelper);
    gridRef = gridHelper;

    // Build plate indicator
    const plateGeometry = buildVolume.outline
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
    const plateMaterial = new THREE.MeshBasicMaterial({
      color: 0x00ae42,
      transparent: true,
      opacity: 0.15,
      side: THREE.DoubleSide,
    });
    const plate = new THREE.Mesh(plateGeometry, plateMaterial);
    plate.visible = showBuildPlate;
    plate.rotation.x = -Math.PI / 2;
    plate.position.y = -0.5; // Slightly below Y=0 so models sit on top
    scene.add(plate);
    plateRef = plate;

    // Animation loop - keep it simple for reliability
    let animationId: number;
    const animate = () => {
      animationId = requestAnimationFrame(animate);
      controls.update();
      renderer.render(scene, camera);
    };
    animate();

    loading = true;
    error = null;
    parsedData = null;
    stlGeometry = null;
    const controller = new AbortController();
    const { signal } = controller;
    const normalizedType = (fileType || url.split('?')[0].split('.').pop() || '').toLowerCase();
    const target = url;
    async function loadModel() {
      try {
        if (!['stl', '3mf', 'gcode.3mf'].includes(normalizedType))
          throw new Error($t('modelViewer.errors.unsupportedFormat'));
        const token = getAuthToken();
        const response = await fetch(target, {
          signal,
          headers: token ? { Authorization: 'Bearer ' + token } : {},
        });
        if (!response.ok) throw new Error($t('modelViewer.errors.failedToLoad'));
        const buffer = await response.arrayBuffer();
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
    void loadModel();
    // Handle resize (window + container)
    const handleResize = () => {
      if (!container) return;
      const w = container.clientWidth;
      const h = container.clientHeight;
      if (w === 0 || h === 0) return;
      camera.aspect = w / h;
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
      controls.dispose();
      if (modelGroupRef) disposeGroup(modelGroupRef);
      gridHelper.dispose();
      plateGeometry.dispose();
      plateMaterial.dispose();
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
          const materialColor = filamentColors?.[0] || '#00ae42';
          const material = new THREE.MeshPhongMaterial({
            color: new THREE.Color(materialColor),
            shininess: 30,
          });
          const mesh = new THREE.Mesh(stlGeometry!, material);
          const stlGroup = new THREE.Group();
          stlGroup.add(mesh);
          return stlGroup;
        })()
      : buildModelGroup(parsedData!, selectedPlateId ?? null, filamentColors);
    modelGroupRef = group;
    sceneRef.add(group);

    // Get bounding box to position model
    const box = new THREE.Box3().setFromObject(group);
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

    if (centerOnBed === true) {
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

    fitModel();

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

  {#if error}<div class="absolute inset-0 flex items-center justify-center bg-bambu-dark/80">
      <p class="text-red-400">{error}</p>
    </div>{/if}

  {#if !loading && !error}<div class="absolute bottom-4 right-4 flex gap-2">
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
