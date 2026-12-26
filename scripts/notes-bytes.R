#!/usr/bin/env Rscript
# Whether a note opened and left alone is the same file, byte for byte, and
# one written in has only the line written in changed. Every kind of note that
# reads one way and may be written another is made in a vault of its own in the
# system's temporary folder and opened by the built app.
#
#   Rscript scripts/notes-bytes.R [path to the app's binary]

app <- commandArgs(TRUE)
app <- normalizePath(if (length(app)) app[1] else "target/debug/Onyx")
root <- tempfile("onyx-notes-")
dir.create(root)
root <- normalizePath(root)
utf8 <- function(x) charToRaw(enc2utf8(x))
notes <- list(
  "Front matter" = utf8("---\ntitle: \"A: b\"\ntags:   [one,  two]\nempty:\n---\n\n# Head\n\nWords.\n"),
  "Windows ends" = utf8("# Head\r\n\r\nOne line.\r\n- a\r\n- b\r\n"),
  "Mixed ends" = utf8("One\r\nTwo\nThree\r\n\r\nFour\n"),
  "No end" = utf8("Words\n\nLast line with no break"),
  "Many ends" = utf8("Words\n\n\n\n\n"),
  "Tabs" = utf8("- a\n\t- b\n\t\t- c\n\n\tcode\n\nA\tB\n"),
  "Trailing spaces" = utf8("One  \nTwo   \n   \n\n  Three\n"),
  "HTML" = utf8("<div align=\"center\">\n  <img src='a.png' width=200>\n</div>\n\nA <kbd>K</kbd> &amp; &nbsp; <!-- a note -->\n"),
  "Table" = utf8("|a|b |\n|:-|--:|\n| 1|2|\n|long cell here|\n\nA|B\n-|-\n1|2\n"),
  "Callouts" = utf8("> [!note]- Folded\n> Words\n>\n> > in\n\n::: {.callout-tip}\nTip\n:::\n\n> [!WARNING]\n> Look\n"),
  "Lists" = utf8("1) one\n2) two\n   * in\n   + in\n     - [ ] do\n     - [x] done\n10. ten\n"),
  "Chinese" = utf8("# \u6807\u9898\n\n\u4e2d\u6587\u548c English \u6df7\u6392\u3002\u65e5\u672c\u8a9e\u3001\ud55c\uad6d\uc5b4\u3002\n\n- \u7b2c\u4e00\n"),
  "Emoji and marks" = utf8("e\u0301 \u00e9 \U0001F469\u200D\U0001F4BB\u200B\u00a0x\n"),
  "Marks" = utf8("*a* _b_ __c__ **d** ~~e~~ ==f== `g` ``h ` i`` $x^2$ [l](<a b.md> \"t\") [[Note|n]] ![[p.png|100]] ^id\n\n***\n___\nSetext\n===\n\n[r]: http://a.b\n[^1]: Foot\n"),
  "Code" = utf8("```{r}\n#| echo: false\nx <- 1\n```\n\n~~~\n```\n~~~\n\n$$\na = b\n$$\n"),
  "Mark at the head" = c(as.raw(c(0xef, 0xbb, 0xbf)), utf8("# Head\n\nWords\n")),
  "Empty" = raw(0)
)

run <- function(name, steps, vault) {
  home <- file.path(root, "home")
  unlink(home, recursive = TRUE)
  dir.create(home)
  writeLines(sprintf('{"app":{"container":"%s","check_updates":false}}', root), file.path(home, "config.json"))
  env <- c(ONYX_HOME = home, ONYX_VAULT = vault, ONYX_NOTE = file.path(vault, paste0(name, ".md")), ONYX_GO = steps, ONYX_SHOT = file.path(root, "shot.png"), ONYX_LANG = "en")
  suppressWarnings(system2(app, stdout = file.path(root, "out.txt"), stderr = file.path(root, "out.txt"), env = paste0(names(env), "=", shQuote(env)), timeout = 90))
}
bytes <- function(f) readBin(f, "raw", file.size(f))
# A text's lines with their own ends.
lines_of <- function(b) {
  if (!length(b)) return(list())
  ends <- which(b == as.raw(10))
  from <- c(1, ends + 1)
  to <- c(ends, length(b))
  Map(function(a, z) b[a:z], from[from <= length(b)], to[from <= length(b)])
}

vault <- file.path(root, "Vault")
fresh <- function() {
  unlink(vault, recursive = TRUE)
  dir.create(vault)
  for (n in names(notes)) writeBin(notes[[n]], file.path(vault, paste0(n, ".md")))
}
wrong <- character()
for (n in names(notes)) {
  file <- file.path(vault, paste0(n, ".md"))
  fresh()
  run(n, "focus;wait=1200;source;wait=700;source;wait=2600", vault)
  if (!identical(bytes(file), notes[[n]])) wrong <- c(wrong, paste0(n, ": changed by being looked at"))
  fresh()
  run(n, "focus;wait=900;end;type=Zq;wait=3200", vault)
  was <- lines_of(notes[[n]])
  now <- lines_of(bytes(file))
  typed <- grepl("Zq", vapply(now, function(l) rawToChar(l[l != as.raw(0)]), ""), useBytes = TRUE)
  # Words typed under a table are parted from it by a line of their own, or
  # they would be a row of it.
  if (sum(typed) == 1 && length(now) > length(was) + 1 && which(typed) > 1 && identical(now[[which(typed) - 1]], as.raw(10))) {
    now <- now[-(which(typed) - 1)]
    typed <- grepl("Zq", vapply(now, function(l) rawToChar(l[l != as.raw(0)]), ""), useBytes = TRUE)
  }
  kept <- now[!typed]
  most <- length(kept)
  if (sum(typed) != 1) {
    wrong <- c(wrong, paste0(n, ": what was typed is on ", sum(typed), " lines"))
  } else if (!identical(kept, was[seq_len(min(most, length(was)))]) || length(was) - most > 1) {
    wrong <- c(wrong, paste0(n, ": more than its last line changed"))
  }
  cat(if (any(startsWith(wrong, paste0(n, ":")))) "WRONG " else "ok    ", n, "\n", sep = "")
}
unlink(root, recursive = TRUE)
if (length(wrong)) {
  cat(wrong, sep = "\n")
  quit(status = 1)
}
