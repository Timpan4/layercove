#!/bin/sh
# Compose can start as root to initialize named volumes. A pod with a
# pre-provisioned volume and runAsUser skips all ownership changes.
set -eu

if [ -n "${USE_SYSTEM_TRUST_STORE:-}" ]; then
    if [ "$(id -u)" -ne 0 ]; then
        echo "USE_SYSTEM_TRUST_STORE requires root to install custom certificates" >&2
        exit 1
    fi
    if ! ls /usr/local/share/ca-certificates/*.crt >/dev/null 2>&1; then
        echo "No custom .crt files in /usr/local/share/ca-certificates" >&2
        exit 1
    fi
    update-ca-certificates --fresh
    export SSL_CERT_DIR=/etc/ssl/certs
fi

if [ "$(id -u)" -ne 0 ]; then
    exec "$@"
fi

PUID="${PUID:-1000}"
PGID="${PGID:-1000}"
case "$PUID:$PGID" in
    *[!0-9:]*|*:*:*) echo "PUID and PGID must be numeric" >&2; exit 1 ;;
esac

# OpenSSH looks up the local user by UID even with an explicit remote user.
if ! getent passwd "$PUID" >/dev/null; then
    if ! getent group "$PGID" >/dev/null; then
        groupadd --gid "$PGID" "layercove-$PGID"
    fi
    useradd --uid "$PUID" --gid "$PGID" --no-create-home --home-dir /data \
        --shell /usr/sbin/nologin "layercove-$PUID"
fi

# Avoid walking large archives on every restart. Check nested mount points
# separately, since they may have been created by Docker as root.
for dir in /data /data/logs /data/virtual_printer; do
    if [ ! -d "$dir" ] || [ -L "$dir" ]; then continue; fi
    # Root-squashed NFS volumes can be writable through a group or ACL.
    # Preserve their owners if the actual service identity has access.
    if gosu "$PUID:$PGID" sh -es -- "$dir" <<'LC_ACCESS'
        test -r "$1" && test -w "$1" && test -x "$1" || exit 1
        if [ "$1" = /data ] && [ -f /data/layercove.db ]; then
            test -r /data/layercove.db && test -w /data/layercove.db
        fi
LC_ACCESS
    then continue; fi
    chown -R "$PUID:$PGID" "$dir"
done

# gosu execs the binary as PID 1 so SIGTERM reaches its drain handler.
exec gosu "$PUID:$PGID" "$@"
