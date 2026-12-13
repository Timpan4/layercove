<script lang="ts">
  import { AlertTriangle, Loader2 } from '@lucide/svelte';
  import { t } from '../../i18n';
  import { onMount } from 'svelte';
  import { type ConfirmModalProps } from './confirm';
  import Button from '../../Button.svelte';
  import Card from './Card.svelte';
  import CardContent from './CardContent.svelte';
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
  let dialogRef = $state<HTMLDivElement>();
  let previousFocusRef: HTMLElement | null = null;
  const resolvedConfirmText = $derived(confirmText ?? $t('common.confirm'));
  const resolvedCancelText = $derived(cancelText ?? $t('common.cancel'));
  const resolvedLoadingText = $derived(loadingText ?? $t('common.loading'));
  // Close on Escape key (but not while loading)
  $effect(() => {
    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape' && !isLoading) onCancel();
    };
    window.addEventListener('keydown', handleKeyDown);
    return () => window.removeEventListener('keydown', handleKeyDown);
  });
  $effect(() => {
    if (isLoading || (confirmDisabled && document.activeElement?.matches(':disabled'))) dialogRef?.focus();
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
      if (focusable.length === 0) {
        event.preventDefault();
        dialog?.focus();
        return;
      }
      const first = focusable[0];
      const last = focusable[focusable.length - 1];
      if (event.shiftKey && (document.activeElement === first || !dialog?.contains(document.activeElement))) {
        event.preventDefault();
        last.focus();
      } else if (!event.shiftKey && (document.activeElement === last || !dialog?.contains(document.activeElement))) {
        event.preventDefault();
        first.focus();
      }
    };
    document.addEventListener('keydown', trapFocus);
    return () => {
      document.removeEventListener('keydown', trapFocus);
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
  onpointerdown={(event) => {
    if (!isLoading && event.target === event.currentTarget) onCancel();
  }}
  role="dialog"
  aria-modal="true"
  aria-label={title}
  tabindex={-1}
>
  <Card className={`w-full max-w-md ${cardClassName ?? ''}`}>
    <CardContent className="p-6">
      <div class="flex items-start gap-4">
        <div class={`p-2 rounded-full bg-bambu-dark ${styles.icon}`}><AlertTriangle class="w-6 h-6" /></div>
        <div class="flex-1">
          <h3 class="text-lg font-semibold text-white mb-2">{title}</h3>
          <p class="text-bambu-gray text-sm whitespace-pre-line">{message}</p>
          {#if children}
            <div class="mt-4">{@render children?.()}</div>
          {/if}
        </div>
      </div>
      <div class="flex gap-3 mt-6">
        <Button variant={cancelVariant ?? 'secondary'} onclick={onCancel} class="flex-1" disabled={isLoading}>
          {resolvedCancelText}
        </Button>
        <Button onclick={onConfirm} class={`flex-1 ${styles.button}`} disabled={isLoading || confirmDisabled}>
          {#if isLoading}
            <Loader2 class="w-4 h-4 mr-2 animate-spin" /> {resolvedLoadingText}
          {:else}
            {resolvedConfirmText}
          {/if}
        </Button>
      </div>
    </CardContent>
  </Card>
</div>
