import { type InventorySpool } from '../../../api/client';
import { type PrinterWithCalibrations } from '../../../components/spool-form/types';
import { type InventorySource } from './inventoryData';

export type TabId = 'filament' | 'pa-profile';

export const CLEAR_TAG_PAYLOAD = { tag_uid: null, tray_uuid: null, tag_type: null, data_origin: null };

export type SpoolFormMode = 'create' | 'edit' | 'copy';

export interface SpoolFormModalProps {
  isOpen: boolean;
  onClose: () => void;
  spool?: InventorySpool | null;
  mode: SpoolFormMode;
  printersWithCalibrations?: PrinterWithCalibrations[];
  currencySymbol: string;
  onSpoolsCreated?: (spools: InventorySpool[]) => void;
  /** Inventory backend that owns CRUD, assignment, and query identities. */
  source?: InventorySource;
}
