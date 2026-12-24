# Source this first in a script that runs a heavy build or test suite. It allows
# one at a time per user, so agents in separate worktrees queue instead of
# exhausting CPU and RAM. Set LAYERCOVE_NO_QUEUE=1 to skip the queue.
if [[ -z "${CI:-}${LAYERCOVE_NO_QUEUE:-}" && "${1:-}" != -h && "${1:-}" != --help ]] \
    && command -v flock >/dev/null; then
    lock=${XDG_RUNTIME_DIR:-${TMPDIR:-/tmp}}/layercove-heavy-$UID.lock
    if ! flock --nonblock "$lock" true; then
        echo "Waiting for another LayerCove build or test run to finish." >&2
    fi
    # --close keeps the lock out of compiler daemons that outlive the script.
    LAYERCOVE_NO_QUEUE=1 exec flock --close "$lock" "$BASH" "$0" "$@"
fi
