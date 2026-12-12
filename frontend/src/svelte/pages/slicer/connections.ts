import { type OrcaOAuthProvider } from '../../../api/client';

export interface ConnectFlowProps {
  mode: 'picker' | 'paste' | 'password';
  authUrl: string | null;
  pastedUrl: string;
  setPastedUrl: (v: string) => void;
  pasteError: string | null;
  passwordEmail: string;
  setPasswordEmail: (v: string) => void;
  passwordValue: string;
  setPasswordValue: (v: string) => void;
  passwordError: string | null;
  onPickProvider: (provider: OrcaOAuthProvider) => void;
  onPickPassword: () => void;
  onSubmitPaste: (e: SubmitEvent) => void;
  onSubmitPassword: (e: SubmitEvent) => void;
  onBack: () => void;
  isStarting: boolean;
  isFinishing: boolean;
  isPasswordLoading: boolean;
  canManage: boolean;
  t: (key: string, opts?: Record<string, string>) => string;
}
