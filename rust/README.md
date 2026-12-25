# LayerCove service

The `layercove-rs` binary serves the Svelte application and the v1 API using Laravel for Rust. It also runs printer connections, slicing, queue dispatch and scheduled tasks. [ADR 0003](../docs/decisions/0003-rust-service.md) describes how replicas share work.

## Start locally

Use Linux, macOS or WSL with rustup and Bun. [rust-toolchain.toml](rust-toolchain.toml) selects stable Rust with Clippy and rustfmt. The build uses a C compiler, CMake, pkg-config and OpenSSL development headers. FFmpeg and ffprobe are needed for camera and timelapse features.

From the repository root, `bash scripts/dev.sh` starts the API and Vite. To test a single process serving the built UI, run the following from the root.

```sh
(cd frontend && bun install --frozen-lockfile && bun run build)
(cd rust && cargo build --locked)
HOST=127.0.0.1 DATA_DIR="$PWD/data" rust/target/debug/layercove-rs
```

Open `http://127.0.0.1:8000`. Use a fresh data directory for development. The packaged image sets the data, static and viewer directories explicitly. The source command resolves these relative to the working directory. To build the image from the root, run `docker build -t layercove:test .`.

## Operating roles

| `LAYERCOVE_ROLE` | HTTP | Background work |
| --- | --- | --- |
| `all` (default) | API, UI, WebSocket, probes | Participates in worker election |
| `web` | API, UI, WebSocket, probes | No printer or scheduler ownership |
| `worker` | Probes only | Participates in worker election |
| `migrate` | None | Initializes the database, keys and defaults, then exits |

`/health` reports process liveness. `/ready` tests database availability. A standby worker can be ready. Only the elected worker group owns printer connections. Graceful shutdown accepts SIGTERM or Ctrl+C.

Use [the environment example](../.env.example) for names and defaults. Set `APP_URL` or `LAYERCOVE_TRUSTED_HOSTS` for DNS aliases. The default `HOST` is `0.0.0.0` and the default `PORT` is 8000. Without `DATABASE_URL`, a single installation uses `DATA_DIR/layercove.db`. Existing SQLAlchemy SQLite and PostgreSQL URL prefixes are accepted. Multiple containers require PostgreSQL with session affinity for the advisory lock, shared files and identical signing and encryption keys. See [Kubernetes](../deploy/kubernetes/README.md) for rolling upgrades.

The installer can run `layercove-rs kiosk-bootstrap [--name NAME] [--force]` on a dedicated kiosk installation. This marks setup complete and prints a new status and inventory key once on standard output. Capture it directly into protected storage. A matching name requires explicit rotation.

## Development checks

Run Cargo inside `rust/` to pick up the workspace toolchain and local Cargo configuration.

```sh
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
cargo test --locked --test archives --test inventory -- --ignored
```

The last command requires FFmpeg with libx264, ffprobe, Poppler and ZBar. The HTTP harness starts a temporary SQLite installation by default. For PostgreSQL use disposable databases owned by the test user. The following variables must point to separate, empty test databases. The tests create persistent objects and exercise session loss.

```sh
LAYERCOVE_TEST_PG_SCHEMAS="$HTTP_TEST_DB" ../scripts/test-postgres.sh
LAYERCOVE_TEST_POSTGRES="$ROLLOUT_TEST_DB" cargo test --locked --test replicas -- --ignored
LAYERCOVE_TEST_POSTGRES="$WORKER_TEST_DB" cargo test --locked --test workers -- --ignored
```

The first command runs four test suites at a time. It creates and drops a database for each suite, so the user needs `CREATEDB`, and an isolated schema for each HTTP fixture. Set `LAYERCOVE_TEST_PG_JOBS` to change the number. Within one database, tests must run serially since restore and worker election use database-wide locks. To run one suite, pass `--test queue -- --test-threads=1` to `cargo test` instead. Discard the databases after testing. No printer hardware is required.

To check the real prebuilt Orca API, start the pinned sidecar on loopback and run the following command. This test uploads an 8 mm STL cube, slices it twice, downloads the saved files and checks extrusion moves in raw G-code and in the 3MF package. It runs only the slicer worker.

```sh
SLICER_API_URL=http://127.0.0.1:3003 cargo test --locked --test slicer prebuilt_orca -- --ignored
```

## Public API and data changes

The route registry is built in [http.rs](layercove-rs/src/http.rs). [openapi.json](layercove-rs/openapi.json) is the versioned public contract, also available at `/openapi.json`. Update the contract and implementation together. Keep the JSON compact with a final newline. Run `bun run generate:api` in `frontend/` and `cargo test --locked --test contract` here. The registry check verifies methods and paths. HTTP and browser tests cover behavior.

Database changes belong in [migrations](layercove-rs/migrations) and [db.rs](layercove-rs/src/db.rs). Preserve the schema metadata used for column conversion, defaults, old database upgrades and portable backups. During a rolling upgrade, old and new processes must both be able to read and write the shared schema. Test a fresh installation and an upgrade from the previous release before changing it.
