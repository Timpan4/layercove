import { createRawSnippet, flushSync, mount, unmount } from 'svelte';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import Layout from '../../svelte/Layout.svelte';
import LoginPage from '../../svelte/LoginPage.svelte';
import SetupPage from '../../svelte/SetupPage.svelte';
import { setTheme } from '../../svelte/theme.svelte';
import { queryClient } from '../../svelte/pages/fleet/queries.svelte';

beforeEach(() => {
  vi.spyOn(globalThis, 'fetch').mockImplementation(async () => Response.json([]));
});

afterEach(() => {
  setTheme('dark');
  queryClient.clear();
  vi.mocked(localStorage.getItem).mockReset();
  vi.restoreAllMocks();
});

it.each([
  ['login', LoginPage],
  ['setup', SetupPage],
] as const)('renders the resolved theme wordmark on the %s page', async (_name, page) => {
  const component = mount(page, { target: document.body });
  try {
    const logo = document.querySelector('img[alt="LayerCove"]');
    expect(logo).toHaveAttribute('src', '/img/layercove-wordmark-light.svg');
    setTheme('light');
    flushSync();
    expect(logo).toHaveAttribute('src', '/img/layercove-wordmark-dark.svg');
  } finally {
    await unmount(component);
  }
});

it('switches the collapsed sidebar mark when the theme changes', async () => {
  vi.mocked(localStorage.getItem).mockImplementation(key => key === 'sidebarExpanded' ? 'false' : null);
  const component = mount(Layout, {
    target: document.body,
    props: { children: createRawSnippet(() => ({ render: () => '<main></main>' })) },
  });
  try {
    const logo = document.querySelector('aside img[alt="LayerCove"]');
    expect(logo).toHaveAttribute('src', '/img/layercove-mark-light.svg');
    setTheme('light');
    flushSync();
    expect(logo).toHaveAttribute('src', '/img/layercove-mark-dark.svg');
  } finally {
    await unmount(component);
  }
});
