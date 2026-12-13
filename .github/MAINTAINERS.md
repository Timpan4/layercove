# Maintainer guide

## CI

[CI](workflows/ci.yml) runs for pull requests to main, pushes to main and manual dispatch.

| Check | Purpose |
|---|---|
| Rust service | rustfmt, Clippy, SQLite and PostgreSQL, worker failover, video and label checks |
| Frontend Checks | Svelte, TypeScript, Bun tests, production assets and translation parity |
| Docker Backend Tests | Rust test image with external networking disabled |
| Docker Build | Production image, read-only startup, smoke tests and Chromium |
| ARM64 container smoke test | Native build and HTTP checks for the Raspberry Pi image |

CodeQL and Security Audit run separately. Use `./test_backend.sh`, `./test_frontend.sh` and `./test_docker.sh` from the repository root. See [CONTRIBUTING.md](../CONTRIBUTING.md) for the development setup.

## Branch protection

Check the live repository rules before updating required checks. Keep the configured check names in sync with CI.

## Releases

`publish-container.yml` builds and attests `ghcr.io/timpan4/layercove` for `linux/amd64` and `linux/arm64` after CI passes for the exact commit pushed to `main`. Published images use the `sha-<commit>` tag. The publisher reconciles `latest` to the verified image at the tip of `main` once that image is available.

A `vX.Y.Z` tag requests the `X.Y.Z` image tag for the attested digest of that commit. The `X.Y` alias tracks the newest published patch for that minor version. The release request can build the SHA image if it is missing. To cut a release:

1. Set the package version in `rust/layercove-rs/Cargo.toml` and refresh `rust/Cargo.lock` with Cargo. The service and SpoolBuddy read this version.
2. Merge that change through a pull request.
3. Wait for main CI to pass on the merge commit.
4. Tag that commit `vX.Y.Z` and push the tag. If you push the tag while main CI is still running, the successful CI run will pick up the tag. Rerun Container release request for the tag if image publishing fails after CI succeeds.
5. After the version tags are published, publish a GitHub release for the Git tag. The update check reads published releases.

## Bambu device actions

Run `bun scripts/update-hms-actions.mjs` to refresh the device error actions.
Pass a saved HMS response as the only argument for an offline refresh. Inspect
the catalog diff and any unknown action warnings before committing it.

## Database upgrades

Rust owns database migrations. Keep both database engines and the schema metadata in sync. See [ADR 0003](../docs/decisions/0003-rust-service.md), [upstream migration review](../docs/upstream-sync.md#migration-comparison) and the [rollback instructions](../UPDATING.md#rollback).

## Inherited repository settings

These files still name the upstream maintainer and need a LayerCove decision:

- `.github/CODEOWNERS` assigns every path to `@maziggy`.
