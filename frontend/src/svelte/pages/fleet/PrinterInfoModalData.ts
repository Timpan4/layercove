import { type Printer, type PrinterStatus } from '../../../api/client';
export interface PrinterInfoModalProps {
  printer: Printer;
  status?: PrinterStatus;
  totalPrintHours?: number;
  onClose: () => void;
}
