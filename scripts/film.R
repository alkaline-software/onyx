# A motion's frames one under another, to see that each goes on from the one
# before it (docs/probing.md, A motion in frames).
#   Rscript scripts/film.R <out.png> <x,y,w,h in points> <frame.png> <frame.png> ...
suppressPackageStartupMessages(library(png))
args <- commandArgs(trailingOnly = TRUE)
stopifnot("an output, a box and at least two frames" = length(args) >= 4)
box <- as.integer(strsplit(args[2], ",")[[1]]) * 2L # pictures are at two pixels a point
frames <- lapply(args[-(1:2)], function(f) {
  p <- readPNG(f)
  rows <- (box[2] + 1L):min(box[2] + box[4], dim(p)[1])
  cols <- (box[1] + 1L):min(box[1] + box[3], dim(p)[2])
  p[rows, cols, 1:3]
})
high <- dim(frames[[1]])[1]
out <- array(0.5, c(length(frames) * (high + 4L), dim(frames[[1]])[2], 3L))
for (i in seq_along(frames)) out[(i - 1L) * (high + 4L) + seq_len(high), , ] <- frames[[i]]
writePNG(out, args[1])
