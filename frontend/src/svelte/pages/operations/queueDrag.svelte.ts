import { createContext } from 'svelte';

type RowId = string | number;

export const [getQueueDrag, setQueueDrag] = createContext<ReturnType<typeof queueDrag>>();

export function queueDrag(reorder: (active: RowId, over: RowId) => void) {
  let active = $state<RowId | null>(null);
  let over = $state<RowId | null>(null);

  function cancel() {
    active = null;
    over = null;
  }

  function drop() {
    if (active !== null && over !== null && active !== over) reorder(active, over);
    cancel();
  }

  function target(id: RowId) {
    return {
      ondragover(event: DragEvent) {
        if (active === null) return;
        event.preventDefault();
        event.stopPropagation();
        over = id;
      },
      ondrop(event: DragEvent) {
        if (active === null) return;
        event.preventDefault();
        event.stopPropagation();
        over = id;
        drop();
      },
    };
  }

  function handle(id: RowId) {
    return {
      draggable: true,
      'data-queue-handle': String(id),
      'aria-pressed': active === id,
      ondragstart(event: DragEvent) {
        if (!event.dataTransfer) return;
        event.dataTransfer.effectAllowed = 'move';
        event.dataTransfer.setData('text/plain', String(id));
        active = id;
      },
      ondragend: cancel,
      onkeydown(event: KeyboardEvent) {
        if (event.key === 'Escape') {
          cancel();
          return;
        }
        if (event.key === ' ' || event.key === 'Enter') {
          event.preventDefault();
          if (active === id) drop();
          else active = over = id;
          return;
        }
        if (active !== id || !['ArrowUp', 'ArrowDown'].includes(event.key)) return;
        event.preventDefault();
        const handles = Array.from(document.querySelectorAll<HTMLElement>('[data-queue-handle]'));
        const current = handles.findIndex((el) => el.dataset.queueHandle === String(over));
        const next = handles[current + (event.key === 'ArrowUp' ? -1 : 1)];
        const value = next?.dataset.queueHandle;
        if (value) {
          over = value.startsWith('batch-') ? value : Number(value);
          next.scrollIntoView({ block: 'nearest' });
        }
      },
    };
  }

  return {
    handle,
    target,
    cancel,
    get active() {
      return active;
    },
    get over() {
      return over;
    },
  };
}
