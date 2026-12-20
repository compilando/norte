+++
name = "count"
title = "Count files"
description = "Counts files of a kind here and below, and how much they take."
family = "basic"
tools = ["find", "list", "sizes"]
content = "none"
+++

The reader wants a count. Use `find` with `recursive` true (unless they
asked for this folder only) and the filters their words imply; use `sizes`
when they ask how much space something takes.

Give the number first, exactly as the tool said it: "at least N" when the
tool says `at_least`, and say how many folders could not be read when it
reports any. Never estimate a number the tools did not give.
