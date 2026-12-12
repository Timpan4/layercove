export const widgets = {
  'quick-stats': { key: 'stats.quickStats', size: 2 },
  'success-rate': { key: 'stats.successRate', size: 1 },
  'time-accuracy': { key: 'stats.timeAccuracy', size: 1 },
  'failure-analysis': { key: 'stats.failureAnalysis', size: 1 },
  'print-activity': { key: 'stats.printActivity', size: 2 },
  records: { key: 'stats.records', size: 1 },
  'printer-stats': { key: 'stats.printerStats', size: 4 },
  'filament-trends': { key: 'stats.filamentTrends', size: 4 },
} as const;

export type WidgetId = keyof typeof widgets;
type Layout = {
  order: WidgetId[];
  hidden: WidgetId[];
  sizes: Partial<Record<WidgetId, 1 | 2 | 4>>;
};

const storageKey = 'bambusy-dashboard-layout-v2';

function isWidget(value: unknown): value is WidgetId {
  return typeof value === 'string' && Object.hasOwn(widgets, value);
}

export function defaultLayout(): Layout {
  const order = Object.keys(widgets).filter(isWidget);
  return { order, hidden: [], sizes: {} };
}

export function loadLayout(): Layout {
  const layout = defaultLayout();
  try {
    const saved: unknown = JSON.parse(localStorage.getItem(storageKey) ?? 'null');
    if (!saved || typeof saved !== 'object') return layout;
    if ('order' in saved && Array.isArray(saved.order)) {
      layout.order = [...new Set([...saved.order.filter(isWidget), ...layout.order])];
    }
    if ('hidden' in saved && Array.isArray(saved.hidden)) {
      layout.hidden = [...new Set(saved.hidden.filter(isWidget))];
    }
    if ('sizes' in saved && saved.sizes && typeof saved.sizes === 'object') {
      for (const [id, value] of Object.entries(saved.sizes)) {
        if (isWidget(id) && (value === 1 || value === 2 || value === 4)) layout.sizes[id] = value;
      }
    }
  } catch {
    // Invalid saved preferences fall back to the original widget layout.
  }
  return layout;
}

export function saveLayout(layout: Layout) {
  localStorage.setItem(storageKey, JSON.stringify(layout));
}
