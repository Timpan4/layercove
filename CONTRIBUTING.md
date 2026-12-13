# Contributing to LayerCove

Read the [Code of Conduct](CODE_OF_CONDUCT.md) before taking part. Report security issues privately as described in [SECURITY.md](SECURITY.md), not in public issues.

## Start with an issue

1. Open an issue, or comment on an existing one, describing the change.
2. Agree on scope and approach with a maintainer.
3. Wait to be assigned, then open a pull request for that issue.

Pull requests without an assigned issue will be closed.

## Development setup

Use Linux, macOS or WSL. Install rustup, Cargo, a C toolchain, CMake, pkg-config, OpenSSL development headers, Bun and Node.js. The browser and tooling tests use Node, and the package scripts use Bun. The Rust channel is in `rust/rust-toolchain.toml`, and the Bun version is in `frontend/package.json`. Use Docker with Compose v2 for container checks.

```bash
bash scripts/dev.sh
```

Open `http://localhost:5173`. Vite proxies API and WebSocket traffic to the backend on port 8000. Set `BACKEND_PORT` to change it. Ctrl+C stops both processes. For frontend-only work against a separate server, set `BACKEND_URL` when running `bun run dev` in `frontend/`.

Use an isolated database and data directory for development. The default combined role can process queued work. Use `LAYERCOVE_ROLE=web` when you only need HTTP. For server-side slicing, use the checksum-pinned prebuilt Orca engine and its Rust API.

## Checks

From the repository root, run the checks relevant to the change.

```bash
./test_backend.sh
./test_frontend.sh
(cd frontend && bun run check:api)
./test_docker.sh
```

The backend script runs rustfmt, Clippy and the Rust test suite. For a smaller run, pass a Cargo filter such as `./test_backend.sh --test queue`. See [the Rust guide](rust/README.md) for PostgreSQL, FFmpeg and QR code tests. The frontend script installs the locked dependencies, type-checks Svelte and TypeScript, builds the app and runs lint, Vitest, locale, and brand checks. Install optional repository hooks with `uvx pre-commit install`.

### Browser tests

Playwright uses an existing server. Use a disposable installation with authentication disabled. The persistence test can complete first-run setup and modify settings. Some specs use local responses, and some launch temporary SQLite-backed Rust servers. None require a real printer.

```bash
(cd rust && cargo build --locked --example browser-fixture)
cd frontend
bun install --frozen-lockfile
bunx playwright install chromium
LAYERCOVE_URL=http://127.0.0.1:8001 bun run test:e2e
```

The HTML report is in `frontend/playwright-report/`. Use [the calibration guide](docs/calibration.md#verification-without-printing) for the separate sidecar-backed preview.

For a bug fix, reproduce the failure with an automated check before editing the application. Exercise the behavior at the HTTP or browser boundary and verify the same check passes afterward.

## Code style and translations

Use rustfmt and Clippy for Rust, and Oxlint, TypeScript and Svelte Check for the UI. See [the Svelte page guide](frontend/src/svelte/README.md) for routing and shared services. Keep user-visible strings in all 11 locale files. Import `t` from the Svelte i18n module and use `$t('common.retry')` in markup. Run `bun run check:i18n` from `frontend/`.

## Authentication and permissions

Laravel controllers receive the authenticated `Actor` and application state. Check permissions, resource ownership and printer scope before returning data or performing work. Define permissions and group defaults in [permissions.rs](rust/layercove-rs/src/auth/permissions.rs). Explicitly grant only the actions an API key scope needs. Include rejection tests alongside successful requests. See [security rules for contributors](SECURITY.md#security-rules-for-contributors).

## Documentation

Update the matching documentation in this repository with any change to user-visible behavior, settings, ports, URLs, API endpoints, or install and upgrade steps. That covers the README, `docs/`, `UPDATING.md`, `install/README.md`, and `docker-compose.yml` comments. Bug fixes with no visible change, internal refactors, and test-only changes need no documentation; say so in the pull request.

## Pull requests

1. Branch from `main` with a prefix: `feat/`, `fix/`, `docs/`, `refactor/`, `test/`, `perf/`, or `chore/`.
2. Keep each pull request to one feature or fix.
3. Target `main` and fill in the pull request template.
4. Link the issue the pull request resolves.
5. Include before and after screenshots for any UI change.
6. Make sure CI passes.

## Reporting bugs and requesting features

Use the [bug report](https://github.com/Timpan4/layercove/issues/new?template=bug_report.yml) or [feature request](https://github.com/Timpan4/layercove/issues/new?template=feature_request.yml) template. For bugs, include reproduction steps, expected and actual behavior, your LayerCove version, deployment method, printer model and firmware, and relevant logs or a support bundle.
