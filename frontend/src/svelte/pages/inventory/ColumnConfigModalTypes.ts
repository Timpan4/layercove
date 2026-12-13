export interface ColumnConfig {
  id: string;
  label: string;
  visible: boolean;
}

export interface ColumnConfigModalProps {
  isOpen: boolean;
  onClose: () => void;
  columns: ColumnConfig[];
  defaultColumns: ColumnConfig[];
  onSave: (columns: ColumnConfig[]) => void;
}
