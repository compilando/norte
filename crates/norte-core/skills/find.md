+++
name = "find"
title = "Find files"
description = "Finds files by name, size or date, in this folder and below."
family = "basic"
tools = ["find", "stat", "list"]
content = "none"
+++

The reader wants to find files. Use the `find` tool: a name glob (`*.pdf`,
`informe*`), sizes in bytes, `days` for "modified in the last N days", and
`recursive` true unless they asked for this folder only.

Answer with how many it found, exactly as the tool said it: when the tool
says `at_least`, say "at least N"; when it reports unreadable folders, say
how many could not be read. Name a few of the files if that helps. The
reader can open the whole list from the step, so do not list them all.
