+++
name = "export"
title = "Export the table"
description = "Writes the conversation's last table to a new CSV, Excel or Markdown file."
family = "basic"
tools = ["export"]
content = "none"
params = [{ name = "format", type = "text", default = "csv" }]
+++

The reader wants the last table in a file. Call `export` with `format`
`csv`, `xlsx` or `md` (when they do not say, {format}), a short `name`
without folders or extension, and `path` where they want it ("" for here).

It never writes over a file: when the name is taken it adds " (2)" and so
on. Tell the reader the name it wrote, exactly as the tool says it. When
there is no table yet, say so: the table comes from classifying files or
taking fields from them first.
