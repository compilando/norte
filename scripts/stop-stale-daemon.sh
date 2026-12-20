#!/usr/bin/env bash
# After `just link`/`just link-gui`: a daemon still running a binary of THIS
# tree is the OLD build — it reports the same protocol version and silently
# ignores whatever the new clients added (2026-12-20: `fs.list { sized }`
# looked "still broken" against one). Stop it with --handover so the open
# frontends reconnect to a fresh one. A daemon from anywhere else (an
# installed release) is never touched.
#
# Usage: scripts/stop-stale-daemon.sh <tree-root>
set -uo pipefail
root="$(cd "${1:-.}" && pwd)"
found=0
for d in /proc/[0-9]*; do
    exe="$(readlink "$d/exe" 2>/dev/null)" || continue
    case "$exe" in
        "$root"/target/*/norte | "$root"/target/*/norte" (deleted)") ;;
        *) continue ;;
    esac
    # Only the daemon, not `norte ls` or another one-shot command.
    mapfile -d '' argv <"$d/cmdline" 2>/dev/null || continue
    [ "${argv[1]:-}" = daemon ] && [ "${argv[2]:-}" = run ] || continue
    socket=()
    for ((i = 3; i < ${#argv[@]}; i++)); do
        [ "${argv[$i]}" = --socket ] && socket=(--socket "${argv[$((i + 1))]}")
    done
    found=1
    pid="${d#/proc/}"
    echo "stale daemon (pid $pid, $exe): asking it to hand over"
    if ! "$root/target/debug/norte" daemon stop --handover "${socket[@]}"; then
        echo "  it did not stop (live tasks?): stop it yourself with 'norte daemon stop'" >&2
    fi
done
[ "$found" = 0 ] && echo "no daemon of this tree running"
exit 0
