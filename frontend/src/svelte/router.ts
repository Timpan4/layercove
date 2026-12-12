import { readonly, writable } from 'svelte/store';
import type { Permission } from '../api/client';
import { navPermissions } from './sidebar';

interface Route {
  page: string;
  layout?: 'standalone' | 'kiosk';
  permission?: Permission;
}

const routes = new Map<string, Route>([
  ['/login', { page: 'LoginPage', layout: 'standalone' }],
  ['/setup', { page: 'SetupPage', layout: 'standalone' }],
  ['/camera/:id', { page: 'CameraPage', layout: 'standalone' }],
  ['/overlay/:id', { page: 'StreamOverlayPage', layout: 'standalone' }],
  ['/spoolbuddy', { page: 'SpoolBuddyDashboard', layout: 'kiosk' }],
  ['/spoolbuddy/ams', { page: 'SpoolBuddyAmsPage', layout: 'kiosk' }],
  ['/spoolbuddy/write-tag', { page: 'SpoolBuddyWriteTagPage', layout: 'kiosk' }],
  ['/spoolbuddy/inventory', { page: 'SpoolBuddyInventoryPage', layout: 'kiosk' }],
  ['/spoolbuddy/settings', { page: 'SpoolBuddySettingsPage', layout: 'kiosk' }],
  ['/spoolbuddy/calibration', { page: 'SpoolBuddyCalibrationPage', layout: 'kiosk' }],
  ['/', { page: 'PrintersPage' }],
  ['/archives', { page: 'ArchivesPage' }],
  ['/queue', { page: 'QueuePage' }],
  ['/stats', { page: 'StatsPage' }],
  ['/profiles', { page: 'ProfilesPage' }],
  ['/maintenance', { page: 'MaintenancePage' }],
  ['/projects', { page: 'ProjectsPage' }],
  ['/projects/:id', { page: 'ProjectDetailPage' }],
  ['/inventory', { page: 'InventoryPage' }],
  ['/files', { page: 'FileManagerPage' }],
  ['/files/trash', { page: 'LibraryTrashPage' }],
  ['/makerworld', { page: 'MakerworldPage', permission: 'makerworld:view' }],
  ['/settings', { page: 'SettingsPage', permission: 'settings:read' }],
  ['/groups/new', { page: 'GroupEditPage', permission: 'groups:create' }],
  ['/groups/:id/edit', { page: 'GroupEditPage', permission: 'groups:update' }],
  ['/system', { page: 'SystemInfoPage' }],
  ['/notifications', { page: 'NotificationsPage' }],
  ['/gcode-viewer', { page: 'GCodeViewerPage' }],
  ['/slicer/workbench', { page: 'SlicerWorkbenchPage' }],
  ['/external/:id', { page: 'ExternalLinkPage' }],
]);

if (import.meta.env.DEV) {
  routes.set('/prototype/printers', { page: 'PrintersPagePrototype', layout: 'standalone' });
}

export const redirects = new Map([
  ['/pipelines/runs', '/queue?tab=pipelines'],
  ['/users', '/settings?tab=users'],
  ['/groups', '/settings?tab=users'],
  ['/camera-tokens', '/settings?tab=apikeys#card-camera-tokens'],
]);

export function routePath(path: string) {
  return path.replace(/\/+$/, '') || '/';
}

export function validExternalLink(raw: string) {
  try {
    const { protocol } = new URL(raw);
    return protocol === 'http:' || protocol === 'https:';
  } catch {
    return false;
  }
}

export function matchRoute(value: string) {
  const path = routePath(value);
  const exact = routes.get(path);
  if (exact) return exact;
  const pattern = path.replace(/^\/(projects|external|camera|overlay|groups)\/[^/]+/, '/$1/:id');
  return routes.get(pattern);
}

export function routeAllowed(value: string, anyPermission: (...permissions: Permission[]) => boolean) {
  const path = routePath(value);
  const route = matchRoute(path);
  if (!route) return false;
  if (route.permission) return anyPermission(route.permission);
  const permissions = navPermissions.get(path.split('/')[1]);
  return !permissions || anyPermission(...permissions);
}

export function internalPath(value: unknown): string | null {
  if (typeof value !== 'string' || !value.startsWith('/') || value.startsWith('//')) return null;
  const target = new URL(value, location.origin);
  if (target.origin !== location.origin || target.pathname.startsWith('/login')) return null;
  return target.pathname + target.search + target.hash;
}

// Preserve bookmarks from the temporary preview. Only known internal pages
// may replace the current URL, before login records the return destination.
if (location.pathname === '/new' || location.pathname.startsWith('/new/')) {
  const page = routePath(location.pathname.slice(4));
  if (matchRoute(page) || redirects.has(page)) {
    history.replaceState(history.state, '', page + location.search + location.hash);
  }
}

const current = writable(new URL(location.href));
export const url = readonly(current);

export function navigate(to: string, replace = false, state: unknown = null) {
  if (replace) history.replaceState(state, '', to);
  else history.pushState(state, '', to);
}

function onClick(event: MouseEvent) {
  if (
    event.defaultPrevented ||
    event.button ||
    event.altKey ||
    event.ctrlKey ||
    event.metaKey ||
    event.shiftKey
  )
    return;
  const link = event.composedPath().find((node) => node instanceof HTMLAnchorElement);
  if (
    !link ||
    link.hasAttribute('download') ||
    !link.hasAttribute('href') ||
    link.relList.contains('external')
  )
    return;
  if (link.target && link.target !== '_self') return;
  const target = new URL(link.href);
  if (
    target.origin !== location.origin ||
    (target.hash && target.pathname === location.pathname && target.search === location.search)
  )
    return;
  // The standalone viewer lives at the slash URL and needs a document load.
  if (target.pathname === '/gcode-viewer/') return;
  if (!matchRoute(target.pathname) && !redirects.has(routePath(target.pathname))) return;
  event.preventDefault();
  navigate(target.pathname + target.search + target.hash);
}

export function startRouter() {
  // Native pushState/replaceState are silent. Observe both for pages that
  // update a tab or a filter directly without synthesizing popstate.
  const { pushState, replaceState } = history;
  const update = () => current.set(new URL(location.href));
  history.pushState = (...args) => {
    pushState.apply(history, args);
    update();
  };
  history.replaceState = (...args) => {
    replaceState.apply(history, args);
    update();
  };
  window.addEventListener('popstate', update);
  window.addEventListener('hashchange', update);
  document.addEventListener('click', onClick);
  update();
  return () => {
    history.pushState = pushState;
    history.replaceState = replaceState;
    window.removeEventListener('popstate', update);
    window.removeEventListener('hashchange', update);
    document.removeEventListener('click', onClick);
  };
}
