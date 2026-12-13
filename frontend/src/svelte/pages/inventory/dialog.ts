/** Only dismiss on the backdrop. Clicks within the dialog can still bubble. */
export function dismissOutside(node: HTMLElement, dismiss: (() => void) | undefined) {
  function handleClick(event: MouseEvent) {
    if (event.target === node) dismiss?.();
  }
  node.addEventListener('click', handleClick);
  return {
    update(next: typeof dismiss) {
      dismiss = next;
    },
    destroy() {
      node.removeEventListener('click', handleClick);
    },
  };
}
