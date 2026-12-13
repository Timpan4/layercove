# LayerCove Svelte pages

Put each route in `pages/<page name>.svelte` (including the
SpoolBuddy pages). Use Svelte 5, TypeScript and no required props. Keep
feature components under `pages/` in a subdirectory. The shell owns the
route table, login, setup, main sidebar, kiosk frame and global toasts.
Camera and stream overlay pages render standalone.

- Use native `<a href="/…">` links or `history.pushState` / `replaceState`.
  Read IDs from `location.pathname`. For reactive queries use
  `import { url } from '../router'` and `$url.searchParams`.
- Use `import { api } from '../../api/client'` and the existing TS types.
  Import icons from `@lucide/svelte`. Shared Tailwind classes and
  `src/index.css` are loaded once at startup.
- Use `import { auth, hasPermission, refreshAuth } from '../auth.svelte'`.
  Read `auth.user`, `auth.authEnabled`, `auth.authorization` and
  `auth.isAdmin` directly so updates remain reactive.
- Use `import { showToast, showPersistentToast, dismissToast } from '../toast.svelte'`
  with the existing argument order, e.g. `showToast(message, 'error')`.
- Use `import { t } from '../i18n'` and `$t('common.retry')` for reactive
  translations. The existing `../../i18n` default export is the i18next instance.
- Use `import { theme, setTheme, refreshSettings } from '../theme.svelte'`.
  Call `refreshSettings()` after saving changes that affect the shell.

## Session services

The shell mounts the fleet WebSocket and media token services once per
session. See `pages/fleet/README.md` for the shared query client and
`plate-not-empty`, `unknown-tag`, `spoolbuddy-*` and
`bambuddy:dispatch-toast` window events.
The shell displays the toast and alert UI, loads the color catalog, mounts
the dispatch tracker, and calls `connectKiosk()` from
`pages/inventory/kiosk.svelte.ts` while the kiosk frame is open.

Run `bun run typecheck` from `frontend/` to check the TypeScript projects
and Svelte templates. The project compiler is TypeScript 7.0.2 installed
as `@typescript/native`. Svelte Check uses the TypeScript 6 compiler API.
