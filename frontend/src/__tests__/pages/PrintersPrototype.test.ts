import { flushSync, mount, unmount } from 'svelte';
import { expect, it, vi } from 'vitest';
import { api } from '../../api/client';
import App from '../../svelte/App.svelte';
// The app loads this page lazily. Compile it here, not inside the one-second wait below.
import '../../svelte/pages/fleet/PrintersPrototypeDemo.svelte';

it('boots the read-only printer demo directly and filters the demo fleet', async () => {
  history.replaceState(null, '', '/prototype/printers');
  vi.spyOn(api, 'getAuthStatus').mockResolvedValue({ auth_enabled: true, requires_setup: false });
  const app = mount(App, { target: document.body });
  try {
    flushSync();
    await vi.waitFor(() => {
      expect(document.querySelector('h1')).toHaveTextContent('Command drawer');
    });
    expect(document.querySelectorAll('article')).toHaveLength(2);
    const search = document.querySelector<HTMLInputElement>('input[type=search]')!;
    search.value = 'voron';
    search.dispatchEvent(new Event('input', { bubbles: true }));
    flushSync();
    expect(document.querySelectorAll('article')).toHaveLength(1);
    expect(document.querySelector('article')).toHaveTextContent('Tim Voron');
  } finally {
    await unmount(app);
    vi.restoreAllMocks();
    history.replaceState(null, '', '/');
  }
});
