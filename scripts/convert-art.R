#!/usr/bin/env Rscript
# The drawings of the From Obsidian window (`shell/obsidian.rs`), into
# assets/icons/convert: a folder, the mark of the app whose it is (Obsidian's
# crystal, Onyx's note on its pebble), and the arrow between the two. All in the garden's hand (scripts/garden.R):
# hairlines, a flat tint and a pencil's strokes. The window paints a picture
# in one color, so each layer is what is one color, its lines' strength in
# their opacity.

out <- file.path("crates", "onyx-app", "assets", "icons", "convert")
dir.create(out, recursive = TRUE, showWarnings = FALSE)

svg <- function(name, w, h, body, line = 1.5) {
  head <- sprintf('<svg xmlns="http://www.w3.org/2000/svg" width="%d" height="%d" viewBox="0 0 %d %d" fill="none" stroke="currentColor" stroke-width="%s" stroke-linecap="round" stroke-linejoin="round">', w, h, w, h, line)
  writeLines(paste0(head, paste(body, collapse = ""), "</svg>"), file.path(out, paste0(name, ".svg")))
}
path <- function(d, ...) {
  a <- list(...)
  paste0('<path d="', d, '"', paste0(" ", gsub("_", "-", names(a)), '="', unlist(a), '"', collapse = ""), "/>")
}
solid <- function(d, opacity = 1) path(d, fill = "currentColor", stroke = "none", fill_opacity = opacity)
stroke <- function(d, opacity = 1, width = NULL) if (is.null(width)) path(d, stroke_opacity = opacity) else path(d, stroke_opacity = opacity, stroke_width = width)

# The folder, 132 by 100: its back with the tab, and its front, a little
# lower, over it.
back <- "M9 37.6V21a9 9 0 0 1 9 -9h25a9 9 0 0 1 6.6 2.9l5.2 5.7a9 9 0 0 0 6.6 2.9H114a9 9 0 0 1 9 9V37.6"
front <- "M6 44a9 9 0 0 1 9 -9H117a9 9 0 0 1 9 9L124.4 82a9 9 0 0 1 -9 8.600H16.600a9 9 0 0 1 -9 -8.600Z"
svg("folder-back", 132, 100, solid(paste0(back, "V60H9Z")))
svg("folder-front", 132, 100, solid(front))
svg("folder-line", 132, 100, c(stroke(back), stroke(front)))

# What stands on a folder's front is the app's mark as a sketch of it: the
# shape of its icon, in the folder's own line and tints. `mark` sets a drawing
# `high` units high about (cx, cy) on the front's middle, and `pt` is a point
# of the window in its units, so a line is as thick as the folder's.
HIGH <- 47
mark <- function(body, cx, cy, high) {
  k <- HIGH / high
  sprintf('<g transform="translate(%.3f %.3f) scale(%.5f)">%s</g>', 66 - cx * k, 63 - cy * k, k, paste(body, collapse = ""))
}

# Obsidian's crystal: the outline and the four facets of its icon, measured on
# it at 1024, the facets one tint in four strengths.
pt <- 686 / HIGH
ridge <- "C566 224 560 250 543 282C522 320 497 362 497 428C497 478 510 524 528 574"
brow <- "C600 577 652 625 695 712"
facets <- list(
  high = paste0("M552 176", ridge, "C492 570 460 574 420 584C408 535 380 483 316 445L333 326C335 314 341 305 350 297L490 173C508 157 536 157 552 176Z"),
  right = paste0("M552 176", ridge, brow, "L762 607C767 599 767 589 761 580C738 549 711 511 699 474C689 443 685 405 684 359C684 348 681 339 675 331Z"),
  left = "M316 445C380 483 408 535 420 584C437 650 423 722 380 801C374 799 370 796 366 792L247 668C234 654 231 633 239 615Z",
  low = paste0("M420 584C460 574 492 570 528 574", brow, "C682 738 674 764 669 797C665 832 634 854 603 845C565 835 518 815 468 811L396 806C390 805 385 804 380 801C423 722 437 650 420 584Z")
)
rim <- "M552 176L675 331C681 339 684 348 684 359C685 405 689 443 699 474C711 511 738 549 761 580C767 589 767 599 762 607L695 712C682 738 674 764 669 797C665 832 634 854 603 845C565 835 518 815 468 811L396 806C384 805 374 801 366 792L247 668C234 654 231 633 239 615L316 445L333 326C335 314 341 305 350 297L490 173C508 157 536 157 552 176Z"
# The tint is dark on the light folder and light on the dark one, so each has
# its own strengths, and the crystal is lit from above on both.
shades <- function(high, right, left, low) mark(c(solid(facets$high, high), solid(facets$right, right), solid(facets$left, left), solid(facets$low, low)), 500, 505, 686)
svg("crystal-tint", 132, 100, shades(0.22, 0.5, 0.72, 0.95))
svg("crystal-tint-dark", 132, 100, shades(0.95, 0.7, 0.42, 0.26))
svg("crystal-line", 132, 100, mark(c(
  stroke(rim, 1, 1.5 * pt),
  stroke(paste0("M552 176", ridge), 0.75, 1.1 * pt), stroke(paste0("M316 445C380 483 408 535 420 584C460 574 492 570 528 574", brow), 0.75, 1.1 * pt), stroke("M420 584C437 650 423 722 380 801", 0.75, 1.1 * pt),
  stroke("M612 372C608 412 612 448 622 482M650 420C652 446 658 468 666 490", 0.45, 0.9 * pt), stroke("M392 366L382 420", 0.45, 0.9 * pt)
), 500, 505, 686))

# Onyx's: the note and its pen on the plump pebble, where scripts/icon/icon.html
# has them in its box of 100, the pen a little stouter so its line has room.
pt <- 63 / HIGH
curve <- function(t, inset = 0) {
  n <- ifelse(sin(t) < 0, 2.3, 2.2); b <- ifelse(sin(t) < 0, 20, 17)
  paste(sprintf("%.2f %.2f", 54 + (33 - inset) * sign(cos(t)) * abs(cos(t))^(2 / n), 66 + (b - inset) * sign(sin(t)) * abs(sin(t))^(2 / n)), collapse = "L")
}
arc <- function(from, to, inset) paste0("M", curve(seq(from, to, length.out = 40) * pi, inset))
stone <- paste0("M", curve(2 * pi * (0:119) / 120), "Z")
sheet <- function(...) { a <- list(...); paste0('<rect x="24" y="24" width="44" height="44" rx="4"', paste0(" ", gsub("_", "-", names(a)), '="', unlist(a), '"', collapse = ""), "/>") }
tilt <- function(body) sprintf('<g transform="rotate(%.3f 46 46)">%s</g>', -0.1 * 180 / pi, paste(body, collapse = ""))
pen <- "M58.500 46L61.300 37.800L77.600 21.500A3.700 3.700 0 0 1 82.900 26.800L66.600 43.100Z"
# What is behind stops where what is before it begins.
behind <- function(id, cut) paste0('<mask id="', id, '" maskUnits="userSpaceOnUse" x="0" y="0" width="100" height="100"><rect width="100" height="100" fill="#fff" stroke="none"/>', cut, "</mask>")
black <- 'fill="#000" stroke="none"'
pen_cut <- behind("p", sprintf('<path d="%s" %s/>', pen, black))
all_cut <- behind("a", paste0(tilt(sheet(fill = "#000", stroke = "none")), sprintf('<path d="%s" %s/>', pen, black)))
masked <- function(id, body) paste0('<g mask="url(#', id, ')">', paste(body, collapse = ""), "</g>")
writing <- function(y, to) stroke(sprintf("M32 %sH%s", y, to), 1, 1.9 * pt)
svg("note-tint", 132, 100, mark(c(all_cut, masked("a", solid(stone, 0.85)), solid(pen, 0.85)), 54, 53, 63))
svg("note-paper", 132, 100, mark(c(pen_cut, masked("p", tilt(sheet(fill = "currentColor", stroke = "none")))), 54, 53, 63))
svg("note-mark", 132, 100, mark(c(pen_cut, masked("p", tilt(writing(46.500, 57)))), 54, 53, 63))
svg("note-line", 132, 100, mark(c(
  pen_cut, all_cut,
  masked("a", c(stroke(stone, 1, 1.5 * pt), stroke(arc(0.28, 0.62, 4.200), 0.5, 0.9 * pt), stroke(arc(0.36, 0.52, 7.200), 0.5, 0.9 * pt))),
  masked("p", tilt(c(sheet(stroke_width = 1.5 * pt), writing(36, 56), writing(57, 50)))),
  stroke(pen, 1, 1.4 * pt), stroke("M61.300 37.800L66.600 43.100", 0.75, 1 * pt)
), 54, 53, 63))
# The light on the pebble's far shoulder, two strokes in the paper's color.
svg("note-shine", 132, 100, mark(c(all_cut, masked("a", c(stroke(arc(-0.27, -0.06, 4), 1, 1.3 * pt), stroke(arc(-0.020, 0.030, 4), 1, 1.3 * pt)))), 54, 53, 63))

# The arrow, 152 by 56: one line that rises a little on its way over, and a
# head of two curved strokes turned as the line is where it ends.
end <- c(144, 33); lean <- atan2(11, 48)
barb <- function(side) {
  turn <- function(x, y) sprintf("%.2f %.2f", end[1] + x * cos(lean) - y * sin(lean), end[2] + x * sin(lean) + y * cos(lean))
  paste0("M", turn(0, 0), "C", turn(-4, -1.4 * side), " ", turn(-7, -4.1 * side), " ", turn(-9.200, -8 * side))
}
svg("trail", 152, 56, c(path("M8 33C56 22 96 22 144 33", stroke_width = 1.75), path(paste0(barb(1), barb(-1)), stroke_width = 1.75)))

# Obsidian's crystal as an icon of the window's, 24 by 24 in their line: for
# From Obsidian… wherever it is offered.
k <- 19 / 686
icon <- c(
  '<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round">',
  sprintf('<g transform="translate(%.3f %.3f) scale(%.5f)" stroke-width="%.1f">', 12 - 500 * k, 12 - 505 * k, k, 1.75 / k),
  sprintf('<path d="%s"/><path d="M552 176%sM316 445C380 483 408 535 420 584C460 574 492 570 528 574%sM420 584C437 650 423 722 380 801" stroke-width="%.1f"/></g></svg>', rim, ridge, brow, 1.35 / k)
)
writeLines(paste(icon, collapse = ""), file.path("crates", "onyx-app", "assets", "icons", "crystal.svg"))
