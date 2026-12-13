#!/usr/bin/env Rscript
# The drawings of the From Obsidian window (`shell/obsidian.rs`), into
# assets/icons/convert: a folder, the mark of the app whose it is (Obsidian's
# crystal, Onyx's note on its pebble), and the arrow between the two, five
# lines raked through sand. The folder and the arrow are in the garden's hand
# (scripts/garden.R), hairlines and a flat tint, and take the window's colors:
# an icon is painted in one color, so each layer is what is one color, its
# lines' strength in their opacity.

out <- file.path("crates", "onyx-app", "assets", "icons", "convert")
dir.create(out, recursive = TRUE, showWarnings = FALSE)

svg <- function(name, w, h, body, line = 1.5) {
  head <- sprintf('<svg xmlns="http://www.w3.org/2000/svg" width="%d" height="%d" viewBox="0 0 %d %d" fill="none" stroke="currentColor" stroke-width="%s" stroke-linecap="round" stroke-linejoin="round">', w, h, w, h, line)
  writeLines(paste0(head, paste(body, collapse = ""), "</svg>"), file.path(out, paste0(name, ".svg")))
}
path <- function(d, ...) {
  a <- list(...)
  if (!length(a)) return(paste0('<path d="', d, '"/>'))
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

# What stands on a folder's front is the app's own mark, in its own colors,
# so each is one picture, 46 high about the front's middle (66, 63).
picture <- function(name, defs, body) {
  head <- '<svg xmlns="http://www.w3.org/2000/svg" width="132" height="100" viewBox="0 0 132 100" fill="none">'
  writeLines(paste0(head, "<defs>", paste(defs, collapse = ""), "</defs>", paste(body, collapse = ""), "</svg>"), file.path(out, paste0(name, ".svg")))
}
place <- function(body, cx, cy, high) {
  k <- 46 / high
  sprintf('<g transform="translate(%.3f %.3f) scale(%.5f)">%s</g>', 66 - cx * k, 63 - cy * k, k, paste(body, collapse = ""))
}
stops <- function(...) { a <- list(...); paste0(vapply(a, function(s) sprintf('<stop offset="%s" stop-color="%s" stop-opacity="%s"/>', s[1], s[2], if (length(s) > 2) s[3] else "1"), ""), collapse = "") }
glow <- function(id, cx, cy, r, ..., turn = "") sprintf('<radialGradient id="%s" gradientUnits="userSpaceOnUse" cx="%s" cy="%s" r="%s"%s>%s</radialGradient>', id, cx, cy, r, if (nzchar(turn)) sprintf(' gradientTransform="%s"', turn) else "", stops(...))
fill <- function(d, with, ...) path(d, fill = with, ...)

# Obsidian's crystal, traced from its app icon at 1024: four facets, each
# lit from one end, and the light along the edges the two upper ones share
# with the rest.
ridge <- "C565 218 562 242 543 280C524 317 497 362 497 428C497 478 510 524 528.500 572"
brow <- "C600 577 652 625 695 712"
facets <- list(
  high = paste0("M555 179", ridge, "C492 570 460 574 420 584C408 535 380 483 316 445L333.500 326C335.500 314 341 305.500 350 297.500L490 173C508 157.500 538 158 555 179Z"),
  right = paste0("M555 179", ridge, brow, "L762 607C767 599 767 589 761 580.500C738 549 711 511 699 474C689.500 443 685.500 405 684.500 359C684 348 681 339 675 331Z"),
  left = "M316 445C380 483 408 535 420 584C437 650 423 722 380 801C374.500 799 370 796 366 792L247 668C234 654 231 633 239 615Z",
  low = paste0("M420 584C460 574 492 570 528.500 572", brow, "C682 738 674 764 669.500 797C665 832 634 854.500 603 845.500C565 835 518 815.500 468 811.500L396 806C390 805.500 385 804 380 801C423 722 437 650 420 584Z")
)
picture("obsidian", c(
  glow("high", 415, 590, 430, c(0, "#dfd3fb"), c(1, "#a985ef")),
  glow("right", 650, 640, 470, c(0, "#b496f3"), c(0.55, "#9468ea"), c(1, "#7a40e4")),
  glow("left", 372, 800, 330, c(0, "#a27fec"), c(0.5, "#6d40cd"), c(1, "#5f2aca")),
  glow("low", 620, 850, 340, c(0, "#8f65e6"), c(0.55, "#643ac1"), c(1, "#4f22a9")),
  '<clipPath id="crystal">', vapply(facets, function(d) path(d), ""), "</clipPath>"
), place(c(
  fill(facets$high, "url(#high)"), fill(facets$right, "url(#right)"), fill(facets$left, "url(#left)"), fill(facets$low, "url(#low)"),
  '<g clip-path="url(#crystal)">',
  path(paste0("M555 179", ridge), stroke = "#d9c9fa", stroke_width = 7, stroke_opacity = 0.75),
  path("M316 445C380 483 408 535 420 584C460 574 492 570 528.500 572", stroke = "#efe8fe", stroke_width = 8, stroke_linejoin = "round"),
  path(paste0("M528.500 572", brow), stroke = "#c3a9f6", stroke_width = 8),
  path("M420 584C437 650 423 722 380 801", stroke = "#a78be0", stroke_width = 7, stroke_opacity = 0.6), "</g>"
), 500, 505, 686))

# Onyx's: the note and its pen on the moonlit pebble, the measures and the
# colors of scripts/icon/icon.html, in its box of 100.
NAVY <- "#2b2556"; AMBER <- "#ffb83e"; DEEP <- "#171431"; LIFT <- "#4a4588"; TEAL <- "#6FB9C4"
G <- list(cx = 54, cy = 66, a = 33, bt = 20, bb = 17)
rim <- function(t, inset = 0, k = 1) {
  n <- ifelse(sin(t) < 0, 2.3, 2.2); b <- ifelse(sin(t) < 0, G$bt, G$bb)
  list(x = G$cx + G$a * (1 - inset) * sign(cos(t)) * abs(cos(t))^(2 / n), y = G$cy + b * (1 - inset * k) * sign(sin(t)) * abs(sin(t))^(2 / n))
}
shape <- function(x, y) paste0("M", paste(sprintf("%.2f %.2f", x, y), collapse = "L"), "Z")
stone <- do.call(shape, rim(2 * pi * (0:119) / 120))
crescent <- function(t0, t1, inset, w, k, taper = 0.8) {
  j <- (0:40) / 40; t <- t0 + (t1 - t0) * j
  o <- rim(t, inset, k); i <- rim(t, inset + w * pmax(0, sin(pi * j))^taper, k)
  shape(c(o$x, rev(i$x)), c(o$y, rev(i$y)))
}
# The light on the rim is soft: one crescent in another, the widest faintest.
streak <- function(t0, t1, w, a, taper) vapply(0:4, function(i) {
  f <- 1 - i / 5; grow <- w * (0.35 + 0.65 * f)
  fill(crescent(t0 * pi, t1 * pi, (w - grow) / 2, grow, 1.1, taper), "#fff", fill_opacity = round(a / 5 * 1.6 * (1 - f * 0.4), 3))
}, "")
tilt <- sprintf('<g transform="rotate(%.3f 46 46)">', -0.1 * 180 / pi)
writing <- function(y, to, ink) path(sprintf("M32 %sH%s", y, to), stroke = ink, stroke_width = 4.5, stroke_linecap = "round")
picture("onyx", c(
  glow("ground", 0, 0, G$a * 1.05, c(0, TEAL, 0.5), c(1, TEAL, 0), turn = sprintf("translate(%s %s) scale(1 0.16)", G$cx, G$cy + G$bb * 1.05)),
  glow("lift", G$cx + G$a * 0.4, G$cy - G$bt * 0.55, G$a * 0.95, c(0, LIFT), c(1, LIFT, 0)),
  sprintf('<clipPath id="stone"><path d="%s"/></clipPath>', stone)
), place(c(
  sprintf('<ellipse cx="%s" cy="%s" rx="%s" ry="%s" fill="url(#ground)"/>', G$cx, G$cy + G$bb * 1.05, G$a * 1.05, G$a * 1.05 * 0.16),
  fill(stone, DEEP), fill(stone, "url(#lift)"),
  '<g clip-path="url(#stone)">', fill(crescent(0.15 * pi, 0.85 * pi, 0, 0.08, 1.3), TEAL, fill_opacity = 0.55), streak(-0.55, 0.05, 0.1, 0.55, 1.1), streak(-0.45, -0.05, 0.035, 0.9, 1.2), "</g>",
  tilt, sprintf('<rect x="24" y="24" width="44" height="44" rx="2" fill="#fff" stroke="%s" stroke-width="2.6"/>', NAVY), writing(37, 62, NAVY), writing(47, 58, AMBER), writing(57, 54, NAVY), "</g>",
  '<g transform="translate(52 18) scale(0.85)">',
  path("M12.1 24.1L31.1 5.1A2.7 2.7 0 0 1 34.9 8.900L15.9 27.9L7 33Z", fill = NAVY, stroke = NAVY, stroke_width = 1.2, stroke_linejoin = "round"),
  path("M8.5 31.5L11.600 28.4", stroke = "#fff", stroke_width = 1.1, stroke_linecap = "round"), "</g>"
), 54, 53, 63))

# The arrow, 152 by 56: a line with a head, and two at either side of it that
# keep its curve and begin later and end sooner.
wave <- function(from, to, dy, n = 60) {
  x <- seq(from, to, length.out = n)
  y <- 28 + dy + 3.200 * sin((x - 6) / 138 * 2 * pi) * (1 - abs(dy) / 40)
  paste0("M", paste(sprintf("%.2f %.2f", x, y), collapse = "L"))
}
lines <- c(
  stroke(wave(6, 144, 0), 1, 1.75),
  stroke("M134.500 18.500L144.500 28L134.500 37.500", 1, 1.75),
  stroke(wave(18, 126, -7.500), 0.55, 1.25), stroke(wave(18, 126, 7.500), 0.55, 1.25),
  stroke(wave(38, 106, -14.500), 0.28, 1.25), stroke(wave(38, 106, 14.500), 0.28, 1.25)
)
svg("trail", 152, 56, lines)
