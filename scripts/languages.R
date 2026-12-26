# One section of the settings in all eight languages on one sheet, to see what
# meets, is cut or leaves the page (docs/probing.md, Every language).
#   Rscript scripts/languages.R <out.png> <section> [steps]
suppressPackageStartupMessages(library(png))
args <- commandArgs(trailingOnly = TRUE)
stopifnot("an output and a section" = length(args) >= 2)
app <- "Onyx"
binary <- file.path("target", "debug", app)
stopifnot("build it first" = file.exists(binary))
steps <- if (length(args) > 2) args[3] else "x"
langs <- c("en", "zh-Hans", "zh-Hant", "ja", "ko", "fr", "de", "es")
shoot <- function(lang) {
  home <- tempfile("home")
  dir.create(home)
  writeLines('{"app":{"check_updates":false}}', file.path(home, "config.json"))
  shot <- file.path(home, "shot.png")
  env <- paste0(toupper(app), "_", c("HOME", "LANG", "SETTINGS", "GO", "SHOT", "SHOT_WAIT"), "=", shQuote(c(home, lang, args[2], steps, shot, "4000")))
  system2(binary, env = env, stdout = FALSE, stderr = FALSE, timeout = 20)
  if (file.exists(shot)) readPNG(shot)[, , 1:3]
}
shots <- parallel::mclapply(langs, shoot, mc.cores = 4L)
missing <- vapply(shots, is.null, NA)
if (any(missing)) stop("no picture in ", paste(langs[missing], collapse = ", "))
high <- max(vapply(shots, nrow, 1L)) + 16L
wide <- max(vapply(shots, ncol, 1L)) + 16L
sheet <- array(0.5, c(high * 4L, wide * 2L, 3L))
for (i in seq_along(shots)) {
  row <- (i - 1L) %/% 2L * high
  col <- (i - 1L) %% 2L * wide
  sheet[row + seq_len(nrow(shots[[i]])), col + seq_len(ncol(shots[[i]])), ] <- shots[[i]]
}
writePNG(sheet, args[1])
cat("by rows:", langs, "\n")
