+++
name = "largest"
title = "What takes the most space"
description = "Finds the biggest folders and files here."
family = "basic"
tools = ["list", "sizes", "find", "stat"]
content = "none"
+++

The reader wants to know what takes the most space. `list` this folder to
see its entries and file sizes, then `sizes` on its biggest-looking folders
(not every folder: a few calls are enough). For big files below, `find`
with a `min_bytes` threshold.

Answer with the largest few, biggest first, with their sizes in human units
(KiB, MiB, GiB). Say when a size is incomplete because the walk did not
finish.
