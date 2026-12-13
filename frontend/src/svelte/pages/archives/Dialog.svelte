<script lang="ts">
  import type { Snippet } from 'svelte';

  let {
    label,
    onClose,
    children,
    returnFocusTo,
    class: classes = '',
    onKey,
  }: {
    label: string;
    onClose: () => void;
    children: Snippet;
    returnFocusTo?: HTMLElement | null;
    class?: string;
    onKey?: (key: string) => void;
  } = $props();

  function open(panel: HTMLDialogElement) {
    const opener = returnFocusTo ?? document.activeElement;
    panel.showModal();
    return {
      destroy() {
        panel.close();
        if (opener instanceof HTMLElement && opener.isConnected) opener.focus({ preventScroll: true });
      },
    };
  }

  // Keep Tab in the topmost dialog, including nested image previews.
  function keydown(event: KeyboardEvent) {
    const panel = event.currentTarget;
    if (!(panel instanceof HTMLDialogElement)) return;
    if (event.target instanceof Element && event.target.closest('dialog') !== panel) return;
    if (event.key !== 'Tab') {
      onKey?.(event.key);
      return;
    }
    const controls = Array.from(
      panel.querySelectorAll<HTMLElement>(
        'a[href],button:enabled,input:enabled,textarea:enabled,select:enabled,[contenteditable="true"],[tabindex="0"]',
      ),
    ).filter((el) => el.tabIndex >= 0 && el.getClientRects().length > 0);
    const first = controls[0] ?? panel;
    const last = controls.at(-1) ?? panel;
    if (document.activeElement === panel || document.activeElement === (event.shiftKey ? first : last)) {
      event.preventDefault();
      (event.shiftKey ? last : first).focus();
    }
  }
</script>

<dialog
  use:open
  aria-modal="true"
  aria-label={label}
  class="fixed inset-0 w-full h-full max-w-none max-h-none m-0 bg-transparent text-inherit overflow-hidden backdrop:bg-black/70"
  oncancel={(event) => {
    event.preventDefault();
    event.stopPropagation();
    onClose();
  }}
  onkeydown={keydown}
>
  <div
    class={['w-full h-full flex items-center justify-center p-4', classes]}
    role="presentation"
    onclick={(event) => {
      event.stopPropagation();
      if (event.target === event.currentTarget) onClose();
    }}
  >
    {@render children()}
  </div>
</dialog>
