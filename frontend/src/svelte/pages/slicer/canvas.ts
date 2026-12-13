import { Maximize2, Move, RotateCw } from '@lucide/svelte';
import { type Snippet } from 'svelte';

export type SlicerTool = 'move' | 'rotate' | 'scale' | 'lay-flat' | 'arrange';

export type SlicerTransform = { x: number; y: number; z: number };

export type SlicerCanvasObject = { id: string; name: string; hidden: boolean; locked: boolean };

export type SlicerPlate = { index: number; name: string; objectCount: number };

export interface SlicerCanvasWorkspaceProps {
  inert?: boolean;
  mode: 'prepare' | 'preview';
  tool: SlicerTool;
  supportsObjectState?: boolean;
  onToolChange: (tool: SlicerTool) => void;
  selectedObject?: SlicerCanvasObject;
  transform: SlicerTransform;
  onTransformChange: (axis: keyof SlicerTransform, value: number) => void;
  onLayFlat: () => void;
  onArrange: () => void;
  plates: SlicerPlate[];
  selectedPlate: number;
  onPlateChange: (index: number) => void;
  modelViewer?: Snippet;
  gcodeViewer?: Snippet;
  children?: Snippet;
}

export const tools: Array<{ id: SlicerTool; label: string; icon: typeof Maximize2 }> = [
  { id: 'move', label: 'Move', icon: Move },
  { id: 'rotate', label: 'Rotate', icon: RotateCw },
  { id: 'scale', label: 'Scale', icon: Maximize2 },
];
