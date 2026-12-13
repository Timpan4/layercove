# LayerCove installation scripts

The LayerCove image bundles the Rust service, Svelte app and G-code viewer. Use Docker Compose for a single host. For rolling upgrades across multiple replicas, see the [Kubernetes example](../deploy/kubernetes/README.md).

## Linux and macOS

```bash
curl -fsSL https://raw.githubusercontent.com/Timpan4/layercove/main/install/docker-install.sh -o docker-install.sh
chmod +x docker-install.sh
./docker-install.sh
```

## Windows with Docker Desktop

```powershell
powershell -ExecutionPolicy Bypass -Command "iwr -useb https://raw.githubusercontent.com/Timpan4/layercove/main/install/docker-install.ps1 -OutFile docker-install.ps1; .\docker-install.ps1"
```

The installers download the Compose file, pull `ghcr.io/timpan4/layercove:latest` and wait for `/ready`. Choose a fresh directory. Both installers stop if they find `.env`, `.git`, `compose.yaml`, `compose.yml`, `docker-compose.yaml` or `docker-compose.yml`. Follow the [upgrade guide](../UPDATING.md) for existing deployments.

Use `--build` or `-Build` to clone this repository and build with Cargo and Bun inside Docker. Source builds use the repository root as the build context.

The optional Spoolman profile stays off by default. See [Spoolman operations](../UPDATING.md#optional-bundled-spoolman) to opt in without changing an external Spoolman configuration.

| Script | Platform | Important options |
|---|---|---|
| `docker-install.sh` | Linux, macOS | `--path`, `--port`, `--tz`, `--build`, `--yes` |
| `docker-install.ps1` | Windows Docker Desktop | `-InstallPath`, `-Port`, `-TimeZone`, `-Build`, `-Yes` |

The Docker Desktop installers use bridge networking and publish the selected HTTP port. Add printers manually by address and explicitly enable any virtual-printer ports you need.

## Configuration and data

The default `all` role serves HTTP on port 8000 and runs the elected workers. The image uses `/data` for SQLite, signing and encryption keys, and application files. The Compose file keeps the existing `layercove_data` and `layercove_logs` volume names. Back up these volumes and any externally supplied keys before upgrading.

See [the environment example](../.env.example) for PostgreSQL, shared secrets, reverse proxies and additional roles. If you use an ingress or custom DNS name, add its hostname to `LAYERCOVE_TRUSTED_HOSTS`. Keep the same keys across all instances.

## Updating

Read [`../UPDATING.md`](../UPDATING.md) before changing a deployment. Never use `docker compose down -v` during an update because it deletes named volumes.

```bash
cd /path/to/layercove
docker compose pull
docker compose up -d
docker compose ps
docker compose logs -f layercove
```

## Requirements and boundaries

- Docker Engine with Compose v2 supporting `up --wait`, or Docker Desktop.
- LayerCove is intended for a trusted private network or authenticated access layer. Do not publish Moonraker or printer endpoints directly.

Report installation issues at <https://github.com/Timpan4/layercove/issues>.
