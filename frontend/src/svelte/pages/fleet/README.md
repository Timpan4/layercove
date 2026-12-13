# Fleet integration

Import from `./pages/fleet/live.svelte` in the shell.

- Call `syncMediaTokens()` once at shell component initialization. It installs
  effects for camera and media tokens and cleans up on destruction. It covers
  standalone pages as well. Use `withMediaToken` from api/client as before.
- In the protected app and kiosk layouts, call `onMount(connectFleet)` or use
  `$effect(() => protectedLayout ? connectFleet() : undefined)`. The return
  value disconnects the socket. Keep the connection alive across page changes.
  Standalone cameras do not need the socket. The overlay mounts its own
  status-only connection with `connectFleet(id)` and falls back to REST.
- The socket forwards the existing `spoolbuddy-*`, `plate-not-empty`,
  `unknown-tag`, and `bambuddy:dispatch-toast` window events. It emits
  `layercove:ws` for JSON messages (event.detail), including printer_status.
- Other pages may import `queryClient` (TanStack Query Core) or call
  `const status = printerStatus(() => printer.id)` at component initialization.
  Read `status.data` reactively. This shares the `queryKeys.printerStatus(id)`
  entry, REST polling and live partial updates. Use `createQuery(() => ({
  queryKey: ['printers'], queryFn: api.getPrinters }))` from `./queries.svelte`
  for other queries sharing the same cache and invalidations.
