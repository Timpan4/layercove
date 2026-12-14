import { Matrix4, Raycaster, Vector3 } from 'three';
import { expect, it } from 'vitest';
import { buildModelGroup, disposeGroup } from '../../svelte/pages/files/modelGeometry';

it('shows the outside of an upward-facing 3MF surface from above the plate', () => {
  const mesh = { vertices: [0, 0, 0, 10, 0, 0, 0, 10, 0], triangles: [0, 1, 2], extruder: 0 };
  const group = buildModelGroup({
    objects: new Map([['2', { id: '2', meshes: [mesh], defaultExtruder: 0 }]]),
    buildItems: [{ objectId: '2', plateId: 1, transform: new Matrix4() }],
    plateBounds: new Map(),
    plateOffsets: new Map(),
  }, 1, undefined, true);
  group.updateMatrixWorld();
  const ray = new Raycaster(new Vector3(2, 5, 2), new Vector3(0, -1, 0));
  expect(ray.intersectObject(group)).toHaveLength(1);
  disposeGroup(group);
});
