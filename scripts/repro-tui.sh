#!/usr/bin/env bash
# Reproduce a TUI bug in ONE command: an isolated HOME/XDG sandbox (your real
# config, session and keyring are never read — see the tui-harness note on
# XDG_STATE_HOME), a fixture directory, and `ntc` in a tmux session you then
# drive with `keys` and read with `shot`.
#
#   scripts/repro-tui.sh start <fixture> [columns]   # columns: name,size,mtime
#   scripts/repro-tui.sh keys <tmux keys...>         # e.g. C-F5 Down Enter
#   scripts/repro-tui.sh shot                        # the screen, as text
#   scripts/repro-tui.sh stop
#
# Fixtures: dates (folders/files with distinct mtimes), hidden (dotfiles),
# hostile (non-UTF-8, bidi, very long names), many (5000 files), empty.
# NORTE_REPRO_DIR moves the sandbox (default /tmp/norte-repro); REPRO_W and
# REPRO_H size the terminal (110x30). It runs target/debug/ntc: build first.
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
sb="${NORTE_REPRO_DIR:-/tmp/norte-repro}"
session=norte-repro

fixture() {
    local w="$sb/work"
    case "$1" in
    dates)
        mkdir -p "$w/aaa_old" "$w/bbb_new" "$w/ccc_mid"
        touch -d 2020-01-01 "$w/aaa_old"
        touch -d 2026-12-01 "$w/bbb_new"
        touch -d 2023-06-01 "$w/ccc_mid"
        echo old >"$w/z_old.txt" && touch -d 2019-01-01 "$w/z_old.txt"
        echo newer-and-bigger >"$w/a_new.txt"
        ;;
    hidden)
        mkdir -p "$w/.hidden_dir" "$w/visible_dir"
        echo x >"$w/.dotfile" && echo y >"$w/plain.txt"
        ;;
    hostile)
        mkdir -p "$w"
        echo x >"$w/$(printf 'latin1-\xe9t\xe9')"
        echo x >"$w/$(printf 'bidi-\xe2\x80\xaeexe.txt')"
        echo x >"$w/$(printf 'very-long-%0200d' 0)"
        echo x >"$w/with spaces and 'quotes'"
        ;;
    many)
        mkdir -p "$w"
        for i in $(seq -w 1 5000); do : >"$w/file-$i.txt"; done
        ;;
    empty) mkdir -p "$w" ;;
    *)
        echo "unknown fixture '$1' (dates|hidden|hostile|many|empty)" >&2
        exit 2
        ;;
    esac
}

start() {
    local fx="${1:?fixture}" cols="${2:-}"
    [ -x "$root/target/debug/ntc" ] || {
        echo "no target/debug/ntc: run 'just link' first" >&2
        exit 2
    }
    tmux kill-session -t "$session" 2>/dev/null || true
    rm -rf "$sb"
    mkdir -p "$sb/.config/norte" "$sb/.local/share" "$sb/.cache" "$sb/.local/state" "$sb/run"
    chmod 700 "$sb/run"
    {
        printf '[keymap]\npreset = "%s"\n' "${REPRO_PRESET:-orthodox}"
        if [ -n "$cols" ]; then
            printf '\n[ui.columns]\ndefault = ["%s"]\n' "${cols//,/\", \"}"
        fi
    } >"$sb/.config/norte/norte.toml"
    fixture "$fx"
    tmux new-session -d -s "$session" -x "${REPRO_W:-110}" -y "${REPRO_H:-30}" -c "$sb/work" \
        "env HOME=$sb XDG_CONFIG_HOME=$sb/.config XDG_DATA_HOME=$sb/.local/share \
         XDG_CACHE_HOME=$sb/.cache XDG_STATE_HOME=$sb/.local/state XDG_RUNTIME_DIR=$sb/run \
         $root/target/debug/ntc; echo '[ntc exited]'; sleep 600"
    # Wait for the first real frame (the menu bar), not a fixed sleep.
    for _ in $(seq 1 50); do
        tmux capture-pane -p -t "$session" 2>/dev/null | grep -q 'F9' && break
        sleep 0.2
    done
    shot
}

shot() { tmux capture-pane -p -t "$session"; }

case "${1:-}" in
start) shift && start "$@" ;;
keys) shift && tmux send-keys -t "$session" "$@" && sleep "${REPRO_SETTLE:-0.6}" && shot ;;
shot) shot ;;
stop) tmux kill-session -t "$session" 2>/dev/null || true ;;
*)
    sed -n '2,16p' "$0"
    exit 2
    ;;
esac
