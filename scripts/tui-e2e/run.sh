#!/usr/bin/env bash
# The TUI driven as a person drives it: `target/debug/ntc` in a tmux pane,
# keys sent one at a time, the screen read back. The window's twin is
# `scripts/gui-e2e`; the scenarios have the same shape.
#
#   scripts/tui-e2e/run.sh                 # every scenario
#   scripts/tui-e2e/run.sh <file.scn>...   # some
#
# A scenario, one step per line (`#` comments):
#
#   file <rel>            an empty file under the work dir (folders made)
#   config <toml line>    appended to norte.toml
#   start [rel]           ntc in <work>/<rel>
#   key <k> [k...]        tmux key names (Down, Enter, M-o, C-g, F5…), one by one
#   type <text>           literal text
#   wait <seconds>
#   expect-cursor <text>  the cursor row of the panel with the keys contains it
#   expect-lit <text>     a lit (focused) border title contains it
#   expect-unlit <text>   no lit border title contains it
#   expect-screen <text>  the screen contains it
#   expect-no-screen <t>  the screen does not
#   expect-file <rel>     exists under the work dir
#   expect-no-file <rel>
#   shot <name>           the screen as text, kept with the log
#
# Expectations poll for up to EXPECT_SECS (5). Isolated HOME/XDG per run:
# your config, session and keyring are never read. Build first (`just link`).
set -uo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../.." && pwd)"
ntc="$root/target/debug/ntc"
[ -x "$ntc" ] || {
    echo "no target/debug/ntc: run 'just link' first" >&2
    exit 2
}
head="$(git -C "$root" rev-parse --short HEAD 2> /dev/null || true)"
version="$("$ntc" --version)"
if [ -n "$head" ] && [[ $version != *"g$head"* ]]; then
    echo "warning: $version is not HEAD ($head): run 'just link'" >&2
fi
probe="$here/probe.py"
wait_for="${EXPECT_SECS:-5}"

run_one() {
    local scn="$1" name sb session failed=0 line verb rest
    name="$(basename "$scn" .scn)"
    sb="$(mktemp -d /tmp/norte-tui-e2e.XXXXXX)"
    session="norte-tui-e2e-$$-$name"
    mkdir -p "$sb/.config/norte" "$sb/.local/share" "$sb/.cache" "$sb/.local/state" \
        "$sb/run" "$sb/work"
    chmod 700 "$sb/run"
    printf '[keymap]\npreset = "orthodox"\n' > "$sb/.config/norte/norte.toml"
    echo "== $name"

    capture() { tmux capture-pane -e -p -t "$session" 2> /dev/null; }
    ask() { capture | python3 "$probe" "$1"; }
    holds() {
        # holds <probe> <has|lacks> <text>
        local got
        got="$(ask "$1")"
        case "$2" in
        has) [[ $got == *"$3"* ]] ;;
        lacks) [[ $got != *"$3"* ]] ;;
        esac
    }
    expect() {
        local what="$1" how="$2" text="$3" i
        for ((i = 0; i < wait_for * 5; i++)); do
            holds "$what" "$how" "$text" && return 0
            sleep 0.2
        done
        echo "   FAIL $what $how [$text], got [$(ask "$what" | head -c 300)]"
        failed=1
    }
    expect_path() {
        local want="$1" rel="$2" i
        for ((i = 0; i < wait_for * 5; i++)); do
            if [ -e "$sb/work/$rel" ]; then [ "$want" = yes ] && return 0; else [ "$want" = no ] && return 0; fi
            sleep 0.2
        done
        echo "   FAIL file $rel: expected exists=$want"
        failed=1
    }

    while IFS= read -r line || [ -n "$line" ]; do
        [[ -z $line || $line == \#* ]] && continue
        verb="${line%% *}"
        rest=""
        [[ $line == *" "* ]] && rest="${line#* }"
        case "$verb" in
        file) mkdir -p "$(dirname "$sb/work/$rest")" && : > "$sb/work/$rest" ;;
        config) printf '%s\n' "$rest" >> "$sb/.config/norte/norte.toml" ;;
        start)
            tmux new-session -d -s "$session" -x 110 -y 30 -c "$sb/work/$rest" \
                "env HOME=$sb XDG_CONFIG_HOME=$sb/.config XDG_DATA_HOME=$sb/.local/share \
                 XDG_CACHE_HOME=$sb/.cache XDG_STATE_HOME=$sb/.local/state \
                 XDG_RUNTIME_DIR=$sb/run $ntc; echo '[ntc exited]'; sleep 600"
            expect screen has "F9"
            ;;
        key)
            for k in $rest; do
                tmux send-keys -t "$session" "$k"
                sleep 0.2
            done
            ;;
        type) tmux send-keys -t "$session" -l -- "$rest" && sleep 0.3 ;;
        wait) sleep "$rest" ;;
        shot) ask screen > "$sb/$name-$rest.txt" ;;
        expect-cursor) expect cursor has "$rest" ;;
        expect-lit) expect lit has "$rest" ;;
        expect-unlit) expect lit lacks "$rest" ;;
        expect-screen) expect screen has "$rest" ;;
        expect-no-screen) expect screen lacks "$rest" ;;
        expect-file) expect_path yes "$rest" ;;
        expect-no-file) expect_path no "$rest" ;;
        *)
            echo "   unknown step: $line"
            failed=1
            ;;
        esac
    done < "$scn"

    if [ "$failed" = 0 ]; then
        echo "   ok"
    else
        ask screen > "$sb/$name-at-failure.txt"
    fi
    tmux kill-session -t "$session" 2> /dev/null || true
    if [ "$failed" = 0 ]; then
        rm -rf "$sb"
    else
        echo "   screen and sandbox kept in $sb"
    fi
    return "$failed"
}

scenarios=("$@")
[ ${#scenarios[@]} -gt 0 ] || scenarios=("$here"/scenarios/*.scn)
bad=0
for s in "${scenarios[@]}"; do
    run_one "$s" || bad=$((bad + 1))
done
echo "${#scenarios[@]} scenarios, $bad failed"
[ "$bad" = 0 ]
