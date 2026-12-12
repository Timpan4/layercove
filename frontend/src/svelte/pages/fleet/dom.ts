export function navigate(href: string) {
  history.pushState(null, '', href);
}

export function portal(node: HTMLElement) {
  document.body.appendChild(node);
  return { destroy: () => node.remove() };
}

const unitless = new Set([
  'opacity',
  'zIndex',
  'flex',
  'flexGrow',
  'flexShrink',
  'fontWeight',
  'lineHeight',
  'order',
  'scale',
  'aspectRatio',
  'strokeWidth',
  'gridColumn',
  'gridRow',
]);
export function inlineStyles(values: Record<string, string | number | undefined> | undefined) {
  if (!values) return '';
  return Object.entries(values)
    .flatMap(([name, value]) => {
      if (value === null || value === undefined) return [];
      const key = name.replace(/[A-Z]/g, (letter) => '-' + letter.toLowerCase());
      const suffix = typeof value === 'number' && value !== 0 && !unitless.has(name) ? 'px' : '';
      return [key + ':' + value + suffix];
    })
    .join(';');
}

// Make only a click on the backdrop dismiss a dialog. Controls inside the
// panel keep their own click and keyboard behavior.
export function backdrop(node: HTMLElement, dismiss: (() => void) | undefined) {
  function handle(event: MouseEvent) {
    if (event.target !== node) return;
    event.stopPropagation();
    dismiss?.();
  }
  node.addEventListener('click', handle);
  return {
    update(next: typeof dismiss) {
      dismiss = next;
    },
    destroy() {
      node.removeEventListener('click', handle);
    },
  };
}

// Bubble from focused descendants so an open nested dropdown dismisses first.
export function dismissOnEscape(node: HTMLElement, dismiss: (() => void) | undefined) {
  function handle(event: KeyboardEvent) {
    if (event.key !== 'Escape' || !dismiss) return;
    event.stopPropagation();
    dismiss();
  }
  node.addEventListener('keydown', handle);
  return {
    update(next: typeof dismiss) { dismiss = next; },
    destroy() { node.removeEventListener('keydown', handle); },
  };
}

export function activate(event: KeyboardEvent & { currentTarget: HTMLElement }) {
  if (event.target !== event.currentTarget || (event.key !== 'Enter' && event.key !== ' ')) return;
  event.preventDefault();
  event.currentTarget.click();
}
