import { autoUpdate, computePosition, flip, offset, shift } from '@floating-ui/dom';

interface Menu {
  trigger: HTMLButtonElement | null;
  close: () => void;
}

// Grid and folder panes scroll independently and clip their contents. Keep the
// popup in the top layer and anchor it to its button as either pane scrolls.
export function actionMenu(node: HTMLElement, { trigger, close }: Menu) {
  if (!trigger) return;
  node.showPopover?.();
  let active = true;
  const stop = autoUpdate(trigger, node, () => {
    void computePosition(trigger, node, {
      strategy: 'fixed',
      placement: 'top-end',
      middleware: [offset(4), flip({ padding: 8 }), shift({ padding: 8, crossAxis: true })],
    })
      .then(({ x, y }) => {
        if (!active) return;
        node.style.left = x + 'px';
        node.style.top = y + 'px';
      })
      .catch(close);
  });
  const commands = () => Array.from(node.querySelectorAll<HTMLButtonElement>('button:enabled'));
  function keydown(event: KeyboardEvent) {
    const items = commands();
    const current = items.findIndex((item) => item === document.activeElement);
    if (event.key === 'Escape') {
      event.preventDefault();
      close();
      trigger?.focus();
    } else if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
      event.preventDefault();
      const direction = event.key === 'ArrowUp' ? -1 : 1;
      items[(current + direction + items.length) % items.length]?.focus();
    }
  }
  function outside(event: Event) {
    if (event.target instanceof Node && !node.contains(event.target) && !trigger?.contains(event.target))
      close();
  }
  function restore() {
    // Give any dialog opened from this short-lived menu a stable return target.
    trigger?.focus({ preventScroll: true });
  }
  node.addEventListener('keydown', keydown);
  node.addEventListener('click', restore);
  document.addEventListener('pointerdown', outside, true);
  document.addEventListener('focusin', outside);
  commands()[0]?.focus({ preventScroll: true });
  return {
    destroy() {
      active = false;
      stop();
      node.removeEventListener('keydown', keydown);
      node.removeEventListener('click', restore);
      document.removeEventListener('pointerdown', outside, true);
      document.removeEventListener('focusin', outside);
    },
  };
}
