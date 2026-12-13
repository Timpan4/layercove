import { type SlicerBedIssue } from '../../../utils/slicerBed';

export interface Props {
  profileName: string | undefined;
  revisionId: number | undefined;
  loading: boolean;
  failed: boolean;
  issue: SlicerBedIssue | null;
  parentIssue?: 'missing_parent' | 'ambiguous_parent' | 'inheritance_cycle' | null;
  onRetry: () => void;
}
