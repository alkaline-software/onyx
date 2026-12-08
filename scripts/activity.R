#!/usr/bin/env Rscript
# A process's idle cost on an iPhone or an iPad, from Instruments' Activity
# Monitor (docs/ios.md, Checking): its CPU time, memory and idle wakeups at
# each of the trace's samples, and over the span asked.
#   xcrun xctrace record --device <id> --template 'Activity Monitor' \
#     --all-processes --time-limit 30s --output idle.trace
#   Rscript scripts/activity.R idle.trace [process] [from s] [to s]
library(xml2)
a <- commandArgs(TRUE)
proc <- if (length(a) > 1) a[2] else "Onyx"
from <- if (length(a) > 2) as.numeric(a[3]) else 10
to <- if (length(a) > 3) as.numeric(a[4]) else Inf
xml <- system2("xcrun", c("xctrace", "export", "--input", shQuote(a[1]), "--xpath",
  shQuote("/trace-toc/run[@number=\"1\"]/data/table[@schema=\"activity-monitor-process-live\"]")), stdout = TRUE, stderr = FALSE)
x <- read_xml(paste(xml, collapse = "\n"))
byid <- xml_find_all(x, "//*[@id]")
fmt <- setNames(xml_attr(byid, "fmt"), xml_attr(byid, "id"))
txt <- setNames(xml_text(byid), xml_attr(byid, "id"))
cols <- xml_text(xml_find_all(x, "//schema/col/mnemonic"))
cell <- function(n, raw) { r <- xml_attr(n, "ref"); if (!is.na(r)) (if (raw) txt[[r]] else fmt[[r]]) else if (raw) xml_text(n) else xml_attr(n, "fmt") }
rows <- lapply(xml_find_all(x, "//row"), function(r) {
  k <- xml_children(r)
  list(fmt = setNames(vapply(k, cell, "", raw = FALSE), cols[seq_along(k)]), raw = setNames(vapply(k, cell, "", raw = TRUE), cols[seq_along(k)]))
})
rows <- Filter(function(r) grepl(paste0("^", proc, " "), r$fmt[["process"]]), rows)
t <- vapply(rows, function(r) as.numeric(r$raw[["start"]]) / 1e9, 0)
cpu <- vapply(rows, function(r) as.numeric(r$raw[["cpu-total"]]) / 1e6, 0)
wake <- vapply(rows, function(r) as.numeric(r$raw[["idle-wakeups"]]), 0)
for (r in rows) cat(r$fmt[["start"]], "| CPU time", r$fmt[["cpu-total"]], "| memory", r$fmt[["memory-physical-footprint"]], "| idle wakeups", r$fmt[["idle-wakeups"]], "\n")
span <- which(t >= from & t <= to)
if (length(span) > 1) {
  i <- min(span); j <- max(span); s <- t[j] - t[i]
  cat(sprintf("%s from %.0f s to %.0f s: %.3f%% of a core, %.0f idle wakeups (%.1f a second), memory %s\n", proc, t[i], t[j], (cpu[j] - cpu[i]) / 1000 / s * 100, wake[j] - wake[i], (wake[j] - wake[i]) / s, rows[[j]]$fmt[["memory-physical-footprint"]]))
}
