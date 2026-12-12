#!/bin/sh
# Use only a newly created test volume. Keep this compatible with Docker and Podman.
set -eu
runtime=${CONTAINER_RUNTIME:-docker}
image=${1:-layercove:test}
name=$(mktemp -d "${TMPDIR:-/tmp}/layercove-upgrade.XXXXXXXXXX")
rmdir "$name"
volume=$("$runtime" volume create "${name##*/}")
trap '"$runtime" volume rm "$volume" >/dev/null' EXIT
# The service has group access even when the storage host owns the root.
"$runtime" run --rm -i --network none --user 0:0 --entrypoint sh -v "$volume:/data" \
    -e PUID=1004 -e PGID=1004 -e LAYERCOVE_ROLE=migrate "$image" -es <<'LC_PREPARE'
        chown 1003:1004 /data
        chmod 0770 /data
        docker-entrypoint.sh /app/layercove-rs
        test "$(stat -c %u:%g /data)" = 1003:1004
        # Prepare a pre-owned mount for the non-root deployment.
        chown 1004:1004 /data
LC_PREPARE
"$runtime" run --rm -i --network none --user 1004:1004 -v "$volume:/data" \
    -e LAYERCOVE_ROLE=migrate "$image" sh -es <<'LC_UPGRADE'
        test -s /data/layercove.db
        test "$(stat -c %u:%g /data/layercove.db)" = 1004:1004
        exec /app/layercove-rs
LC_UPGRADE
"$runtime" run --rm -i --network none --user 1004:1004 -v "$volume:/data" \
    -e HOST=127.0.0.2 -e PORT=8123 -e LAYERCOVE_ROLE=web "$image" sh -es <<'LC_HEALTH'
        /app/layercove-rs &
        pid=$!
        trap "kill -TERM $pid" EXIT
        for attempt in $(seq 1 20); do
            if /usr/local/bin/layercove-probe ready 2>/dev/null; then
                /usr/local/bin/layercove-probe health
                exit 0
            fi
            sleep 0.25
        done
        echo "Readiness check failed on the configured host" >&2
        exit 1
LC_HEALTH
