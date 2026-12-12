<script lang="ts">
  import { onMount, type Snippet } from 'svelte';

  let {
    label,
    children,
    close,
    class: classes = '',
  }: {
    label: string;
    children: Snippet;
    close: () => void;
    class?: string;
  } = $props();
  let panel = $state<HTMLDivElement>();

  onMount(() => {
    if (!panel) return;
    const dialog = panel;
    const focusable = () =>
      Array.from(
        dialog.querySelectorAll<HTMLElement>(
          'a[href],button:not(:disabled),input:not(:disabled):not([hidden]),textarea:not(:disabled),select:not(:disabled),[tabindex="0"]',
        ),
      );
    const previous = document.activeElement;
    (focusable()[0] ?? dialog).focus();
    function keydown(event: KeyboardEvent) {
      if (event.key === 'Escape') {
        event.preventDefault();
        event.stopImmediatePropagation();
        close();
      } else if (event.key === 'Tab') {
        const elements = focusable();
        const first = elements[0] ?? dialog;
        const last = elements.at(-1) ?? dialog;
        if (
          document.activeElement === (event.shiftKey ? first : last) ||
          !dialog.contains(document.activeElement)
        ) {
          event.preventDefault();
          (event.shiftKey ? last : first).focus();
        }
      }
    }
    window.addEventListener('keydown', keydown, true);
    return () => {
      window.removeEventListener('keydown', keydown, true);
      if (previous instanceof HTMLElement && previous.isConnected) previous.focus();
    };
  });
</script>

<div
  class="fixed inset-0 bg-black/70 flex items-center justify-center z-[100] p-4"
  role="presentation"
  onclick={(event) => {
    if (event.target === event.currentTarget) close();
  }}
>
  <div
    bind:this={panel}
    role="dialog"
    aria-modal="true"
    aria-label={label}
    tabindex="-1"
    class={[
      'w-full max-w-md bg-bambu-dark-secondary rounded-xl border border-bambu-dark-tertiary card-shadow max-h-full overflow-auto',
      classes,
    ]}
  >
    {@render children()}
  </div>
</div>
