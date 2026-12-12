import {
  api,
  getAuthToken,
  isInvalidTokenError,
  setAuthToken,
  type Permission,
  type TokenPersistence,
  type UserResponse,
} from '../api/client';
import { createAuthorization } from '../domain/authorization';

class Session {
  user = $state.raw<UserResponse | null>(null);
  loading = $state(true);
  authEnabled = $state(true);
  requiresSetup = $state(false);
  authUnavailable = $state(false);
  authorization = $derived(createAuthorization(this));
  isAdmin = $derived(this.authorization.isAdmin);
  ready = $derived(!this.loading && !this.authUnavailable && (!this.authEnabled || this.user !== null));
}

export const auth = new Session();
export const hasPermission = (permission: Permission) => auth.authorization.permission(permission).allowed;
export const hasAnyPermission = (...permissions: Permission[]) =>
  auth.authorization.anyPermission(...permissions).allowed;
export const hasAllPermissions = (...permissions: Permission[]) =>
  auth.authorization.allPermissions(...permissions).allowed;

const kioskKey = 'auth_pending_kiosk_token';
let pendingKiosk: string | null = null;
let revision = 0;

function saveKiosk(token: string | null) {
  pendingKiosk = token;
  try {
    if (token) sessionStorage.setItem(kioskKey, token);
    else sessionStorage.removeItem(kioskKey);
  } catch {
    // In-memory retries still work when storage is disabled.
  }
}

function readKiosk() {
  const target = new URL(location.href);
  const token = target.searchParams.get('token');
  if (token) {
    saveKiosk(token);
    target.searchParams.delete('token');
    history.replaceState(history.state, '', target);
  } else if (!pendingKiosk) {
    try {
      pendingKiosk = sessionStorage.getItem(kioskKey);
    } catch {
      return null;
    }
  }
  return pendingKiosk;
}

export async function refreshAuth() {
  const check = ++revision;
  auth.loading = true;
  auth.authUnavailable = false;
  try {
    const candidate = readKiosk();
    const status = await api.getAuthStatus();
    if (check !== revision) return;
    if (typeof status?.auth_enabled !== 'boolean') throw new Error('Invalid authentication status');
    auth.authEnabled = status.auth_enabled;
    auth.requiresSetup = status.requires_setup;
    const token = candidate ?? getAuthToken();
    if (!auth.authEnabled || !token) {
      auth.user = null;
      return;
    }

    // Only definitive rejections clear a saved login. A kiosk link stays
    // separate from that login until its own credential has been verified.
    for (let attempt = 1; attempt <= 3 && check === revision; attempt++) {
      try {
        const user = await api.getCurrentUser(token);
        if (check !== revision) return;
        if (typeof user?.id !== 'number') throw new Error('Invalid current user');
        auth.user = user;
        if (candidate) {
          setAuthToken(candidate, 'persistent');
          saveKiosk(null);
        }
        return;
      } catch (error) {
        if (check !== revision) return;
        if (isInvalidTokenError(error)) {
          saveKiosk(null);
          auth.user = null;
          return;
        }
        if (attempt === 3) throw error;
        await new Promise((resolve) => setTimeout(resolve, 400 * attempt));
      }
    }
  } catch {
    if (check === revision) auth.authUnavailable = true;
  } finally {
    if (check === revision) auth.loading = false;
  }
}

export function loginWithToken(token: string, user: UserResponse, persistence: TokenPersistence = 'session') {
  revision++;
  saveKiosk(null);
  setAuthToken(token, persistence);
  auth.user = user;
  auth.authEnabled = true;
  auth.requiresSetup = false;
  auth.authUnavailable = false;
  auth.loading = false;
}

function expired() {
  revision++;
  saveKiosk(null);
  auth.user = null;
  auth.authUnavailable = false;
  auth.loading = false;
}

export async function logout() {
  const previous = getAuthToken();
  setAuthToken(null);
  expired();
  try {
    await api.logout(previous);
  } catch {
    // The local session has already been closed.
  }
}

export async function refreshUser() {
  if (!auth.authEnabled || !getAuthToken()) return;
  const check = ++revision;
  try {
    const user = await api.getCurrentUser();
    if (check === revision) auth.user = user;
  } catch {
    if (check === revision) auth.authUnavailable = true;
  }
}

export function startAuth() {
  window.addEventListener('auth:expired', expired);
  void refreshAuth();
  return () => {
    revision++;
    window.removeEventListener('auth:expired', expired);
  };
}
