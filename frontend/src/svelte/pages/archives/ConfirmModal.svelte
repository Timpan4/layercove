<script lang="ts">
  import { Loader2, AlertTriangle } from '@lucide/svelte';
  import { t } from '../../i18n';
  import Button from '../../Button.svelte';
  import Dialog from './Dialog.svelte';
  import type { Snippet } from 'svelte';

  let {
    title,
    message,
    confirmText,
    cancelText,
    onCancel,
    onConfirm,
    confirmDisabled = false,
    variant = 'default',
    isLoading = false,
    loadingText,
    children,
    cancelVariant,
    cardClassName,
  }: {
    title: string;
    message: string;
    confirmText?: string;
    cancelText?: string;
    onCancel: () => void;
    onConfirm: () => void;
    confirmDisabled?: boolean;
    variant?: 'danger' | 'warning' | 'default';
    isLoading?: boolean;
    loadingText?: string;
    children?: Snippet;
    cancelVariant?: 'primary' | 'secondary' | 'danger' | 'ghost';
    cardClassName?: string;
  } = $props();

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

<Dialog
  label={title}
  onClose={() => {
    if (!isLoading) onCancel();
  }}
>
  <div
    class={`bg-bambu-dark-secondary rounded-xl border border-bambu-dark-tertiary card-shadow w-full max-w-md ${cardClassName ?? ''}`}
  >
    <div class="p-6">
      <div class="flex items-start gap-4">
        <div class={`p-2 rounded-full bg-bambu-dark ${styles.icon}`}><AlertTriangle class="w-6 h-6" /></div>
        <div class="flex-1">
          <h3 class="text-lg font-semibold text-white mb-2">{title}</h3>
          <p class="text-bambu-gray text-sm whitespace-pre-line">{message}</p>
          {#if children}
            <div class="mt-4">{@render children()}</div>
          {/if}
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
          {:else}
            {resolvedConfirmText}
          {/if}
        </Button>
      </div>
    </div>
  </div>
</Dialog>
