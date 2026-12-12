# Updating LayerCove

Use Docker Compose for a single host or the [Kubernetes example](deploy/kubernetes/README.md) for multiple instances. Before an update, create a backup through **Settings → Backup**, record the running image digest and preserve a separate copy of the database, data volume and application keys.

LayerCove does not open Bambuddy or BambuTrack databases implicitly. If `bambuddy.db` or `bambutrack.db` is in the data directory and `DATABASE_URL` is unset, LayerCove refuses to start. Export the old data and move the file out, or set `DATABASE_URL` to a new database. Backup restore also rejects archives that contain either file. The default SQLite database is `layercove.db`.

## First upgrade to the Rust service

The Rust migration targets the current LayerCove 0.2.5 schema. There is no general migration chain for older Bambuddy databases. Rehearse the upgrade with a disposable copy and disconnected devices first.

The image starts as UID and GID 1000 by default. Check the owner and permissions of existing data, log and backup mounts before replacing the image. When those mounts already belong to a different service account, pass its numeric IDs to Docker, for example `--user 1004:1004`, or set `user: "1004:1004"` in Compose. A non-root entrypoint cannot change ownership and does not apply `PUID` or `PGID`.

If a local volume needs initialization, run the migration with `--user 0:0 -e PUID=1004 -e PGID=1004` using your chosen IDs. The shipped Compose file uses this mode. The entrypoint checks access as the service account, repairs inaccessible directories if permitted and drops privileges. For root-squashed network storage, grant access on the storage server before startup.

The Bambu connector verifies the manufacturer's certificate chain and the serial number stored on each printer. Check the serial numbers before upgrading. An unrecognized certificate or a different serial stops the connection before credentials are sent. The [manufacturer certificate bundle](https://github.com/bambulab/BambuStudio/blob/master/resources/cert/printer.cer) is dedicated to these printer connections.

Moonraker HTTPS connections now always verify certificates, including printers saved with `tls_verify: false`. Before upgrading, [configure trust for private certificates](docs/moonraker-configuration.md#configuration) in each LayerCove service. Plain HTTP connections are unchanged.

1. Let active jobs finish, pause dispatch and record any pending commands. Stop every Python instance and the old internal Rust pilot before starting a Rust worker. The old scheduler does not participate in worker election.
2. Keep the original data and log volumes. The new image mounts them at `/data` and `/data/logs`. Stored paths starting with `/app/data/` resolve within the current data directory. Preserve external library mounts at their original absolute paths.
3. Preserve `DATABASE_URL`, `JWT_SECRET_KEY` and `LAYERCOVE_SECRET_ENCRYPTION_KEY` if set. File-backed installs need the original `.jwt_secret` and `.mfa_encryption_key`. Do not replace these files or point different replicas at different keys. Review `APP_URL` and the additional names in `LAYERCOVE_TRUSTED_HOSTS`.
4. With the new image and old workers stopped, run `docker compose run --rm --no-deps -e LAYERCOVE_ROLE=migrate layercove`. Startup also applies pending migrations under a database lock.
5. Start with `LAYERCOVE_ROLE=web docker compose up -d layercove`. Verify `/ready`, login, an archive download, library contents, printer records and the queue. Then run `LAYERCOVE_ROLE=all docker compose up -d layercove` to allow the worker to reconnect. Confirm the printer's actual state before resuming held jobs.

For later Rust-to-Rust upgrades, multiple pods can overlap if the database changes are backward-compatible. Use one shared PostgreSQL database, read-write shared storage and identical secrets. Never run multiple SQLite pods against a shared volume.

## Existing LayerCove deployment

1. Record the current image and resolved configuration:

   ```bash
   docker compose images
   (umask 077 && docker compose config > compose.before.yml)
   ```

2. Download the current Compose file beside the existing one and review local ports, mounts, and environment values before replacing anything:

   ```bash
   curl -fsSL https://raw.githubusercontent.com/Timpan4/layercove/main/docker-compose.yml \
     -o docker-compose.yml.next
   diff -u docker-compose.yml docker-compose.yml.next
   docker compose -f docker-compose.yml.next config >/dev/null
   ```

3. Merge the reviewed changes, then pull and recreate without deleting volumes:

   ```bash
   docker compose pull
   docker compose up -d
   docker compose ps
   curl --fail http://localhost:8000/ready
   ```

Pin a release tag or digest instead of `latest` when reproducible production updates are required.

## Verify a backup before upgrading

**Protect the backup ZIP like a password.** The Rust service includes the active encryption key as `.mfa_encryption_key`, even when the key comes from an environment variable. Anyone with the ZIP can decrypt the settings it contains. Restrict access and encrypt the ZIP when storing or transferring it.

Restore to a disposable instance first. Stop all workers and direct traffic only to a single isolated `web` process during restore. The API returns HTTP 409 while another process owns the worker lock. With Compose, switch to `LAYERCOVE_ROLE=web docker compose up -d layercove`, use the restore page and check that the restored settings and files open. Keep workers off on the disposable instance.

During restore, LayerCove uses the key in the ZIP to decrypt saved settings and encrypts them again with the destination’s active key. Keep the destination key in place. If an older ZIP omits the key, the destination needs the original encryption key to read encrypted settings. Preserve the original keys separately for an in-place upgrade or rollback.

Restore validates the database and encrypted settings before replacing data. If the server reports an incomplete rollback, inspect the retained restore directory under the data root before proceeding.

Restored pending print jobs stay in the queue and require a manual start. Check which jobs already ran before starting them.

Backup creation and restore use the same limits of 4 GiB uncompressed and 65,535 ZIP entries, counting both files and directories. Set `BACKUP_RESTORE_MAX_UNCOMPRESSED_BYTES` and `BACKUP_RESTORE_MAX_ENTRIES` in the environment or `.env` before starting LayerCove to change these limits. Allow space for extraction and staging on the destination filesystems.

## Optional bundled Spoolman

The bundled service is opt-in and does not change existing external Spoolman settings. It uses the pinned `ghcr.io/donkie/spoolman:0.21.0` image and the durable `spoolman_data` named volume. It has no `depends_on` relationship with LayerCove, so stopping, restoring, or upgrading it does not block LayerCove startup or normal printer operation.

Enable it only when wanted:

```bash
docker compose --profile spoolman pull
docker compose --profile spoolman up -d
docker compose --profile spoolman ps
```

It publishes `127.0.0.1:7912` only, so it is not reachable from the LAN or Internet. After `docker compose --profile spoolman ps` reports healthy, open **Settings → Filament → Filament Tracking**, choose Spoolman, and set **Spoolman URL** to `http://127.0.0.1:7912` on Linux when LayerCove uses the default host networking. On Docker Desktop, where the Compose instructions require bridge networking, use the private Compose service address `http://spoolman:8000` instead. Spoolman itself has no built-in authentication; retain the loopback binding, or put it behind an authenticated reverse proxy if deliberately exposing it. Do not change an existing external URL unless migrating its data separately.

### Spoolman backup, restore, upgrade, and rollback

Download the volume helper beside `docker-compose.yml` before the first backup or restore, and refresh it whenever you update the Compose file:

```bash
mkdir -p scripts
curl -fsSL https://raw.githubusercontent.com/Timpan4/layercove/main/scripts/spoolman_volume.py \
  -o scripts/spoolman_volume.py
```

Back up while the service is stopped so the SQLite database is consistent. Backup runs as the invoking host UID with Spoolman's service GID, which lets it write the host archive and publish it group-readable as `0640`; restore runs as Spoolman's default service UID/GID so it can read that archive and keep restored files writable when the normal entrypoint starts the server. The archive contains only Spoolman data; it does not touch `layercove_data`, `layercove_logs`, or an external Spoolman instance.

```bash
# Backup
docker compose --profile spoolman stop spoolman
docker compose --profile spoolman run --rm --no-deps --user "$(id -u):1000" --entrypoint python \
  -v "$PWD:/backup" -v "$PWD/scripts:/layercove-scripts:ro" spoolman \
  /layercove-scripts/spoolman_volume.py backup \
  /home/app/.local/share/spoolman /backup/spoolman-data-backup.tgz
docker compose --profile spoolman up -d spoolman

# Restore (validates and stages the archive before replacing live data)
docker compose --profile spoolman stop spoolman
docker compose --profile spoolman run --rm --no-deps --user 1000:1000 --entrypoint python \
  -v "$PWD:/backup:ro" -v "$PWD/scripts:/layercove-scripts:ro" spoolman \
  /layercove-scripts/spoolman_volume.py restore \
  /home/app/.local/share/spoolman /backup/spoolman-data-backup.tgz && \
  docker compose --profile spoolman up -d spoolman
```

If restore fails, leave Spoolman stopped and read the error before retrying. A message naming `.layercove-restore-rollback` means automatic rollback also failed but the complete pre-restore snapshot remains in that directory; repair the volume or copy that snapshot out before running another restore or starting Spoolman.

Before an upgrade, make that backup and record the current image with `docker compose --profile spoolman images spoolman`. Change only the pinned `spoolman` image tag after reviewing the [Spoolman release notes](https://github.com/Donkie/Spoolman/releases), then run `docker compose --profile spoolman pull spoolman && docker compose --profile spoolman up -d spoolman`. If a schema migration makes the previous image incompatible, restore the pre-upgrade archive first, set the recorded image tag, and recreate the `spoolman` service. Never use `docker compose down -v`; it deletes named volumes.

## Fresh deployment

```bash
mkdir layercove && cd layercove
curl -fsSLO https://raw.githubusercontent.com/Timpan4/layercove/main/docker-compose.yml
docker compose config
docker compose pull
docker compose up -d
```

Linux host networking enables printer discovery. Docker Desktop users must comment `network_mode: host`, enable the documented port mapping, and add printers manually by address. The scripts under [`install/`](install/) automate this setup.

## Rollback

Stop every new worker before reverting. For the first cutover, restore the matching pre-upgrade database, files and keys as one set. Set the image to the recorded tag or digest, then recreate the container.

```bash
docker compose pull
docker compose up -d
```

Never run `docker compose down -v`: `-v` deletes the named data volumes.

## Post-update checks

- Open `/health` and the frontend.
- Confirm printers, queue/history, archive, and inventory settings are present.
- Verify no credentials were copied into logs or support output.
- Keep the previous image reference and backup until a representative upload and dispatch succeeds.

For source-maintainer synchronization with upstream Bambuddy, use [`docs/upstream-sync.md`](docs/upstream-sync.md). Those development instructions are not deployment update commands.
