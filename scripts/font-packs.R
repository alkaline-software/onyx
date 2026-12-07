#!/usr/bin/env Rscript
# The faces Onyx fetches when asked, as packs: a zip a face of its files
# and its license from crates/onyx-app/assets/fonts, in dist/fonts/, and
# crates/onyx-core/src/packs.rs written again with each zip's size and
# SHA-256, which the app checks a pack against (onyx-core's faces.rs).
#
#   Rscript scripts/font-packs.R [--publish]
#
# --publish puts the zips on the repository's release tagged `fonts`, a
# prerelease made the first time, replacing those there. The app built
# with this packs.rs takes only these zips: publish them with it.

args <- commandArgs(FALSE)
setwd(file.path(dirname(normalizePath(sub("^--file=", "", grep("^--file=", args, value = TRUE)))), ".."))
flags <- commandArgs(TRUE)
fonts <- "crates/onyx-app/assets/fonts"
out <- "dist/fonts"

# A face's key (its tile's, fonts.rs), the files' prefix and its license.
packs <- list(
  c("literata", "Literata", "Literata-OFL.txt"),
  c("newsreader", "Newsreader", "Newsreader-OFL.txt"),
  c("lora", "Lora", "Lora-OFL.txt"),
  c("source-sans", "SourceSans3", "SourceSans3-OFL.txt"),
  c("inter", "Inter", "Inter-OFL.txt"),
  c("geist", "Geist", "Geist-OFL.txt"),
  c("geist-mono", "GeistMono", "GeistMono-OFL.txt"),
  c("plex-mono", "IBMPlexMono", "IBMPlexMono-OFL.txt"),
  c("maple", "MapleMono", "MapleMono-OFL.txt"),
  c("noto-sans-sc", "NotoSansSC", "NotoCJK-OFL.txt"),
  c("wenkai", "LXGWWenKai", "LXGWWenKai-OFL.txt")
)

dir.create(out, recursive = TRUE, showWarnings = FALSE)
rows <- character()
for (p in packs) {
  faces <- list.files(fonts, sprintf("^%s-[A-Za-z]+\\.(ttf|otf)$", p[2]), full.names = TRUE)
  if (!length(faces)) stop("font-packs: no files for ", p[1])
  zip_file <- file.path(out, paste0(p[1], ".zip"))
  unlink(zip_file)
  zip(zip_file, c(faces, file.path(fonts, p[3])), flags = "-j9Xq")
  bytes <- file.size(zip_file)
  sum <- paste(as.character(openssl::sha256(file(zip_file))), collapse = "")
  rows <- c(rows, sprintf('    Pack { key: "%s", bytes: %d, sha256: "%s" },', p[1], bytes, sum))
  cat(sprintf("%-14s %6.1f MB\n", p[1], bytes / 1e6))
}

writeLines(c(
  "//! The packs on the `fonts` release, each with its size and SHA-256.",
  "//! Written by `scripts/font-packs.R` with the zips: edit that, not this.",
  "",
  "use crate::faces::Pack;",
  "",
  "pub const PACKS: &[Pack] = &[",
  rows,
  "];"
), "crates/onyx-core/src/packs.rs")
cat("wrote crates/onyx-core/src/packs.rs\n")

if ("--publish" %in% flags) {
  gh <- function(...) system2("gh", c(...), stdout = TRUE, stderr = TRUE)
  there <- suppressWarnings(gh("release", "view", "fonts", "--json", "tagName"))
  if (!is.null(attr(there, "status"))) {
    made <- gh("release", "create", "fonts", "--prerelease", "--title", "Fonts", "--notes", shQuote("The faces Onyx fetches when one is chosen in Settings, Font. Each is under the SIL Open Font License, which is in its zip."))
    if (!is.null(attr(made, "status"))) stop("font-packs: ", paste(made, collapse = "\n"))
  }
  sent <- gh("release", "upload", "fonts", "--clobber", file.path(out, paste0(vapply(packs, `[`, "", 1), ".zip")))
  if (!is.null(attr(sent, "status"))) stop("font-packs: ", paste(sent, collapse = "\n"))
  cat("published", length(packs), "packs on the fonts release\n")
}
