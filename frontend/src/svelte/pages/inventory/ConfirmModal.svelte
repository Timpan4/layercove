<script lang="ts">
  import { dismissOutside } from './dialog';
  import { AlertTriangle, Loader2 } from '@lucide/svelte';
  import Card from './Card.svelte';
  import CardContent from './CardContent.svelte';
  import Button from '../../Button.svelte';
  import { onMount, type Snippet } from 'svelte';
  import { t as translations } from '../../i18n';

  interface ConfirmModalProps {
    title: string;
    message: string;
    confirmText?: string;
    cancelText?: string;
    cancelVariant?: 'primary' | 'secondary' | 'danger' | 'ghost';
    cardClassName?: string;
    // Tailwind z-index utility applied to the fixed overlay. Defaults to
    // ``z-50``. Use a higher value (e.g. ``z-[110]``) when this confirm
    // dialog is rendered from inside another modal that uses ``z-[100]`` —
    // without it the confirm dialog sits behind its parent (#1336 follow-up).
    overlayZIndex?: string;
    variant?: 'danger' | 'warning' | 'default';
    isLoading?: boolean;
    loadingText?: string;
    // Disable the confirm button without a loading spinner. Used when an
    // external precondition forbids the action (e.g. #1734 — a related queue
    // item is mid-print, so the archive delete must be blocked at the UI
    // layer too even though the backend will 409 anyway).
    confirmDisabled?: boolean;
    // Optional extra content rendered between the message and the buttons —
    // used for opt-in checkboxes (e.g. the "Also remove from statistics"
    // toggle in the archive delete confirmation, #1343).
    children?: Snippet;
    onConfirm: () => void;
    onCancel: () => void;
  }
  let {
    title,
    message,
    confirmText,
    cancelText,
    cancelVariant,
    cardClassName,
    overlayZIndex,
    variant = 'default',
    isLoading = false,
    loadingText,
    confirmDisabled = false,
    children,
    onConfirm,
    onCancel,
  }: ConfirmModalProps = $props();
  let dialogRef = $state.raw<HTMLDivElement | null>(null);
  let previousFocusRef = $state.raw<HTMLElement | null>(null);
  const t = $derived($translations);
  const resolvedConfirmText = $derived(confirmText ?? t('common.confirm'));
  const resolvedCancelText = $derived(cancelText ?? t('common.cancel'));
  const resolvedLoadingText = $derived(loadingText ?? t('common.loading'));
  // Close on Escape key (but not while loading)
  $effect(() => {
    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape' && !isLoading) onCancel();
    };
    window.addEventListener('keydown', handleKeyDown);
    return () => window.removeEventListener('keydown', handleKeyDown);
  });
  $effect(() => {
    if (isLoading) dialogRef?.focus();
  });
  onMount(() => {
    previousFocusRef = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    const dialog = dialogRef;
    const getFocusable = () =>
      Array.from(
        dialog?.querySelectorAll<HTMLElement>(
          'button:not([disabled]), [href], input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])',
        ) ?? [],
      );
    (getFocusable()[0] ?? dialog)?.focus();

    const trapFocus = (event: KeyboardEvent) => {
      if (event.key !== 'Tab') return;
      const focusable = getFocusable();
      if (isLoading || focusable.length === 0) {
        dialog?.focus();
        event.preventDefault();
        return;
      }
      const first = focusable[0];
      const last = focusable[focusable.length - 1];
      if (event.shiftKey && (document.activeElement === dialog || document.activeElement === first || !dialog?.contains(document.activeElement))) {
        event.preventDefault();
        last.focus();
      } else if (!event.shiftKey && document.activeElement === last) {
        event.preventDefault();
        first.focus();
      }
    };
    dialog?.addEventListener('keydown', trapFocus);
    return () => {
      dialog?.removeEventListener('keydown', trapFocus);
      previousFocusRef?.focus();
    };
  });
  const variantStyles = $derived({
    danger: {
      icon: 'text-red-600 dark:text-red-400',
      button: 'bg-red-500 hover:bg-red-600',
    },
    warning: {
      icon: 'text-yellow-600 dark:text-yellow-400',
      button: 'bg-yellow-500 hover:bg-yellow-600 text-black',
    },
    default: {
      icon: 'text-bambu-green',
      button: 'bg-bambu-green hover:bg-bambu-green-dark',
    },
  });
  const styles = $derived(variantStyles[variant]);
</script>

<div
  class={`fixed inset-0 bg-black/50 flex items-center justify-center p-4 ${overlayZIndex ?? 'z-50'}`}
  bind:this={dialogRef}
  use:dismissOutside={isLoading ? undefined : onCancel}
  role="dialog"
  aria-modal="true"
  aria-label={title}
  tabindex={-1}
>
  <Card className={`w-full max-w-md ${cardClassName ?? ''}`} onclick={(e: MouseEvent) => e.stopPropagation()}>
    <CardContent className="p-6">
      <div class="flex items-start gap-4">
        <div class={`p-2 rounded-full bg-bambu-dark ${styles.icon}`}>
          <AlertTriangle class="w-6 h-6" />
        </div>
        <div class="flex-1">
          <h3 class="text-lg font-semibold text-white mb-2">{title}</h3>
          <p class="text-bambu-gray text-sm whitespace-pre-line">{message}</p>
          {#if children}<div class="mt-4">{@render children()}</div>{/if}
        </div>
      </div>
      <div class="flex gap-3 mt-6">
        <Button variant={cancelVariant ?? 'secondary'} onclick={onCancel} class="flex-1" disabled={isLoading}>
          {resolvedCancelText}
        </Button>
        <Button onclick={onConfirm} class={`flex-1 ${styles.button}`} disabled={isLoading || confirmDisabled}>
          {#if isLoading}
            <Loader2 class="w-4 h-4 mr-2 animate-spin" />
            {resolvedLoadingText}
          {:else}{resolvedConfirmText}{/if}
        </Button>
      </div>
    </CardContent>
  </Card>
</div>
