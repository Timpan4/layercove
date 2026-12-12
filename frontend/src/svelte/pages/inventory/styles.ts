/** Apply object styles through CSSOM so values stay scoped to their property. */
export function styles(node: HTMLElement | SVGElement, values: object) {
  function update(next: object) {
    node.removeAttribute('style');
    for (const [property, value] of Object.entries(next)) {
      if (value === null || value === undefined) continue;
      const name = property.replace(/[A-Z]/g, (letter) => '-' + letter.toLowerCase());
      const unit =
        typeof value === 'number' && ['width', 'height', 'left', 'top', 'border-radius'].includes(name)
          ? 'px'
          : '';
      node.style.setProperty(name, String(value) + unit);
    }
  }
  update(values);
  return { update };
}
