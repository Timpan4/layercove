// A native dialog traps focus and handles Escape. Keep the surrounding page's
// document-level keyboard handlers from also acting on the same keystroke.
export function modal(node: HTMLDialogElement) {
  function handleKey(event: KeyboardEvent) {
    if (event.key === 'Escape' || event.key === 'Tab') event.stopPropagation();
  }
  node.addEventListener('keydown', handleKey);
  node.showModal();
  return {
    destroy() {
      node.removeEventListener('keydown', handleKey);
      if (node.open) node.close();
    },
  };
}
