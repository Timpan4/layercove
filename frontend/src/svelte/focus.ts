// A confirmation can open above an existing modal or a mobile drawer.
// Only the front layer may claim Escape and Tab.
const panels: HTMLElement[] = [];

export function containFocus(panel: HTMLElement, close: () => void, opener?: HTMLElement) {
  const previous = opener ?? document.activeElement;
  const focusable = () => Array.from(panel.querySelectorAll<HTMLElement>(
    'a[href],button,input:not([type="hidden"]),textarea,select,[tabindex="0"]',
  )).filter((node) => !node.matches(':disabled,[tabindex="-1"]') && !node.closest('[inert],[hidden]'));
  const focusFirst = () => (focusable()[0] ?? panel).focus();
  panels.push(panel);
  focusFirst();

  function keydown(event: KeyboardEvent) {
    if (panels.at(-1) !== panel || event.defaultPrevented) return;
    if (event.key === 'Escape') {
      event.preventDefault();
      event.stopImmediatePropagation();
      close();
    } else if (event.key === 'Tab') {
      const elements = focusable();
      const first = elements[0] ?? panel;
      const last = elements.at(-1) ?? panel;
      if (document.activeElement === (event.shiftKey ? first : last)
        || !elements.includes(document.activeElement as HTMLElement)) {
        event.preventDefault();
        (event.shiftKey ? last : first).focus();
      }
    }
  }

  window.addEventListener('keydown', keydown, true);
  return () => {
    window.removeEventListener('keydown', keydown, true);
    const front = panels.at(-1) === panel;
    const index = panels.indexOf(panel);
    if (index >= 0) panels.splice(index, 1);
    if (front && previous instanceof HTMLElement && previous.isConnected) previous.focus();
  };
}
