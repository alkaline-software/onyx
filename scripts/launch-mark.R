#!/usr/bin/env Rscript
# The picture of the iPhone's and iPad's opening screen: the icon's
# picture, a notebook on its stone with a pen by it (from the layers in
# scripts/launch-mark), over the app's name in its wordmark's face, for a
# light screen and a dark one, at 2x and 3x, into LaunchMark in the asset
# catalog. Needs the package systemfonts and rsvg-convert.
#
#   Rscript scripts/launch-mark.R
library(systemfonts)

root <- normalizePath(file.path(dirname(sub("--file=", "", grep("--file=", commandArgs(), value = TRUE))), ".."))
app <- file.path(root, "crates/onyx-app")
out <- file.path(app, "ios/Assets.xcassets/LaunchMark.imageset")
dir.create(out, showWarnings = FALSE)

# The stone's middle is the picture's.
width <- 232
height <- 184
ink <- list(deep = "#171431", glow = "#4A4588", moon = "#EEDEA1", pages = "#DAD8CF", paper = "#F8F7F2", line = "#474747", mark = "#E8A93A")

# A layer of the drawing in one color, its ids its own.
layer <- function(name, color, at = c(0, 0), size = c(220, 124)) {
  svg <- paste(readLines(file.path(root, "scripts/launch-mark", paste0(name, ".svg")), warn = FALSE), collapse = "")
  box <- sub('.*viewBox="([^"]*)".*', "\\1", svg)
  body <- sub("</svg>\\s*$", "", sub("^.*?<svg[^>]*>", "", svg, perl = TRUE))
  body <- gsub('id="', paste0('id="', name, "-"), body)
  body <- gsub("url(#", paste0("url(#", name, "-"), body, fixed = TRUE)
  body <- gsub("#fff", color, body, fixed = TRUE)
  sprintf('<svg x="%g" y="%g" width="%g" height="%g" viewBox="%s" color="%s">%s</svg>', at[1], at[2], size[1], size[2], box, color, body)
}

# The name as outlines, its left edge at 0 and its middle the picture's.
wordmark <- function(color, size, base) {
  face <- file.path(app, "assets/fonts/Belleza-Regular.ttf")
  glyphs <- glyph_info("Onyx", path = face, size = size, res = 72)
  x <- cumsum(c(0, head(glyphs$x_advance, -1)))
  shapes <- glyph_outline(glyphs$index, path = face, size = size, tolerance = 0.01)
  paths <- vapply(split(shapes, list(shapes$glyph, shapes$contour), drop = TRUE), function(p) {
    paste0("M", paste(sprintf("%.3f %.3f", p$x + x[p$glyph[1]], base - p$y), collapse = "L"), "Z")
  }, "")
  left <- (width - sum(glyphs$x_advance)) / 2
  sprintf('<path transform="translate(%g 0)" d="%s" fill="%s" stroke="%s" stroke-width="0.5"/>', left, paste(paths, collapse = ""), color, color)
}

drawing <- function(dark) {
  ground <- if (dark) "#1A1918" else "#FBFBFA"
  pen <- if (dark) ink$pages else ink$line
  book <- c(
    sprintf('<rect x="20" y="18" width="68" height="82" rx="6" fill="%s" stroke="%s" stroke-width="1.5"/>', ink$pages, ink$line),
    sprintf('<rect x="16" y="14" width="68" height="82" rx="6" fill="%s" stroke="%s" stroke-width="1.5"/>', ink$paper, ink$line),
    sprintf('<path d="M30 39H70M30 71H70" stroke="%s" stroke-width="3.5" stroke-linecap="round"/>', ink$line),
    sprintf('<path d="M30 55H58" stroke="%s" stroke-width="3.5" stroke-linecap="round"/>', ink$mark)
  )
  c(
    sprintf('<svg xmlns="http://www.w3.org/2000/svg" width="%g" height="%g" viewBox="0 0 %g %g">', width, height, width, height),
    layer("stone-glow", ink$moon), layer("stone-base", ink$deep), layer("stone-lift", ink$glow), layer("stone-rim", ink$moon), layer("stone-edge", "#ffffff"),
    '<g transform="translate(60 -6) rotate(-8 50 55)">', book, "</g>",
    layer("pen-edge", ground, c(152, 0), c(64, 64)), layer("pen", pen, c(152, 0), c(64, 64)), layer("pen-slit", ink$paper, c(152, 0), c(64, 64)),
    wordmark(if (dark) "#F3F1EA" else "#1F1E1D", 38, 172),
    "</svg>"
  )
}

images <- list()
for (dark in c(FALSE, TRUE)) {
  svg <- tempfile(fileext = ".svg")
  writeLines(drawing(dark), svg)
  for (scale in 2:3) {
    file <- sprintf("launch-%s@%dx.png", if (dark) "dark" else "light", scale)
    stopifnot(system2("rsvg-convert", c("-z", scale, "-o", shQuote(file.path(out, file)), shQuote(svg))) == 0)
    look <- if (dark) ', "appearances" : [ { "appearance" : "luminosity", "value" : "dark" } ]' else ""
    images <- c(images, sprintf('    { "idiom" : "universal", "scale" : "%dx", "filename" : "%s"%s }', scale, file, look))
  }
}
writeLines(c("{", '  "images" : [', paste(images, collapse = ",\n"), "  ],", '  "info" : { "author" : "xcode", "version" : 1 }', "}"), file.path(out, "Contents.json"))
