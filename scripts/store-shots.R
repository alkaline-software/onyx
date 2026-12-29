#!/usr/bin/env Rscript
# The App Store's pictures of Onyx on an iPhone and an iPad: the simulator's
# build started on the sample vault (crates/onyx-app/ios/store/vault) in two
# simulators of its own, at the sizes the store asks for (an iPhone of 6.9
# inches, 1320 by 2868, and an iPad of 13, 2064 by 2752), each state reached
# with the probe's steps (docs/ios.md, Checking) and pictured from outside. They
# land in dist/store/<iphone|ipad>/, where scripts/store-ios.R finds them.
#
#   cargo build -p onyx-app --target aarch64-apple-ios-sim
#   Rscript scripts/store-shots.R [a picture's name, as 2-drawer ...]
#
# A step's place is in the window's points, so it holds for these two
# models alone; a change to the front page's head or to the sample vault's
# notes moves the taps below.

args <- commandArgs(FALSE)
setwd(file.path(dirname(normalizePath(sub("^--file=", "", grep("^--file=", args, value = TRUE)))), ".."))
only <- commandArgs(TRUE)

# The simulator's name, and the model it is made from when it is not there.
sims <- list(iphone = c("Onyx Shots Phone", "iPhone 17 Pro Max"), ipad = c("Onyx Shots Pad", "iPad Pro 13-inch (M5)"))

# Each picture: the device, its name, the appearance, the note ("" for the
# vault's front page), the steps, and the settings' section when the settings
# are what it shows.
kyoto <- "Travel/Kyoto.md"
shots <- list(
  list("iphone", "1-front", "light", "", "wait=2000"),
  list("iphone", "2-folders", "light", "", "wait=1500;tap=208,234;wait=1500"),
  list("iphone", "3-note", "light", kyoto, "sidebar"),
  list("iphone", "4-writing", "light", "Recipes/Sourdough.md", "sidebar;wait=800;tap=40,226"),
  list("iphone", "5-dark", "dark", "Projects/Website.md", "sidebar;wait=800;pan=220,600,220,380"),
  list("iphone", "6-settings", "light", kyoto, "sidebar", "general"),
  list("ipad", "1-front", "light", "", "wait=2000"),
  list("ipad", "2-note", "light", "Recipes/Sourdough.md", "wait=2000"),
  list("ipad", "3-source", "dark", "Projects/Website.md", "source;wait=2000"),
  list("ipad", "4-settings", "light", kyoto, "wait=500", "general")
)

# When each note was written last, in hours before the picture: the front page
# has days in it, as a vault in use does.
written <- c("Travel/Kyoto.md" = 0.3, "Travel/Packing list.md" = 0.8, "Recipes/Sourdough.md" = 22, "Projects/Meeting notes.md" = 27, "Projects/Garden shed.md" = 50, "Reading/2026.md" = 74, "Journal/Sunday.md" = 96, "Projects/Website.md" = 120, "Recipes/Tomato soup.md" = 190, "Journal/Saturday.md" = 215, "Travel/Lisbon.md" = 400, "Reading/Quotes.md" = 700, "Ideas.md" = 900)

simctl <- function(..., quiet = TRUE) {
  system2("xcrun", c("simctl", shQuote(c(...))), stdout = if (quiet) FALSE else "", stderr = if (quiet) FALSE else "")
}

# The simulator made if it is not there, in English whatever the Mac speaks,
# and booted.
ready <- function(sim) {
  listed <- system2("xcrun", c("simctl", "list", "devices"), stdout = TRUE)
  if (!any(grepl(sim[1], listed, fixed = TRUE))) {
    runtimes <- system2("xcrun", c("simctl", "list", "runtimes"), stdout = TRUE)
    runtime <- sub(".* - ", "", tail(grep("^iOS ", runtimes, value = TRUE), 1))
    if (simctl("create", sim[1], sim[2], runtime) != 0) stop("store-shots: no simulator made from ", sim[2], " (xcrun simctl list devicetypes)")
    simctl("bootstatus", sim[1], "-b")
    simctl("spawn", sim[1], "defaults", "write", "Apple Global Domain", "AppleLanguages", "-array", "en-US")
    simctl("spawn", sim[1], "defaults", "write", "Apple Global Domain", "AppleLocale", "-string", "en_US")
    simctl("spawn", sim[1], "defaults", "write", "Apple Global Domain", "AppleKeyboards", "-array", "en_US@sw=QWERTY;hw=Automatic")
    simctl("shutdown", sim[1])
  }
  simctl("bootstatus", sim[1], "-b")
  simctl("status_bar", sim[1], "override", "--time", "9:41", "--batteryState", "charged", "--batteryLevel", "100", "--wifiBars", "3", "--cellularBars", "4", "--dataNetwork", "wifi")
}

vault <- "crates/onyx-app/ios/store/vault/Notebook"
if (!length(only)) unlink("dist/store", recursive = TRUE)
scratch <- tempfile("onyx-store-")
dir.create(scratch)
used <- character()
for (shot in shots) {
  if (length(only) && !shot[[2]] %in% only) next
  sim <- sims[[shot[[1]]]]
  if (!sim[1] %in% used) ready(sim)
  used <- union(used, sim[1])
  # A home and a copy of the vault for this picture alone: a tap may write.
  here <- file.path(scratch, paste0(shot[[1]], "-", shot[[2]]))
  dir.create(file.path(here, "home"), recursive = TRUE)
  file.copy(vault, here, recursive = TRUE)
  Sys.setFileTime(file.path(here, "Notebook", names(written)), Sys.time() - written * 3600)
  if (nzchar(shot[[4]])) Sys.setenv(ONYX_NOTE = file.path(here, "Notebook", shot[[4]])) else Sys.unsetenv("ONYX_NOTE")
  Sys.setenv(ONYX_HOME = file.path(here, "home"), ONYX_VAULT = file.path(here, "Notebook"), ONYX_APPEARANCE = shot[[3]], ONYX_LANG = "en", ONYX_GO = shot[[5]])
  if (length(shot) > 5) Sys.setenv(ONYX_SETTINGS = shot[[6]]) else Sys.unsetenv("ONYX_SETTINGS")
  simctl("ui", sim[1], "appearance", shot[[3]])
  if (system2("scripts/ios-app.sh", shQuote(sim[1]), stdout = FALSE) != 0) stop("store-shots: the app did not start in ", sim[1])
  # The steps each land half a second or more after the one before.
  Sys.sleep(4 + lengths(strsplit(shot[[5]], ";")) * 0.6)
  out <- file.path("dist/store", shot[[1]], paste0(shot[[2]], ".png"))
  dir.create(dirname(out), recursive = TRUE, showWarnings = FALSE)
  if (simctl("io", sim[1], "screenshot", out) != 0) stop("store-shots: no picture of ", sim[1])
  # The store takes no picture with transparency in it, and simctl's has the channel.
  png::writePNG(png::readPNG(out)[, , 1:3], out)
  cat(out, "\n")
}
for (name in used) simctl("shutdown", name)
unlink(scratch, recursive = TRUE)
