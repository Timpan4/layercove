export type PreviewMode = 'prepare' | 'preview';

export interface SlicerTopBarProps {
  backLabel: string;
  onBack: () => void;
  mode: PreviewMode;
  onModeChange: (mode: PreviewMode) => void;
  title: string;
  canUndo?: boolean;
  canRedo?: boolean;
  onUndo?: () => void;
  onRedo?: () => void;
}
