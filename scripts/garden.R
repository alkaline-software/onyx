#!/usr/bin/env Rscript
# The drawing over the vault's page (`Shell::garden`): three onyx stones in
# raked sand before a wall, as line pictures a layer each, into
# assets/icons/home. Two of it: wide, 640 by 150, and narrow, 420 by 150,
# for a page with less room (an iPhone, the menu bar note). The wide one's
# hills, wall and sand are drawn once more running on at both sides, 1600
# across, for a page wider than it (`broad`): a horizon from edge to edge,
# the stones in the middle of it.
#
# The window paints a picture in one color, so each layer is what is one
# color, its lines' strength in their opacity, and what is in front covers
# what is behind by being a layer over it. The window moves the pine's crown
# and lets the rings breathe, so those are cropped to themselves; their
# places are in `garden.rs`, which has to agree with the numbers here. The
# sun is the window's own, a circle that rises and sinks.
#
#   Rscript scripts/garden.R
root <- normalizePath(file.path(dirname(sub("--file=", "", grep("--file=", commandArgs(), value = TRUE))), ".."))
out <- file.path(root, "crates/onyx-app/assets/icons/home")

num <- function(v) formatC(round(v, 1), format = "f", digits = 1, drop0trailing = TRUE)
path <- function(x, y, close = FALSE) paste0("M", paste(num(x), num(y), collapse = "L"), if (close) "Z" else "")
stroke <- function(d, opacity = 1) sprintf('<path d="%s" opacity="%s"/>', d, formatC(opacity, format = "g"))
fill <- function(d, opacity = 1) sprintf('<path d="%s" fill="currentColor" stroke="none" opacity="%s"/>', d, formatC(opacity, format = "g"))

# A curve through the points (Catmull-Rom).
smooth <- function(p, n = 12) {
  m <- nrow(p)
  do.call(rbind, c(lapply(seq_len(m - 1), function(i) {
    a <- p[max(i - 1, 1), ]; b <- p[i, ]; c <- p[i + 1, ]; e <- p[min(i + 2, m), ]
    t <- (seq_len(n) - 1) / n
    sapply(1:2, function(k) .5 * (2 * b[k] + (c[k] - a[k]) * t + (2 * a[k] - 5 * b[k] + 4 * c[k] - e[k]) * t^2 + (3 * b[k] - a[k] - 3 * c[k] + e[k]) * t^3))
  }), list(p[m, ])))
}

# A line in the pieces of it that `keep` holds.
pieces <- function(x, y, keep, opacity) {
  runs <- rle(keep)
  to <- cumsum(runs$lengths)
  from <- to - runs$lengths + 1
  unlist(Map(function(a, b, on) if (on && b > a) stroke(path(x[a:b], y[a:b]), opacity), from, to, runs$values))
}

# The icon's stone (scripts/icon/icon.html, mP): flatter over, fuller
# under. `a` is half its width, `h` its height, `flip` drawn the other way
# round, since the shade falls on the side away from the sun.
stone <- function(x, foot, a, h, turn, flip) list(x = x, y = foot - h * .46, a = a, h = h, turn = turn, flip = flip)
on_edge <- function(s, t, inset = 0, k = 1) {
  up <- sin(t) < 0
  n <- ifelse(up, 2.3, 2.2)
  b <- s$h * ifelse(up, .54, .46)
  u <- s$a * (1 - inset) * sign(cos(t)) * abs(cos(t))^(2 / n)
  v <- b * (1 - inset * k) * sign(sin(t)) * abs(sin(t))^(2 / n)
  turn <- if (s$flip) -s$turn else s$turn
  x <- u * cos(turn) - v * sin(turn)
  cbind(s$x + if (s$flip) -x else x, s$y + u * sin(turn) + v * cos(turn))
}
arc <- function(s, from, to, inset = 0, k = 1, n = 44) on_edge(s, pi * seq(from, to, length.out = n + 1), inset, k)
whole <- function(s) { p <- arc(s, 0, 2, n = 120); path(p[, 1], p[, 2], TRUE) }
# The strokes of its shade: how far in, from and to, and how strong.
shade <- function(s) {
  if (s$a < 30) rbind(c(.16, .4, .95, .3))
  else if (s$a < 45) rbind(c(.1, .34, 1.02, .32), c(.22, .46, .94, .24))
  else rbind(c(.07, .3, 1.06, .32), c(.15, .4, 1, .28), c(.23, .5, .94, .22))
}

draw <- function(W, name) {
  narrow <- W < 500
  # How far the drawing behind runs on past either side.
  on <- if (narrow) 0 else 480
  k <- W / 640
  H <- 150
  top <- 58
  # A narrow one is drawn smaller, so its lines are written thicker.
  width <- if (narrow) 1.7 else 1.5
  write <- function(layer, body, box = c(0, 0, W, H), defs = "") {
    writeLines(sprintf('<svg xmlns="http://www.w3.org/2000/svg" width="%s" height="%s" viewBox="%s" fill="none" stroke="currentColor" stroke-width="%s" stroke-linecap="round" stroke-linejoin="round">%s%s</svg>', num(box[3]), num(box[4]), paste(num(box), collapse = " "), width, defs, paste(body, collapse = "")), file.path(out, sprintf("garden-%s-%s.svg", name, layer)))
  }
  sun <- if (narrow) 190 else 292
  big <- if (narrow) stone(280, 124, 52, 50, .02, TRUE) else stone(396, 125, 62, 56, .02, TRUE)
  left <- if (narrow) stone(96, 122, 32, 27, -.03, FALSE) else stone(150, 124, 38, 31, -.03, FALSE)
  small <- if (narrow) stone(358, 139, 20, 17, 0, TRUE) else stone(486, 139, 24, 20, 0, TRUE)
  stones <- list(left, big, small)

  # Behind: the hills, the pine's trunk, the wall with its tiled cap, and
  # the sand raked straight where no ring is.
  hills <- cbind(c(0, 60 * k, 130 * k, 210 * k, 290 * k, 380 * k, 470 * k, 560 * k, W), c(52, 38, 46, 28, 44, 34, 48, 36, 50))
  range <- function(p) { p <- smooth(p); pieces(p[, 1], p[, 2], p[, 2] < top - 9.5, .2) }
  back <- range(hills)
  tx <- W - if (narrow) 72 else 80
  trunk <- c(stroke(sprintf("M%s %sC%s 44 %s 36 %s 20M%s 42C%s 36 %s 34 %s 26M%s 34C%s 32 %s 30 %s 32", tx + 5, top - 9, tx + 2, tx - 12, tx - 6, tx + 2, tx + 12, tx + 20, tx + 26, tx - 6, tx - 18, tx - 26, tx - 34), .7))
  back <- c(back, trunk)
  back <- c(back, stroke(sprintf("M4 %sH%sL%s %sH1Z", top - 9, W - 4, W - 1, top - 3), .75), stroke(sprintf("M4 %sV%sH%sV%s", top - 3, top + 9, W - 4, top - 3), .6))
  for (u in seq(16, W - 9, 12)) back <- c(back, stroke(path(c(u, u + if (u < W / 2) -1 else 1), c(top - 8, top - 3)), .28))
  # Rings: their middle, the first one's reach, the step out, how many.
  rings <- list(
    big = list(x = big$x, y = 125 - 11 - if (narrow) 1 else 0, a = big$a - 4, b = 13, step = if (narrow) 10 else 13, n = 6),
    left = list(x = left$x, y = if (narrow) 115 else 117, a = left$a - 3, b = 9, step = if (narrow) 8 else 10, n = 5)
  )
  reach <- function(r, n) c(r$a + 5 + n * r$step, r$b + 3 + n * r$step * .56)
  inside <- function(x, y, r, n) { m <- reach(r, n); ((x - r$x) / m[1])^2 + ((y - r$y) / m[2])^2 < 1 }
  rake <- function(from, to) {
    x <- seq(from, to, 2)
    rows <- seq(top + 17, H - 1, 6.2)
    unlist(lapply(seq_along(rows), function(i) {
      y <- rows[i] + 1.1 * sin(x * .018 + (i - 1) * .4)
      keep <- !(inside(x, rows[i], rings$big, 6) | inside(x, rows[i], rings$left, 5))
      pieces(x, y, keep, if ((i - 1) %% 3) .25 else .38)
    }))
  }
  write("back", c(back, rake(0, W)))
  if (on > 0) {
    # The same land going on: the hills lower as they are farther, the wall
    # and the sand past both edges of the picture.
    far <- rbind(cbind(c(-520, -430, -330, -235, -150, -70), c(47, 39, 48, 35, 45, 40)), hills[-c(1, nrow(hills)), ], cbind(c(700, 785, 880, 975, 1070, 1160), c(42, 47, 33, 45, 38, 48)))
    over <- 8
    tiles <- vapply(seq(16 - on, W + on, 12), function(u) stroke(path(c(u, u + if (u < W / 2) -1 else 1), c(top - 8, top - 3)), .28), "")
    wall <- c(stroke(sprintf("M%s %sH%s", -on - over, top - 9, W + on + over), .75), stroke(sprintf("M%s %sH%s", -on - over, top - 3, W + on + over), .75), stroke(sprintf("M%s %sH%s", -on - over, top + 9, W + on + over), .6))
    write("broad", c(range(far), trunk, wall, tiles, rake(-on, W + on)), c(-on, 0, W + 2 * on, H))
  }

  # The crown: each tuft over the one before it. Filled in the page's
  # ground, to cover the hills and the trunk, then its lines.
  tufts <- cbind(c(-6, -38, 28, 8), c(14, 27, 20, 27), c(15, 17, 16, 12))
  tuft <- apply(tufts, 1, function(q) sprintf("M%s %sq%s %s %s %sq%s %s %s 0q%s 0 %s %sz", num(tx + q[1] - q[3]), num(q[2] + 4), num(q[3] * .12), num(-q[3] * .5), num(q[3] * .5), num(-q[3] * .48), num(q[3] * .4), num(-q[3] * .42), num(q[3] * .85), num(q[3] * .55), num(q[3] * .65), num(q[3] * .48)))
  crown <- c(tx - 62, 0, 112, 40)
  write("crown-fill", vapply(tuft, fill, ""), crown)
  box <- sprintf('x="%s" y="0" width="112" height="40"', num(crown[1]))
  masks <- vapply(1:3, function(i) sprintf('<mask id="m%d" maskUnits="userSpaceOnUse" %s><rect %s fill="#fff" stroke="none"/>%s</mask>', i, box, box, paste(sprintf('<path d="%s" fill="#000" stroke="none"/>', tuft[(i + 1):4]), collapse = "")), "")
  lines <- vapply(1:4, function(i) {
    q <- tufts[i, ]
    body <- paste0(stroke(tuft[i], .7), stroke(sprintf("M%s %sl3 -4M%s %sl3 -4M%s %sl2 -4", num(tx + q[1] - q[3] * .4), num(q[2] + 1), num(tx + q[1] + q[3] * .1), num(q[2]), num(tx + q[1] + q[3] * .5), num(q[2] + 1)), .3))
    if (i < 4) sprintf('<g mask="url(#m%d)">%s</g>', i, body) else body
  }, "")
  write("crown", lines, crown, paste0("<defs>", paste(masks, collapse = ""), "</defs>"))

  # The rings, in three sets that breathe apart, each cut to the sand.
  t <- seq(0, 2 * pi, length.out = 181)
  for (which in names(rings)) {
    r <- rings[[which]]
    most <- reach(r, r$n)[1] + 6
    for (set in 0:2) {
      body <- character()
      for (n in Filter(function(n) min(n %/% 2, 2) == set, 0:r$n)) {
        m <- reach(r, n)
        x <- r$x + m[1] * cos(t)
        y <- r$y + m[2] * sin(t)
        keep <- y > top + 8 & y < H + 4
        if (which == "left") keep <- keep & !inside(x, y, rings$big, 6)
        body <- c(body, pieces(x, y, keep, if (n %% 2) .27 else .42))
      }
      write(sprintf("ring-%s-%d", which, set), body, c(r$x - most, 64, 2 * most, 92))
    }
  }

  # The stones: their shade's tone whole, the lighter tone over it but
  # where it turns from the sun, the pencil's strokes, and the edge.
  from <- left$x - left$a - 6
  box <- c(from, 64, small$x + small$a + 6 - from, 80)
  write("stone-shade", vapply(stones, function(s) fill(whole(s)), ""), box)
  clips <- vapply(1:3, function(i) sprintf('<clipPath id="c%d"><path d="%s"/></clipPath>', i, whole(stones[[i]])), "")
  write("stone", vapply(1:3, function(i) {
    s <- stones[[i]]
    s$x <- s$x + s$a * if (s$flip) -.13 else .13
    s$y <- s$y - s$h * .17
    sprintf('<g clip-path="url(#c%d)">%s</g>', i, fill(whole(s)))
  }, ""), box, paste0("<defs>", paste(clips, collapse = ""), "</defs>"))
  write("stone-pencil", unlist(lapply(stones, function(s) apply(shade(s), 1, function(q) { p <- arc(s, q[2], q[3], q[1], 1.15); stroke(path(p[, 1], p[, 2]), q[4]) }))), box)
  write("stone-edge", vapply(stones, function(s) stroke(whole(s), .78), ""), box)
  cat(name, "pine", tx, "rings", unlist(lapply(rings, function(r) c(r$x, r$y, reach(r, r$n)[1] + 6))), "stones", box, "sun", sun, "\n")
}
draw(640, "wide")
draw(420, "narrow")

# The garden's right side by itself, for the sidebar while there is no vault
# to show (`garden::corner`): the wide drawing's big stone and the small one by
# it, in their rings, whole here where there is no wall to cut them. 290 by
# 130, drawn at `at` of that, its lines written thicker by as much.
corner <- function(at = .72) {
  box <- c(251, 50, 290, 130)
  stones <- list(stone(396, 125, 62, 56, .02, TRUE), stone(486, 139, 24, 20, 0, TRUE))
  write <- function(layer, body, defs = "") writeLines(sprintf('<svg xmlns="http://www.w3.org/2000/svg" width="%d" height="%d" viewBox="%s" fill="none" stroke="currentColor" stroke-width="%s" stroke-linecap="round" stroke-linejoin="round"><defs>%s</defs>%s</svg>', box[3], box[4], paste(box, collapse = " "), num(1.5 / at), paste(defs, collapse = ""), paste(body, collapse = "")), file.path(out, sprintf("corner-%s.svg", layer)))
  t <- seq(0, 2 * pi, length.out = 181)
  # In the sets the wide drawing has, which breathe apart.
  for (set in 0:2) write(sprintf("ring-%d", set), vapply(Filter(function(n) min(n %/% 2, 2) == set, 0:6), function(n) stroke(path(396 + (63 + 13 * n) * cos(t), 114 + (16 + 13 * .56 * n) * sin(t), TRUE), if (n %% 2) .27 else .42), ""))
  write("stone-shade", vapply(stones, function(s) fill(whole(s)), ""))
  clips <- vapply(1:2, function(i) sprintf('<clipPath id="c%d"><path d="%s"/></clipPath>', i, whole(stones[[i]])), "")
  write("stone", vapply(1:2, function(i) {
    s <- stones[[i]]
    s$x <- s$x - s$a * .13
    s$y <- s$y - s$h * .17
    sprintf('<g clip-path="url(#c%d)">%s</g>', i, fill(whole(s)))
  }, ""), clips)
  write("stone-pencil", unlist(lapply(stones, function(s) apply(shade(s), 1, function(q) { p <- arc(s, q[2], q[3], q[1], 1.15); stroke(path(p[, 1], p[, 2]), q[4]) }))))
  write("stone-edge", vapply(stones, function(s) stroke(whole(s), .78), ""))
}
corner()
