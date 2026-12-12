# LayerCove

Self-hosted slicing, print management, archive, and inventory for Bambu Lab and Klipper/Moonraker printers.

## Quick start

```bash
mkdir layercove && cd layercove
curl -fsSLO https://raw.githubusercontent.com/Timpan4/layercove/main/docker-compose.yml
docker compose up -d
```

Open **http://localhost:8000** and add a printer.

The Compose file uses Linux host networking for printer discovery. On Docker Desktop for macOS and Windows, comment out `network_mode: host`, enable the `ports:` block, and add printers by address; discovery is not available there. Set `SLICER_API_URL` to `http://host.docker.internal:3003` if the slicer sidecar runs on the host.

## Image

The image bundles the Laravel for Rust backend, Svelte app, G-code viewer and FFmpeg. Builds target `linux/amd64` and `linux/arm64`. See the [migration guide](https://github.com/Timpan4/layercove/blob/main/UPDATING.md) before upgrading from a Python release.

## Configuration

The image starts as UID and GID 1000. When running it directly, mount a writable
`/data` directory and use `--user UID:GID` for pre-owned storage. The Compose
file starts the entrypoint as root to initialize named volumes and optional
certificates, then runs the service as `PUID:PGID`.

| Variable | Default | Description |
|---|---|---|
| `TZ` | `Europe/Berlin` (Compose file) | IANA time zone |
| `PORT` | `8000` | Web UI port |
| `PUID` | `1000` | User ID that owns persisted files |
| `PGID` | `1000` | Group ID that owns persisted files |
| `LAYERCOVE_ROLE` | `all` | Use `web`, `worker` or `migrate` for separate roles |
| `LAYERCOVE_TRUSTED_HOSTS` | Local hostnames and addresses | Additional comma-separated names served through DNS or an ingress |
| `DATABASE_URL` | SQLite at `/data/layercove.db` | Database connection URL, for example PostgreSQL |
| `SLICER_API_URL` | `http://localhost:3003` | Orca Slicer API sidecar |
| `LAYERCOVE_EXTERNAL_ROOTS` | empty (disabled) | Colon-separated container paths allowed as external library folders |

Data lives in `/data` and logs in `/data/logs`. The Compose file mounts them as the `layercove_data` and `layercove_logs` volumes.

For multiple instances use [the Kubernetes example](https://github.com/Timpan4/layercove/tree/main/deploy/kubernetes). Replicas must share PostgreSQL, files, and signing and encryption keys. Check `/ready` before routing traffic.

## Updating

Back up first through **Settings → Backup**, then:

```bash
docker compose pull
docker compose up -d
```

Never run `docker compose down -v`. It deletes the data volumes. See [UPDATING.md](https://github.com/Timpan4/layercove/blob/main/UPDATING.md) for rollback.

## Links

- Source and issues: <https://github.com/Timpan4/layercove>
- License: [AGPL-3.0-or-later](https://github.com/Timpan4/layercove/blob/main/LICENSE)
