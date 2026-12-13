interface Options {
  close: () => void;
  busy?: boolean;
  returnFocusTo?: HTMLElement | null;
}

const stack: HTMLElement[] = [];
const controls =
  'button:enabled, [href], input:enabled, select:enabled, textarea:enabled, [tabindex]:not([tabindex="-1"])';

// Only the foremost dialog handles keyboard events, including nested confirmations.
export function dialog(node: HTMLElement, options: Options) {
  const previous = options.returnFocusTo ?? document.activeElement;
  stack.push(node);
  const candidates = () =>
    Array.from(node.querySelectorAll<HTMLElement>(controls)).filter(
      (el) => el.tabIndex >= 0 && el.getClientRects().length > 0,
    );
  (node.querySelector<HTMLElement>('[data-initial-focus]') ?? candidates()[0] ?? node).focus();
  function keydown(event: KeyboardEvent) {
    if (stack.at(-1) !== node || event.defaultPrevented) return;
    if (event.key === 'Escape') {
      event.preventDefault();
      if (!options.busy) options.close();
    }
    if (event.key !== 'Tab') return;
    const items = candidates();
    const first = items.at(0) ?? node;
    const last = items.at(-1) ?? node;
    const current = document.activeElement;
    if (!node.contains(current) || current === node || current === (event.shiftKey ? first : last)) {
      event.preventDefault();
      (event.shiftKey ? last : first).focus();
    }
  }
  document.addEventListener('keydown', keydown);
  return {
    update(next: Options) {
      options = next;
    },
    destroy() {
      document.removeEventListener('keydown', keydown);
      const top = stack.at(-1) === node;
      stack.splice(stack.indexOf(node), 1);
      if (top && previous instanceof HTMLElement && previous.isConnected) previous.focus();
    },
  };
}
