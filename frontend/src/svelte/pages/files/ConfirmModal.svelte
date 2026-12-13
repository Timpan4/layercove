<script lang="ts">
  import { t } from '../../i18n';
  import { AlertTriangle, Loader2 } from '@lucide/svelte';
  import Button from '../../Button.svelte';
  import { dialog } from './dialog';
  import type { Snippet } from 'svelte';
  interface ConfirmModalProps {
    title: string;
    message: string;
    confirmText?: string;
    cancelText?: string;
    cancelVariant?: 'primary' | 'secondary' | 'danger' | 'ghost';
    cardClassName?: string;

    overlayZIndex?: string;
    variant?: 'danger' | 'warning' | 'default';
    isLoading?: boolean;
    loadingText?: string;

    confirmDisabled?: boolean;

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
  const resolvedConfirmText = $derived(confirmText ?? $t('common.confirm'));
  const resolvedCancelText = $derived(cancelText ?? $t('common.cancel'));
  const resolvedLoadingText = $derived(loadingText ?? $t('common.loading'));
  const variantStyles = {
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
  };
  const styles = $derived(variantStyles[variant]);
</script>

<div
  class={`fixed inset-0 bg-black/50 flex items-center justify-center p-4 ${overlayZIndex ?? 'z-50'}`}
  use:dialog={{ close: onCancel, busy: isLoading }}
  onpointerup={(event) => {
    if (!isLoading && event.target === event.currentTarget) onCancel();
  }}
  role="dialog"
  aria-modal="true"
  aria-label={title}
  tabindex={-1}
>
  <div
    class={`bg-bambu-dark-secondary rounded-xl border border-bambu-dark-tertiary card-shadow w-full max-w-md ${cardClassName ?? ''}`}
  >
    <div class="p-6">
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
    </div>
  </div>
</div>
