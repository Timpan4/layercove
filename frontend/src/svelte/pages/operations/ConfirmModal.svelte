<script lang="ts">
  import { AlertTriangle, Loader2 } from '@lucide/svelte';
  import { t } from '../../i18n';
  import Button from '../../Button.svelte';
  import Modal from '../../Modal.svelte';

  let {
    title,
    message,
    confirmText,
    cancelText,
    onCancel,
    onConfirm,
    variant = 'default',
    cancelVariant = 'secondary',
    cardClassName = '',
    isLoading = false,
  }: {
    title: string;
    message: string;
    confirmText?: string;
    cancelText?: string;
    onCancel: () => void;
    onConfirm: () => void;
    variant?: 'danger' | 'warning' | 'default';
    cancelVariant?: 'primary' | 'secondary';
    cardClassName?: string;
    isLoading?: boolean;
  } = $props();
</script>

<Modal
  label={title}
  close={() => {
    if (!isLoading) onCancel();
  }}
  class={cardClassName}
>
  <div class={['rounded-xl border border-bambu-dark-tertiary p-6', cardClassName]}>
    <div class="flex items-start gap-4">
      <div class="p-2 rounded-full bg-bambu-dark">
        <AlertTriangle
          class={variant === 'danger'
            ? 'text-red-500'
            : variant === 'warning'
              ? 'text-yellow-500'
              : 'text-bambu-green'}
        />
      </div>
      <div>
        <h3 class="text-lg font-semibold text-white mb-2">{title}</h3>
        <p class="text-bambu-gray text-sm whitespace-pre-line">{message}</p>
      </div>
    </div>
    <div class="flex gap-3 mt-6">
      <Button variant={cancelVariant} onclick={onCancel} class="flex-1" disabled={isLoading}>
        {cancelText ?? $t('common.cancel')}
      </Button>
      <Button
        variant={variant === 'danger' ? 'danger' : 'primary'}
        onclick={onConfirm}
        class={['flex-1', variant === 'warning' && 'bg-yellow-500 hover:bg-yellow-600 text-black']}
        disabled={isLoading}
      >
        {#if isLoading}<Loader2 class="w-4 h-4 animate-spin" />{/if}
        {confirmText ?? $t('common.confirm')}
      </Button>
    </div>
  </div>
</Modal>
