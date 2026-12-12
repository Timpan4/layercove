import { type Snippet } from 'svelte';

export interface CollapsibleProps {
  summary: Snippet;
  children: Snippet;
  defaultOpen?: boolean;
  className?: string;
  summaryClassName?: string;
  /** When provided, the component is controlled — parent owns the open state. */
  open?: boolean;
  /** Called when the user clicks the toggle. Use with `open` for controlled mode. */
  onToggle?: (open: boolean) => void;
}
