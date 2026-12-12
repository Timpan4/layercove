import { flushSync, mount, unmount } from 'svelte';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { api, ApiError, setAuthToken, withMediaToken } from '../../api/client';
import { queryKeys } from '../../api/queryKeys';
import { auth } from '../../svelte/auth.svelte';
import { startRouter } from '../../svelte/router';
import { queryClient, syncMediaTokens } from '../../svelte/pages/fleet/live.svelte';
import CameraTile from '../../svelte/pages/fleet/CameraTile.svelte';
import StreamOverlayPage from '../../svelte/pages/StreamOverlayPage.svelte';
import { withEffects } from '../withEffects.svelte';

beforeEach(() => {
  setAuthToken('test-session');
  auth.loading = false;
  auth.user = {
    id: 1, username: 'reader', role: 'reader', is_active: true, is_admin: false,
    auth_source: 'local', permissions: [], groups: [], created_at: '',
  };
  vi.spyOn(api, 'getMediaToken').mockResolvedValue({ token: 'media-token' });
  vi.spyOn(api, 'getCameraStreamToken').mockResolvedValue({ token: 'camera-token' });
});

afterEach(() => {
  vi.restoreAllMocks();
  document.body.replaceChildren();
  history.replaceState(null, '', '/');
  auth.loading = true;
  auth.user = null;
  setAuthToken(null);
  queryClient.clear();
});

const thumbnail = '/api/v1/archives/5/thumbnail';
const timelapse = '/api/v1/archives/5/timelapse';

function media<T extends 'img' | 'video'>(tag: T, path: string) {
  const element = document.createElement(tag);
  element.src = path;
  document.body.append(element);
  return element;
}

it('attaches a delayed camera token to existing calibration references', async () => {
  auth.user!.permissions = ['camera:view'];
  const path = '/api/v1/printers/42/camera/plate-detection/references/1/thumbnail';
  const image = media('img', path);
  withEffects(syncMediaTokens);
  await vi.waitFor(() => expect(image).toHaveAttribute('src', path + '?token=camera-token'));
});

it('loads archive media for a reader without camera access', async () => {
  const image = media('img', thumbnail);
  const video = media('video', timelapse);
  withEffects(syncMediaTokens);
  await vi.waitFor(() => expect(image).toHaveAttribute('src', thumbnail + '?token=media-token'));
  expect(video).toHaveAttribute('src', timelapse + '?token=media-token');
  expect(api.getCameraStreamToken).not.toHaveBeenCalled();
});

it('replaces media credentials on a new session for the same account', async () => {
  vi.mocked(api.getMediaToken).mockResolvedValueOnce({ token: 'first' }).mockResolvedValue({ token: 'next' });
  withEffects(syncMediaTokens);
  await vi.waitFor(() => expect(withMediaToken(thumbnail)).toBe(thumbnail + '?token=first'));
  setAuthToken('new-session');
  await vi.waitFor(() => expect(withMediaToken(thumbnail)).toBe(thumbnail + '?token=next'));
});

it('allows a missing cover to show its fallback without refreshing the credential', async () => {
  const cover = media('img', '/api/v1/printers/5/cover');
  cover.onerror = () => { cover.hidden = true; };
  withEffects(syncMediaTokens);
  await vi.waitFor(() => expect(cover.src).toContain('token=media-token'));
  cover.dispatchEvent(new Event('error'));
  flushSync();
  expect(cover.hidden).toBe(true);
  expect(api.getMediaToken).toHaveBeenCalledTimes(1);
  expect(withMediaToken(thumbnail)).toBe(thumbnail + '?token=media-token');
});

it('keeps an already loaded video playing when the media token rotates', async () => {
  const video = media('video', timelapse);
  withEffects(syncMediaTokens);
  await vi.waitFor(() => expect(video).toHaveAttribute('src', timelapse + '?token=media-token'));
  Object.defineProperty(video, 'readyState', { value: HTMLMediaElement.HAVE_METADATA });
  vi.mocked(api.getMediaToken).mockResolvedValue({ token: 'new-token' });
  await queryClient.invalidateQueries({ queryKey: ['media-token'] });
  await vi.waitFor(() => expect(withMediaToken(thumbnail)).toBe(thumbnail + '?token=new-token'));
  expect(video).toHaveAttribute('src', timelapse + '?token=media-token');
});

it.each(['tile', 'overlay'])('refreshes a stale %s stream without replacing its image', async view => {
  auth.user!.permissions = ['camera:view'];
  const fresh = Promise.withResolvers<{ token: string }>();
  vi.mocked(api.getCameraStreamToken).mockResolvedValueOnce({ token: 'stale' }).mockReturnValueOnce(fresh.promise);
  vi.spyOn(api, 'getWebSocketToken').mockRejectedValue(new ApiError('Unauthorized', 401));
  vi.spyOn(globalThis, 'fetch').mockResolvedValue(new Response());
  history.replaceState(null, '', '/overlay/42');
  const stop = startRouter();
  queryClient.setQueryData(['printer', 42], { name: 'Overlay camera' });
  queryClient.setQueryData(queryKeys.printerStatus(42), { state: 'IDLE', connected: true });
  queryClient.setQueryData(['settings'], {});
  withEffects(syncMediaTokens);
  const component = view === 'tile'
    ? mount(CameraTile, { target: document.body, props: {
        printerId: 42, printerName: 'Camera', mode: 'live', snapshotIntervalMs: 5000, connected: true,
      } })
    : mount(StreamOverlayPage, { target: document.body });
  try {
    flushSync();
    const image = document.querySelector<HTMLImageElement>('img[alt^="Camera"]')!;
    await vi.waitFor(() => expect(image.src).toContain('token=stale'));
    image.dispatchEvent(new Event('error'));
    await vi.waitFor(() => expect(api.getCameraStreamToken).toHaveBeenCalledTimes(2));
    expect(image.isConnected).toBe(true);
    fresh.resolve({ token: 'fresh' });
    await vi.waitFor(() => expect(image.src).toContain('token=fresh'));
    expect(image.isConnected).toBe(true);
    if (view === 'tile') {
      image.dispatchEvent(new Event('error'));
      flushSync();
      expect(image.isConnected).toBe(false);
    }
  } finally {
    await unmount(component);
    stop();
  }
});
