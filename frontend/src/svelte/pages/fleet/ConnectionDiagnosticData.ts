export type Connection = {
  ip_address: string;
  serial_number?: string;
  access_code?: string;
};
export type ConnectionDiagnosticModalProps = {
  onClose: () => void;
  printerName?: string | null;
} & (
  | {
      printerId: number;
    }
  | {
      connection: Connection;
    }
);
