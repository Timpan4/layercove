import { createSubscriber } from 'svelte/reactivity';
import { resolveSpoolColorName as resolveColor, subscribeColorCatalog } from '../../../utils/colors';

// The shell fetches the catalog independently of inventory. Re-evaluate
// mounted swatches when a late response replaces the fallback names.
const trackCatalog = createSubscriber(subscribeColorCatalog);

export function resolveSpoolColorName(name: string | null, rgba: string | null) {
  trackCatalog();
  return resolveColor(name, rgba);
}
