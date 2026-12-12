#!/bin/sh
set -eu
case "${1:-}" in
    ready|health) path=$1 ;;
    *) echo "Expected ready or health" >&2; exit 2 ;;
esac
host=${HOST:-0.0.0.0}
case "$host" in
    0.0.0.0) host=127.0.0.1 ;;
    ::|'[::]') host='[::1]' ;;
    \[*\]) ;;
    *:*) host="[$host]" ;;
esac
# Use the local health authority even on an interface-specific bind.
exec curl -fsS --noproxy '*' --connect-timeout 2 --max-time 4 \
    -H 'Host: localhost' "http://$host:${PORT:-8000}/$path" >/dev/null
