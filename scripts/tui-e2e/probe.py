#!/usr/bin/env python3
"""Reads a `tmux capture-pane -e -p` screen of ntc and answers one question.

    probe.py cursor   the text of the cursor row in the pane with the keys
    probe.py lit      the title of every top border drawn in the focus color
    probe.py screen   the plain text

The focus color is the default theme's accent (95;175;215): the panel with
the keys draws its border in it, and its cursor row as its background. A
pane WITHOUT the keys draws its cursor in another color, so `cursor` names
the row the arrows would move.
"""

import re
import sys

FOCUS = (95, 175, 215)
SGR = re.compile(r"\x1b\[([0-9;]*)m")


def cells(line):
    """(char, fg, bg) for each character, following the SGR state."""
    fg = bg = None
    out = []
    at = 0
    for m in SGR.finditer(line):
        out.extend((c, fg, bg) for c in line[at : m.start()])
        at = m.end()
        params = [int(p) if p else 0 for p in m.group(1).split(";")]
        i = 0
        while i < len(params):
            p = params[i]
            if p == 0:
                fg = bg = None
            elif p in (38, 48) and i + 4 < len(params) and params[i + 1] == 2:
                rgb = tuple(params[i + 2 : i + 5])
                if p == 38:
                    fg = rgb
                else:
                    bg = rgb
                i += 4
            elif p == 39:
                fg = None
            elif p == 49:
                bg = None
            i += 1
    out.extend((c, fg, bg) for c in line[at:])
    return out


def main():
    what = sys.argv[1]
    lines = [cells(l) for l in sys.stdin.read().split("\n")]
    if what == "screen":
        print("\n".join("".join(c for c, _, _ in l) for l in lines))
    elif what == "cursor":
        for l in lines:
            row = "".join(c for c, _, bg in l if bg == FOCUS).strip()
            if row:
                print(row)
                return
    elif what == "lit":
        titles = []
        for l in lines:
            text = "".join(c for c, _, _ in l)
            for m in re.finditer(r"┌([^┐]*)┐", text):
                corner = l[m.start()]
                if corner[1] == FOCUS:
                    titles.append(m.group(1).strip("─ "))
        print(" | ".join(titles))
    else:
        sys.exit(f"unknown probe {what}")


if __name__ == "__main__":
    main()
