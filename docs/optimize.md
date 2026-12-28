# Optimization

About keeping Onyx fast and light: how an optimization pass is done, the rules passes have left, and the log of every pass, which is what makes the next one incremental. The studio's method is the standards' `docs/optimize.md`; this page is Onyx's own part of it.

## Rules

- **A pass follows every round of changes.** Once a set of updates is in, a pass looks at what they added before the next set begins, since what is new is where waste comes in. Its measure is the computer's work: nothing computed, copied, read, decoded or woken for that is not used.
- **A pass has three aims:** the best speed; the least use of the computer (CPU, memory, power, wakeups, disk, processes); and nothing Onyx does lost. The third is never traded for the other two: a change that saves time and changes what a person sees or can do is not made.
- **Measured before and after,** the same way both times, and the numbers go in the log. A release build of the commit before the pass is kept beside the new one, and both run on the same scratch vault (`docs/probing.md`). The first guess is often wrong: this pass's first measure blamed the layout for a note idling at 23% CPU, and it was the first grammar check of that note.
- **Incremental.** A pass starts from the log's last entry and looks only at what changed since the commit that entry names (`git diff <commit>..`), plus what an entry left for later. A pass that is not logged did not happen as far as the next one knows.
- **A note is the studio's panes** (`file-core`, `file-view`, `docs/notes.md`), which every product shares: what is slow in them is mended in the standards' copy and goes to all. The rules below that name `Editor`, `Embed` and `Pictures` are of the editor an iPhone and an iPad keep.
- **Nothing slow is asked while a frame is built,** and that includes what a row asks for: a row's call runs once a row a frame, and the window is drawn at every frame of a motion, every key and every blink of a caret. No disk read, `Config::load`, `read_dir`, `is_dir`, JSON parse or copy of a list or of a note's text in `render` or in a row.
- **A frame's time is taken to the window's thread free, not to its paint's end** (`stamp … turn ends` after `shell render begins`, `docs/ios.md`, Checking): on an iPhone a frame whose work took 1.5 ms slept another 6.5 waiting for its drawable, and only the turn's end showed it. The window is paced by a link that brings the drawable with the frame (`vendor/gpui_ios/UPSTREAM.md`).
- **Nothing on the window's thread reads a file whose contents are not on the device** (`vault::at_hand`, one `lstat`). A file in iCloud may be here by its name alone, and its first read waits for the network: a second and more on an iPhone for a note of a few lines. A vault is asked for whole as it is shown (`sys::bring_vault`), and what is pressed or laid out before it has come is waited for off the thread (`Shell::await_note`, `Pictures::waiting`). A Mac keeps its files, so only a device shows it (`docs/ios.md`, What a device showed).
- **A lookup made at every frame is answered from memory,** looked at on the disk again no more often than every half second for another process's write, and at once after Onyx's own: the container's vaults (`library::vault_list`, `container_now`, cleared by `forget_vaults`), a vault's folder looks (`folder_look::ensure`, `LOOK_AGAIN`), the person's picture (`Shell::avatar_files`), the folder sheet's own colors (`Picker::own_colors`).
- **A layout asked for again is answered from what it was.** gpui asks for the editor's layout several times a frame, and once with no width. The editor keeps the key of everything its layout reads (`Editor::layout_inputs`: the text's revision, which no other text in the run has had, its reading, the look, the theme's inks, the width, the mode, the selection while its marks show, the check's marks, the drags, the pictures and frames known) and returns at once when it is unchanged; asked with no width, the last width answers. A line's row is keyed by what it is made of in its own bytes, never by the whole text's offsets, and where lines came or went its row and a code block's colors are found by key, not by index. One layout is kept, so the editor is asked for one width a frame: a box that holds it is given a width within its room (`Shell::sheet_w`), never one over it for `max_w_full` to cut, which lays what is in the box out at the width asked and again at the width cut to, each layout taking the other's place.
- **A picture is read at the size it is drawn,** by the system where it can (`sys::picture_at_most`: ImageIO on a Mac, which reads a JPEG or HEIC from its smaller scales of itself), and two at a time (`layout::DECODING`). A photo of 6000 × 6000 decoded whole is 145 MB, and the allocator keeps what it freed: a vault's assets read at once at launch held 2.1 GB for as long as the app ran. A thumbnail is made only while it can be seen (the Assets card open).
- **A picture is never handed to gpui as a path.** gpui keeps every picture it decodes itself, and its copy on the GPU, until the app quits, and decodes every frame of a GIF before it draws one: a GIF of 360 frames held 4 GB. A picture drawn from a file goes through the cache of the view that shows it (`pictures::Kept`, `pictures::through`: a picture's tab, the viewer, the Assets card's SVGs), which lets it go when the view goes and plays a moving picture a frame at a time, after Emaki's; one Onyx decodes itself (a note's pictures, a card's, a PDF's pages) is an `ImageSource::Render`.
- **A picture leaves the GPU with what showed it,** however that went: a note's editor, a frame and a card each let their pictures go as they are dropped (`on_release`), as a tab closed always did (`let_pictures_go`); a picture the note no longer shows goes after the next layout (`Pictures::met`), and a PDF's pages scrolled out of view but those it showed (`Embed::out_of_sight`). Dropped with the tab alone, a copy stayed in the window's atlas until the app quit.
- **Nothing large is copied to read a little of it, or held whole to pass it on.** A carried font's family is read from its name table where the file lies (`fonts::table_in`), not from a copy of all its tables: the faces of Chinese are 8 to 26 MB each, every face is asked at launch, and the allocator kept 45 MB of the copies it freed for as long as the app ran. A face's pack comes to a file, its sum taken as it comes, and each face goes from it to its own file through a buffer (`faces::fetch`): held whole, Download All left the allocator keeping 97 MB.
- **A file read for many asks is read once.** A PDF is parsed once while it is unchanged, the last few kept (`preview::open_pdf`); its pages are kept within a size (`KEEP_BYTES`), not a count; its text, a glyph and its place each, is read a page at a time where the pointer comes, and whole only for the find or Select All. The vault's files are listed for a picture's source at most every two seconds (`Pictures::files`).
- **An SVG that fills a page is laid at one size and scaled as it is painted** (`Transformation::scale`, `garden::garden`). gpui makes a picture of an SVG for every size it is laid at and keeps it until the app quits: the garden's fourteen layers are 6 MB a width, and a narrow window pulled by its edge kept 150 MB.
- **Nothing on a page that is always there is drawn as a path.** A frame with any path in it costs a pass over the whole window and a picture of its size kept (16 MB at 1200 by 860); a round corner is a quad's border (`widgets::round_corners`).
- **A list is put in order where it changes, not where it is drawn** (`Library::set`): the assets were sorted into their categories at every frame, 1.3 ms of it with 3,000 files.
- **A watch on the disk asks first whether the change matters** (`shelves::stirred`), off the window's thread, from what it remembers of the last look; only then is a vault walked. Many links looked up are looked up in a map by name (`vault::ByName`), never each through the whole list.
- **What the network could not give is not asked again at once.** A link card's page that could not be reached is kept as failed for an hour; one link is fetched once at a time; the cache's names are a hash that stays the same between builds, and files not written for two months go at launch (`link_card::prune`).
- **What the disk takes down one at a time is not waited for by the window.** A file written whole is flushed before it takes the old one's place, 5 ms each, and no number of threads makes that less. Many written in a row are told in what order the disk is to keep them (`paths::write_in_order`, 0.5 ms each), which leaves each old or new and whole as the flush does, and the last is flushed for them all (`vault::settled`). Links that follow a rename are written by a thread of their own (`links::finish`), one note at a time under a lock a second rename has to wait for one note to get, and whatever reads the notes for what they link to waits for all of them (`links::written`).
- **A vault's names are looked up in a map,** a file by its name and a note by its title (`vault::Named`), kept while nothing has come, gone or moved: a note of 400 links asked the list of every file 400 times and copied the list of every note as often.
- **What Onyx never does is left out of the program.** The shared crates' features `office` (a Word document, a workbook and a deck written in) and `formatters` are off here; a file's kind that is only looked at (`Pane::look_at`) needs neither. The release is linked as one (`lto = "fat"`, one part), which leaves out what nothing reaches.
- **A clock runs only while it has something to move, in a window someone can see.** The caret blinks only in the window in front (`Editor::active`), and stops when the menu bar note's window goes (`Editor::window_gone`). Emaki draws nothing for its panel while that is put away or the window is out of sight (`EmakiPanel::sync`). The vault's watcher sleeps until a change comes (`watch_changes`). The toolkit's notifications move on a clock only while one shows (`vendor/gpui-component/UPSTREAM.md`, 83): started with every window and never stopped, it woke an iPad 20 times a second at rest.
- **A change on the disk costs what it changed.** A note's own words changed, an autosave among them, read the note again and walk no tree; a file's times, rights or extended attributes (iCloud and Spotlight touch them all day) are no change (`vault::quiet`).
- **A window that is closed does no work for what it would show.** The menu bar note, closed, takes the main window's typing once as it opens (`MenuNote::catch_up`), not at every key.
- **What a window starts goes with it:** Emaki's copy ends as its panel is let go (its socket closes).

## A pass

1. Read the log's last entry: the commit it covers to, and what it left.
2. List what is new since (`git log`, `git diff` from that commit): the files, and the parts of the window they draw.
3. Find the hot paths in what is new: what `render` and each row call (a disk read, a system call, a lock, a copy of a list or a text, a parse, text shaped); clocks and timers (does anything wake while nothing moves, or while the window is behind another app's or closed); the main thread (does it wait); loops off it (how often they turn, what each turn costs); what grows with use (memory, pictures on the GPU, a list drawn whole, maps never pruned).
4. Time each suspect as it is now, in a release build on a scratch vault (on an iPhone, the release build put on the device with `ONYX_TRACE=1` and `--log`, its steps sent by `ONYX_GO`, `docs/ios.md`, Checking: a simulator runs on the Mac's processor and the Mac's files and says nothing of either): CPU over 20 seconds from the process's CPU time (`ps -o time=`), memory from `footprint`, wakeups from `top -stats idlew`; a frame's parts with `ONYX_TRACE=1`; where the time goes with `sample` on the dev build, which keeps its symbols.
5. Fix the cause, in the place every caller goes through.
6. Time it again, the same way.
7. Check that nothing is lost: `cargo test -p onyx-core -p onyx-app`, and a probe copy of each part changed, in each state it has (`docs/probing.md`).
8. Write the log entry.

## Log

Newest first. Each entry: the version and date, the commits covered, what was looked at, what was found and done with numbers, what was looked at and left as it is, and what was left for later.

### Three pages, links that follow, the garden on a Mac, 2026-12-29

Covers from the entry below (`5f625dc`) to the commit that adds this one: the iPhone's three pages, links that follow a rename (their own work timed itself, in the rules above), the garden and the greeting on a Mac's page and in the menu bar note, one highlight at a time, and the engine. Dev builds of `5f625dc`, of the last commit before this pass and of this pass, turn about, on made-up vaults; the page's rolls and the memory one run each, in a window behind others, which is drawn once as it opens and then by the script.

| | `5f625dc` | Before | This pass |
|---|---|---|---|
| A note that 2,000 link to renamed: the links all on the disk, in the app, two runs | | 13.4, 16.6 s | 3.3, 3.1 s |
| The processor for all of that run, the launch in it | | 3.9, 6.0 s | 2.8, 2.6 s |
| Memory, the vault's page as it opens, the picture of the Dock in it | 115 MB | 143 MB | 123 MB |
| The menu bar note over it | 139 MB | 176 MB | 157 MB |
| A page of 2,500 loose notes rolled 110 screens down | | 146 to 321 MB | to 180 MB |
| The front page, a draw, 2,000 notes in 300 folders; a small vault | 1.1; 0.7 ms | 1.1; 0.7 ms | |
| At rest, the page and the menu bar note | 0.0% | 0.0% | 0.0% |

- **Links on their way to many notes** were each flushed whole, 5 ms of the disk's a note. Each is written in order now, and all are flushed once at the end: a cut of the power still leaves every note old or new, and whole, and there is a quarter of the time for one to come in.
- **The garden held 18 MB after it was drawn.** The allocator of macOS keeps what is freed for as long as the app runs, and one layer is 6,400 by 600 pixels as it is drawn. The engine draws a large SVG in pages it gives back (`vendor/gpui/UPSTREAM.md`, 37).
- **Every note met was laid out as a sheet, and kept,** some 200 KB each. A slip has its words alone, and Recent has every note of the vault on one: a sheet is laid out as one is first drawn, and past 96 those seen longest ago go (`Faces::sheet`). For 2,000 notes read this was 110 ms of the window's thread and 41 MB, and is 1 ms and 2 MB.
- **The list of names** (`names.rs`) was written and flushed at every leaving of the window, whether it said anything new or not; it is compared first, 12.2 ms off the window's thread and 6.8 now, with 5,000 notes and nothing new. Two thousand notes heard at once are looked for in a set, 19.5 ms and 7.
- A picture drawn larger than it is had a line of another picture's color at its edge, seen in the comparison of the pictures and mended in the engine (38).

The iPhone's pages in a simulator, 5,000 notes and 640 files, a debug build on the Mac's processor, a draw at rest and one with the page rolled: Recent 0.31 and 0.45 ms, Folders 0.61 and 0.56, Assets 0.33 and 0.36; 60 MB, and nothing taken at rest. The new part of `bench=` that rolls the vault's page is in `docs/probing.md`.

Looked at and left: the list of names on 5,000 notes is 7 ms at a launch, off the window's thread, and 0.03 ms for a note saved; the sizes of 600 pictures 43 ms the first time and 1.4 ms at each listing after; what was read of 5,000 notes compared on the window's thread, half a millisecond; the garden's layers at their own size in the graphics' memory, 9 MB a window, which a size of each page's own would make less and draw otherwise.

Left for later: every measure on a device; the pointer over the garden, which draws the window at each move as it always has, was not timed.

### Previews by the note's own engine, assets in sight, 2026-12-28

Covers from the entry below to the commit that adds this one: sheets, slips and the assets' shelf (`shell/contents/piles.rs`), a note's top drawn by the editor's engine (`file_view::pane::still`), round clips, Expand All, and the settings. Dev builds, a window of 1080 by 720, a made-up vault of 2,000 notes in 300 folders with 640 assets, the build of the entry below beside this one, turn about.

| | Before | After |
|---|---|---|
| Assets opened, the processor over the first four seconds | 4.0 s | 0.5 to 0.75 s |
| Memory with them open | 182 MB | 151 MB |
| The front page, a draw | 1.0 to 1.1 ms | 1.1 to 1.2 ms |
| The sidebar with every folder open, a draw | | 1.2 ms |
| At rest, on any of them | 0.0% | 0.0% |

- The sidebar made a small square of every picture in the vault as soon as its category was open, and the categories begin open now: 600 pictures read, two at a time, for the fourteen in sight. A row in sight asks for its own (`Library::asked`), and a square let go is let go by the window's graphics too.
- Whether any folder is open and any shut, asked at each draw for Expand All and Collapse All, walked the whole tree; it stops at the first of each.
- A sheet's text is laid out once and kept with its note (`Faces`); its grammar is made ready off the window's thread.

Left for later: every measure on a device.

### One vault's page on every device, 2026-12-28

Covers the vault's page of the iPhone brought to the iPad, the Mac and the menu bar note (`shell/contents.rs`), looked at as it was made. The development build (optimized, with its symbols), a window of 1080 by 720 on two made-up vaults: one of 165 notes, and one of 5,100 in 400 folders with 300 loose.

| The Mac's page | Small | Big |
|---|---|---|
| A draw at rest, the middle and the longest of 60 | 0.5, 1.1 ms | 0.9, 1.5 ms |
| Idle from 12 s for 20 | | 0.0%, 146 MB, 0 wakeups |

- Everything's place is a sum (`lay`), so a frame makes the rows in sight alone; it walked every folder and note of the page to know which those were.
- How many notes a folder holds was counted at every frame, down all of it; it is counted once a tree (`Page::holds`), and whether the vault has a note at all stops at the first.
- The days beside the notes come from the one reading of the vault (`Reads`), off the window's thread. A Mac's page read them on it, for the rows drawn, every five seconds.
- The garden's wide layer is one picture of 1600 by 150 at every width past 622, moved and never scaled, so a window drawn wider makes none.

Left for later: the same on a device.

### One note on several devices, and the garden on every one, 2026-12-28

Covers from the entry below to the commit that adds this one: texts joined word by word, iCloud's versions put aside, reading and writing by the system's coordination, and the front page drawn by one file on every device.

- **What is remembered of a note to join it by** (`file_core::together`) was up to 48 whole texts, written to the disk on the window's thread every ten seconds and all read at the launch: 20 MB at a time for a note of 410 KB. It is 2 MB a note at most, written on a thread of its own, and read for a note as it is first asked about.
- **The system's coordination** is about 1 ms a read or a write, and waits 1.2 seconds at most for one that holds the file.
- **The front page** is 0.5 ms a draw, 0.9 with 400 folders and 5,100 notes, and at rest draws nothing (0.0%, no wakeups, 146 MB). A Mac's page of piles is 1.4 ms with those, each a sheet with its shadow, its words and its picture, and at rest draws nothing; what each folder has on top and the order they stand in are worked out as the notes are read, once.

Left for later: every measure on a device, and how long iCloud itself takes.

### The shared editor on an iPhone and an iPad, 2026-12-28

Covers from the entry below to the commit that adds this one: the old editor, PDF and web page code gone for the shared crates on iOS, a finger's part in them, the new front page, and the shared crates' own pass, which is timed in Sekai (`sekai/docs/optimize.md`). A note of 5,000 lines and 410 KB, a debug build in a simulator, so on the Mac's processor and no measure of a phone's.

| | Time |
|---|---|
| A letter typed and drawn | 5.0 ms, 6.5 with marks under words |
| A flick | 0.3 to 0.4 ms |
| The first frame on opening | 166 ms |

The program for a device came out at 253 MB and is 188.9: the profile `ios` builds small what no frame asks for, and the features `languages` and `parquet` are off there (`docs/ios.md`, The size). A note at rest draws nothing two seconds after it opens.

Left as it is: one frame of 88 ms as the marks first come on that note, whose words are random, so nearly every line has one.

Left for later: every measure on a device, idle CPU and wakeups among them.

### The foot of a file and the check of a long text, 2026-12-27

Covers from the entry below to the commit that adds this one: the shared crates alone, whose foot stands under a PDF and a picture here. They were timed in Sekai (`sekai/docs/optimize.md`, the foot and the narrow rows). What it has for notes: a long paragraph is checked in pieces, and how wide words are is looked up without making a string. Nothing of Onyx's own changed but what it tells the crates.

Left for later: what the entry below left.

### The studio's editor and shared crates, the program's size, 2026-12-27

Covers from the commit the entry below came with to the commit that adds this one: the toolkit brought up to the standards (`0a85c7f`, `83d8680`), and the notes of a computer in the shared panes (`ff5c827`). Release builds, a vault of 5,000 notes in 100 folders and 5,000 files (4,001 pictures, ten PDFs, tables and code). The screen was locked, so no frame came from the system: a draw is timed by the new step `bench=` (`docs/probing.md`), which draws at once.

| The program, stripped | Size |
|---|---|
| v1.1.0 as installed | 147.6 MB |
| Before, `lto = "thin"` | 312.7 MB |
| Linked as one, `lto = "fat"`, one part | 265.2 MB |
| And with `office` and `formatters` off | 235.4 MB |

What is in the last: the grammars of 50 languages' tables 76 MB (SQL 13, Fortran 6, Julia 6, Kotlin 6, C# 5, Objective-C 5, OCaml 5), the faces 27, code 84 (the studio's panes 4, gpui and its toolkit 10, Typst 6, tables and Parquet 8, the WebAssembly the fetched grammars run in 5).

| | v1.1.0 | Before | This pass |
|---|---|---|---|
| Launch to the first frame, a note in a small vault | 526 ms | 356 ms | 241 ms |
| The same, the big vault's page | 567 ms | 390 ms | 264 ms |
| Processor time of the first 3.5 s, small and big | 0.63, 0.81 s | 0.52, 0.66 s | 0.49, 0.60 s |
| A picture a thousand notes show renamed: the window held | | 6.9 to 7.3 s | 0.12 s |
| The notes' links all on the disk after it | | 6.9 to 7.3 s | 4.7 to 5.0 s |
| Where 800 names of a note lead in the big vault, off the window's thread | | 230 ms | 41 ms, 35 of it the walk |

| A draw, the middle and the longest of 40 | Before | This pass |
|---|---|---|
| The window at rest; its tree scrolled | 0.6, 1.2 ms; 0.6, 2.4 ms | 0.5, 1.1 ms; 0.5, 2.2 ms |
| A letter in a note of 2 KB; in one of 0.97 MB | 0.7 ms; 9.6 ms | 0.7 ms; 9.3 ms |
| The same with the source beside | 0.8 ms; 9.8 ms | 0.8 ms; 9.5 ms |
| A flick of the largest note | 0.7 ms | 0.7 ms |

| Idle from 10 s for 20 | Before | This pass |
|---|---|---|
| The vault's page, the big vault | 0.00%, 147 to 150 MB, 0 wakeups | 0.00%, 144 to 146 MB, 0 wakeups |
| A note open | 0.00%, 222 MB, 0 wakeups | 0.00%, 215 to 219 MB, 0 to 1 wakeups |
| The menu bar note over it | 0.00%, 252 MB, 0 wakeups | 0.00%, 250 MB, 0 to 2 wakeups |

Memory with thirty notes and ten PDFs opened, closed, opened and closed again: 146, 581, 372, 458, 302 MB before, 141, 560, 370, 444, 296 MB now (v1.1.0: 165, 494, 421, 502, 311). A closed note leaves nothing alive: what grows is harper's own memory of the sentences it read, 2,000 at most.

Found and fixed:
- A rename or a move wrote every note that links to the file on the window's thread, each flushed to the disk before the next: seven seconds of a window that answers nothing for a thousand notes. The file has its name at once and the links follow on a thread of their own (`vault::write_links`). What a note's folder does not allow is said before anything moves; it was said after, of a file already renamed.
- The first frame listed every font of the Mac to know whether it has Optima, 98 of its 130 ms (`fonts::wordmark_family`). The one face is asked for.
- Each `[[name]]` of a note went through the list of every file, and copied the list of every note when it was a note's (`vault::Named` answers from a map).
- The panes a Word document, a workbook and a deck are written in, and the formatters, were in the program and never reached: features of the shared crates now, off here. Eighteen kinds of files looked at are the same picture to the pixel without them.
- Harper reads the model it tells a noun's phrase by once for each thread it is asked on, 5 MB and a tenth of a second, and the background's work goes from thread to thread. One thread asks (`file_core::check::english`).
- The vault's page said Pictures and files go here… while a large vault's files were still being read.

Looked at and left as they are:
- What the allocator keeps of what was freed: 120 MB after ten PDFs, as "Malloc Small (empty)". `malloc_zone_pressure_relief` was tried, a moment after the last tab closed, and gives nothing back on macOS 27.
- Writing many notes from many threads: the disk flushes one file after another, 5.3 ms each from one thread and 3.8 from eight.
- Two dictionaries of harper's, 37 MB each, there from the first check in English until the app quits. They were in v1.1.0.
- `exr` and other kinds of pictures gpui decodes and no note shows, 1.2 MB.

Left for later:
- The grammars' tables are a third of the program. The ten largest as packs that are fetched, as 196 other languages' are, would take 55 MB off every product that carries them; the packs are the standards' to make.
- Parquet's reading, 7 MB, is there for a file few vaults have.
- A letter in the largest note reads the whole note again.
- The iPhone's and the iPad's own idle cost with the vault's page, from Instruments.

### The landing page, the file panel, From Obsidian and the assets' folders, 2026-12-13

Covers `528bf72` (v1.0.2) to the commit that adds this entry: Insert and the new bars, Emaki's panel beside the note in the terminal's place, the vault's page with its garden, folders, notes and assets, the file panel, From Obsidian, files put in their place, and the assets' folders with Unused. Release builds on an M-series Mac, each a probe copy with a scratch home: v1.0.2 as installed (signed ad hoc), the tree as this pass found it, and this pass. The sample vault is the store's (13 notes), the big one made for it: 5,000 notes in 100 folders and 3,000 files, four links a note, two of them to nothing.

| The assets of the big vault looked over, off the window's thread | Before | This pass |
|---|---|---|
| At launch, nothing to move | 1.8 s | 0.58 s |
| Again, after a file or a link changed | 0.93 to 1.4 s | 0.27 to 0.32 s |
| The links of 5,000 notes found for 3,000 files moved (once, the first time) | 4.0 s | 0.18 s |
| A save of words in a note | 0.04 ms | 0.07 ms, the same within what two runs differ by |

| Looks at the assets, counted with `ONYX_TRACE` in two small vaults | This pass |
|---|---|
| Launch | 1 a vault |
| Idle for 60 seconds | 0 |
| Words saved six times in the vault open, four in the other; a file written over; a new note with no link | 0 |
| A file added, or a link to an unused one written | 2 (the move, and the look its own change asks for) |
| A file renamed, or removed | 1 |

| A frame, from the window's render to its thread free, the garden moving under the pointer (630 to 710 frames a run, two runs) | Before | This pass |
|---|---|---|
| The vault's page, the big vault | 2.6 to 2.7 ms, 6.5 at the 99th | 1.7 ms, 4.4 to 5.1 at the 99th |
| The sidebar on Assets beside it | 3.0 ms, 8.1 to 8.4 at the 99th | 1.65 and 2.8 ms, 4.1 and 7.1 at the 99th |

| Memory at rest | v1.0.2 | Before | This pass |
|---|---|---|---|
| The vault's page (v1.0.2 had words alone there) | 137 MB | 167 MB | 153 to 156 MB |
| The same after a narrow window was pulled through 45 widths | | 311 to 319 MB | 155 MB |
| A note open | 243 to 244 MB | 245 to 247 MB | 244 MB |

Idle CPU from 10 seconds after launch for 20 is 0.00 to 0.10% of a core in all three builds on the vault's page, a note and Assets, with no idle wakeup; `ps` counts hundredths of a second.

Found and fixed:
- The watcher asked for a look at every note written in a vault not open, and at every write to an asset, a file written over where it stands among them. `shelves::stirred` answers both vaults alike from what the last look left in memory.
- Each link that led nowhere, and each to another note, was searched for through the list of every file (`find_file_with`): 10,000 links by 8,000 files. `vault::ByName` keeps the list by name for a caller with many. The notes' claimed places and each moved file's new one are looked up the same way.
- The assets were sorted into their categories at every frame of both lists, a path built for each file; now where they are read (`Library::set`). Squares kept after a reading and files followed after a move were looked up one list through the other.
- The garden was made anew at each width the page has in a narrow window, and each kept on the GPU. It is laid at its own size and scaled.
- `round_corners` drew four paths, so the page and every note with a frame or a card paid for gpui's path pass and its picture of the window. It is a quad's border now; its clear inside has to be the same ink at no opacity, since transparent black left a gray fringe on the curve.

Looked at and left as they are:
- While anything moves the window holds about 115 MB more of the GPU's memory, in v1.0.2 as now, and the system takes it back within seconds of the last frame. The first guess was the path pass; a build without it held the same.
- `Page::day` reads the date of a note's file for the rows drawn, at most every five seconds and only while the window draws: a dozen `stat`s of 2 µs. `Shell::container` is one `stat`, asked four or five times a frame of the vault's page.
- Emaki is looked for every two seconds only while its panel is open with no Emaki on the Mac to show, and the timer goes with the panel. Every other timer new since v1.0.2 is one shot or ends with what it waits for.
- The first time a large vault is arranged its notes are written one at a time through the disk's cache, 5 ms each (27 s for 5,000), off the window's thread; links find their files by name meanwhile.

The same day's last changes, looked at after it: the container chosen on an iPhone and an iPad, a button that lets a name go, and a glass that swells half as much under a finger. The container is asked of memory under a lock and by one `stat`, as a Mac's is; the places there are, only as its menu opens. Its bookmark is read and opened once, on a thread of its own at launch, which the window waits for within the second and a half it already gave iCloud. The button is one plate of glass while a name is written. The container's row left Settings. Nothing new runs at rest.

Left for later:
- A key in a note of 20,000 lines reads the whole note again, as in the entries below.
- The iPhone's and the iPad's own idle cost with the new page, from Instruments.

### v1.0.2, 2026-12-10

Covers what `41fc91f` added after the entry below was written, to the commit that adds this entry: the sidebar and the menu bar note's tree on Emaki's columns (`SIDE_LEAD`, `SIDE_COL`, `SIDE_GAP`, `SIDE_STEP`, `SIDE_INSET`, `tree_cols`), a row's tools with no plate of their own, and New Note and New Folder on the menu bar note's band while the pointer is on it (`Browse::hover_band`). What was looked at: what a frame asks now. The columns are constants and `tree_cols` a choice between two sets of them, no lookup. The tabs' two words are shaped at each frame (`side_tab_w`), through gpui's cache of the lines shaped in the frame before, so a frame that is not the first in a language finds them there. The band's hover notifies only as the pointer comes or goes, and its two buttons are drawn only while it is on the band. A row's tool lost its plate, one box less a row. Idle cost from release builds, v1.0.1 as installed (a copy signed ad hoc) against this pass's, each a probe copy with a scratch home on the sample vault, from 10 seconds after launch for 20, the two builds' runs taken in turn, three of each:

| Idle from 10 s for 20, release builds | v1.0.1 as installed | This pass |
|---|---|---|
| A vault open, the sidebar on Notes | 0.00 to 0.05% of a core, 136 MB, 0 wakeups | 0.00%, 136 to 137 MB, 0 wakeups |
| The sidebar on Assets | 0.05%, 135 to 136 MB, 0 to 1 wakeups | 0.00%, 136 MB, 0 to 1 wakeups |
| The menu bar note open, the pointer on its band | 0.05%, 179 to 181 MB, 0 to 3 wakeups | 0.00%, 179 MB, 0 wakeups |

`ps` counts CPU in hundredths of a second, so 0.05% is one hundredth over the 20 seconds. Nothing found to change, nothing left for later beyond the entry for v1.0.1's: a key in a note of 20,000 lines reads the whole note again.

### The vault's band, its menu and a vault gone, 2026-12-10

Covers the commit before this entry to the commit that adds it: Collapse All Folders alone on the vault's band, Notes and Assets as tabs with a sliding line and New Note and New Folder beside them, one vault menu with Delete, and a vault deleted outside Onyx let go. What was looked at: what runs at each frame and at each change. Whether a folder is open, which the band's button asks at each frame, is the open folders looked up in the tree in memory (`Tree::holds`, a path's own branch), no disk. The tabs' line and the content's fade are values of the press's clock on boxes with no id, the tabs' two words shaped once a frame through gpui's cache of shaped lines, with `next_frame` asked only while it runs (200 ms). Whether the vault is still there is one `is_dir` at a burst of the watcher's changes and one as the window comes in front, never in a frame. Nothing found to change, nothing left for later.

### The menu bar note's grid and motions with no id, 2026-12-10

Covers `be1d690` (v1.0.1) to the commit that adds this entry: the menu bar note's head on the tree's grid (`INSET`, `HEAD_BUTTON`, `FIRST_PILL`, a least tab width per row), and every motion over something with an id moved off `with_animation` onto our own clock (`Motion::amount`, `widgets::next_frame`): a new pill, both trees' folds, both notices, the foot and keys bars, the strip's end buttons, the settings' clear and reset buttons and their language fade, the menu, the terminal's find, the code editor's find panel. What was looked at: what asks for frames now. `next_frame` asks only while it is drawn, and it is drawn only while a value from a clock runs: a fold in the menu bar note asked for 13 frames over its 200 ms and none in the 3 seconds after. The code editor's find panel asks only while it closes or its replace row turns, both bounded by `SEARCH_ANIM`. A menu's going asks for its frames now (before, nothing did between its start and the timer at its end, so it was drawn in one or two steps). At rest a box left out or drawn plain does less than the animation element it replaced, which looked up its state every frame. Nothing found to change, nothing left for later.

### v1.0.1, 2026-12-09

Covers `d87f74f` to the commit that adds this entry: v1.0.0, the data folder moved to `~/.alkaline/onyx` on the desktop (`paths::root`, `settle`, `other_copy_running`, `relocate_legacy` in `Config::load`), the note beside a settings row's name that passes (`settings::passing`, `line_noted`: Updates' note, the mark of a refused Open at login), Updates' states (`Installing`, a check the person asked for told from the daily one), and a notice standing eight seconds on the desktop (`NOTICE_FOR`). The paths were timed in a throwaway test of the core's release build, 7 runs of each and the median; the note's fade from a trace in a dev copy; idle cost from release builds, each a probe copy in the app's bundle with a scratch home (automatic checks off where a state was drawn, since the launch's own check clears it) on the sample vault, from 10 seconds after launch for 20, the runs of the two builds taken in turn. Five other passes ran on the machine at the same time (a load of 13 to 57 on 14 cores), so each figure is a median of several runs.

| | Before | After |
|---|---|---|
| `paths::root()`, a call | 138 ns (v1.0.0's body) | 60 ns, the folder kept once a run; 69 with `ONYX_HOME` |
| `paths::root()`, a run's first call at a fresh install (no `~/.onyx`), the installed Onyx running | 27.7 ms (26.6 to 31.3), a `pgrep` | 0.019 ms (0.013 to 0.027) |
| The same with a `~/.onyx` to move | 27.4 ms | 28.9 ms, the `pgrep` kept: the move waits for no other copy |
| A passing note's fade out (Updates' "Up to date.", the refused mark) | 32 to 66 ms, 2 to 4 frames, in 5 of 6 runs; 400 ms in the other | 400 ms, 25 frames, in 8 of 9 runs |

| Idle from 10 s for 20, release builds | v1.0.0 as installed | This pass |
|---|---|---|
| A vault open, nothing open | 0.05% of a core, 136 to 254 MB | 0.00%, 136 to 137 MB |
| Settings, About, after "Up to date." (passed by then in this pass) | 0.00%, 149 to 168 MB | 0.00%, 168 MB |
| Settings, Menu Bar, Open at login refused (the mark passed by then in this pass) | 0.00%, 163 to 164 MB | 0.00%, 163 to 164 MB |
| A notice (gone by then in both) | 0.00 to 0.10%, median 0.03; 136 to 137 MB | 0.00 to 0.35%, median 0.05; 136 to 141 MB |
| A note named to open | 0.15%, 136 to 140 MB | 0.10%, 137 MB |

No run of either build had an idle wakeup in its 20 seconds. The differences in CPU are within the runs' spread under the load, and `ps` counts CPU in hundredths of a second, 0.05% of a core over 20 seconds.

Found and fixed:
- `root()` asked whether another Onyx runs, a `pgrep` of 27 ms, whenever `~/.alkaline/onyx` was missing, even with no `~/.onyx` to move: every fresh install's first launch. It looks for the old folder first and asks only then, as Kotoba and Tabflip do.
- A passing note's fade out was cut to a frame or two: in five runs of six macOS woke the six-second timer 340 to 380 ms late to gather wakeups, and the fade, timed from the note's first drawing, began at 6.34 to 6.38 s and the note went at 6.40 to 6.43. Where a note is in its time is now `Said` (`New`, `Since`, `Going`), after Mado: one timer at six seconds, and the first frame past it starts the fade and a timer of 400 ms, so the fade runs whole from the frame that starts it (`docs/design.md`, A press moves nothing). In the one run of nine that drew 13 frames, the window drew nothing after 6.54 s, not even the frame the fade's timer asks for. Neither note is drawn on an iPhone or an iPad (no Updates row, no Menu Bar section there).

Looked at and left as they are:
- `root()` after its first call is a lookup in memory and a copy of the path, faster than v1.0.0's; it is not called while a frame is built (the settings file, the words learned and ignored, the faces' folder, the person's picture, all on an event). Its first call is one `stat` once the folder is there.
- `relocate_legacy` runs at every `Config::load`: 0.10 µs for an empty path, 0.12 for one elsewhere, 2.2 to 2.5 µs (two `stat`s) for a picture recorded under `~/.onyx`, until the next change to the settings writes the new path. `Config::load` is 15.5 µs, 18.0 with such a picture. It is read while a frame is built only through `container_now`, at most every half second, so it was left.
- A passing note starts two one-shot timers, and only once it is drawn: none while the settings are closed or another section shows, and none after it has gone.
- An install's progress is a message at each chunk of the download, now also when its size is unknown, read every 200 ms, and the page is redrawn only when it changed (it was redrawn at every reading). The About page no longer copies the Updates row at each frame.
- A notice of eight seconds is one timer; it goes over the presence motion from the frame that takes it away, so a late timer delays it and does not cut it.

Left for later:
- A key in a note of 20,000 lines reads the whole note again (the entry below), still the first thing to take up if notes that long are met.

### An iPad and an iPhone in the hand, 2026-12-08

Covers `e439cc5` to the commit that adds this entry, and what the entries below left for later on a device: the iPad Pro 11-inch (M5) and the iPhone 17 Pro, the release build put on each (`scripts/ios-app.sh --device`), a copy of the QA vault in the app's own folder (`tmp/m`), never its owner's iCloud. Their frames and keys from `ONYX_TRACE='~/tmp/m/<file>'` brought back with `devicectl`; their idle cost from Instruments' Activity Monitor (`scripts/activity.R`, `docs/ios.md`, Checking), the note of 120 lines open, from 10 seconds after launch for 20.

| At rest, a note open | `e439cc5` | This pass |
|---|---|---|
| The iPad | 0.229% of a core, 401 idle wakeups in 20 s (20.2 a second), 158 MB | 0.007% of a core, 7 idle wakeups in 19 s, 160 MB |
| The iPhone | 0.660% of a core, 312 idle wakeups in 18 s (16.7 a second), 164 MB | 0.007 and 0.018% of a core, 6 and 8 idle wakeups in 18 s, 141 to 148 MB (two runs) |

Measured once, on the iPad on `e439cc5` with the key's trace added, on the iPhone on this pass; the fix below draws nothing and touches no key:

| | The iPad | The iPhone |
|---|---|---|
| A frame of the long note scrolling, six pans down and six up, from the window's render to its thread free | 2.2 to 2.4 ms, 2.9 at the 90th, 3.5 to 3.6 at the 99th (1,905 and 1,914 frames in two runs); 120 frames a second while it moves, none at rest | 2.3 to 2.4 ms, 2.8 at the 90th, 3.1 to 3.2 at the 99th (2,201 and 2,187 frames); the same |
| A key typed at the end of a note of 20,000 lines (1.3 MB): the note read again (`after_edit(analyze+renumber)`) | 5.75 ms, 6.3 at most (44 keys) | 6.7 and 7.5 ms, 8.3 at most (44 keys, two runs) |
| The same key: the marks carried, the letter told from a paste, the capital (`after_edit(writing)`) | 0.10 ms; 6.5 ms for a key given a capital, which is an edit of its own and reads the note again | 0.11 ms; 7.7 to 8.6 ms for a key given a capital |

| On the Mac, a release build each, the sample vault, idle from 10 s for 20 | `e439cc5` | This pass |
|---|---|---|
| A vault open, nothing open | 0.35 to 0.40% of a core, 136 MB | 0.00% of a core, 136 to 137 MB |
| A note open | 0.25 to 0.30% of a core, 244 MB | 0.00% of a core, 244 to 247 MB |

Found and fixed:
- Every window woke 20 times a second for as long as the app ran: the toolkit's notification list, which every window's `Root` makes, moved its notifications on a clock of 50 ms started with the list and never stopped, and Onyx shows none. The Time Profiler on the iPad, with a build that kept its symbols, found it on the main thread (`NotificationList::new`'s task); a simulator woke 7 times in 20 seconds and did not show it. The clock runs from a push until none is left (`vendor/gpui-component/UPSTREAM.md`, 83).

Looked at and left as they are:
- A key in a note of 20,000 lines reads the whole note again (`markdown::analyze`), as since v0.5.0: 5.75 ms on the iPad, 6.7 to 7.5 on the iPhone, against a frame of 8.3 ms, so on the iPhone a key in a note that long comes near to a frame's whole length; a note of usual length costs a fraction of it. Reading only the block a key changed would bring it down; not done, since the parser's reading of a block depends on the blocks around it (a fence opened above, a list's run). It is the first thing to take up if notes that long are met.

### Emaki's spelling, grammar and capitals, 2026-12-08

Covers what came after the App Review round's entry, to the commit that adds this one: a sentence's capital given at the keystroke in the note and the source pane (`Capitals`, `check::typed`, `check::capital`), Auto-capitalization in the settings, a list item's first word marked when left small, the touch keyboard's own aids off in a note, a mark's corrections in an iPhone's and an iPad's edit menu, `UITextChecker` for Spanish, French and German there, and a touch keyboard's Return as Enter. What is new runs at every keystroke, so it was timed in the core's release build on a note of 20,000 lines (1.3 MB), a letter typed in its middle:

| At each keystroke | Before | After |
|---|---|---|
| Where the two texts differ, for `check::typed` and for `check::carry` alike (`changed`) | 0.49 ms each | 0.024 ms each |
| `check::capital` for a letter that starts no sentence | 0.37 ms | 0.0005 ms |

`changed` compared a byte at a time; it compares 64 bytes at a time first now (`same_from_start`, `same_from_end`), which carrying the marks gains from too. `capital` read the whole text before the caret for an open fence before anything else; it asks that last now, only of a letter that would get a capital, with the same answers. `UITextChecker` is the main thread's alone: it is handed only the blocks it has not seen, so after a note's first reading a pause in typing checks the paragraph typed. Nothing is left for later.

### The App Review round, 2026-12-08

Covers `6ab5ef4` to the commit that adds this entry: a blank line a whole line always (`layout::blank_room` and its walk of the run gone), a picture on a phone never past its own size, an iPad's hardware keyboard (`vendor/gpui_ios/UPSTREAM.md`, 6), More at the tabs' row's right end on an iPad and Reading for a compact window alone, the reviewer's notes written by `store-ios.R`, and `~/` in a probe's `ONYX_HOME` and `ONYX_VAULT`. In the simulators, the dev build of `6ab5ef4` beside this one on a scratch vault (`qa`), its long note of 60 lines with a blank line under each, scrolled down six pans and up six with `ONYX_TRACE=1` (`frames.R`):

| A frame of the long note scrolling, from the window's render to its thread free | `6ab5ef4` | This pass |
|---|---|---|
| iPhone 17 Pro | 2.4 to 2.5 ms, 3.2 at the 90th, 3.8 to 3.9 at the 99th (585 to 596 frames) | 1.6 to 2.4 ms, 1.8 to 3.2 at the 90th, 2.2 to 3.9 at the 99th (626 to 670) |
| iPad Pro 11-inch | 2.4 ms, 3.5 to 3.8 at the 90th, 4.5 to 4.6 at the 99th | 1.4 to 2.6 ms, 2.9 at the 90th, 3.1 to 3.3 at the 99th |

Each run's slowest frame is its first, at launch (68 to 158 ms, as much between two runs of one build as between the builds). A blank line's row is now known from its kind alone: a run of k blank lines was walked k times for each of its k lines at a layout. The keys add nothing at rest: a key is read when it is pressed, and the repeat's timer stands only while a key is held and is taken away as it is let go (`cancel_repeat`). Nothing was found to change; nothing is left for later.

### The round after v0.6.2, measured on every system, 2026-12-07

Covers `1f5b4f1` to the commit that adds this entry, with the entry under it: the faces fetched when asked and Download All, Typst left out of an iPhone's and an iPad's build, an iPad's measures a finger's at any width (`widgets::in_hand`, `widgets::compact`, the strip's and the rail's measures through `hand`), the settings' close button, a blank line alone a whole line under the caret (`layout::blank_room`), and the rail's pair of tabs. On the Mac, v0.6.2 as installed against a release build of this pass, each a probe copy with a scratch home on the sample vault (`ios/store/vault/Notebook`), idle from 10 seconds on, over 20 seconds, each state run twice. In the iPhone 17 Pro and iPad Pro 11-inch (iOS 27.2) simulators, release builds of `1f5b4f1` and of this pass, `ONYX_TRACE=1`, `docs/window.md` as a note scrolled with eight pans.

| On the Mac | v0.6.2 | This pass |
|---|---|---|
| A vault open, nothing open | 0.40% of a core, 137 MB, 1 wakeup | 0.30 to 0.35% of a core, 137 MB, 0 to 2 |
| A note open, the caret blinking | 1.15% of a core, 363 to 364 MB | 1.10 to 1.20% of a core, 362 to 363 MB |
| Settings, Font | 0.40 to 0.45% of a core, 165 MB | 0.45% of a core, 165 MB |
| Settings, Font, after Download All, 25 s on | (every face built in) | 264 to 266 MB, 96.5 MB of it freed and kept; then 166 to 167 MB |
| A note set in Literata, WenKai and Maple Mono, idle; its launch's CPU to 10 s | 1.15 to 1.20% of a core, 363 to 364 MB; 0.70 s | 1.10% of a core, 358 to 359 MB; 0.64 s |

| In the simulators, a frame of the long note scrolling, from the window's render to its thread free | `1f5b4f1` | This pass |
|---|---|---|
| iPhone 17 Pro | 2.6 ms, 3.6 at the 90th frame in a hundred, 9.1 at the 99th (439 frames) | 2.6 ms, 3.6 at the 90th, 5.2 at the 99th (445) |
| iPad Pro 11-inch | 2.7 ms, 5.0 at the 90th (45 frames) | 2.7 ms, 4.3 at the 90th (57) |
| The executable, release, for a simulator | 219.9 MB | 111.4 MB |

The slowest frame of each run is its first, at launch. A simulator runs on the Mac's processor, so its frames say only that nothing grew.

Found and fixed:
- Download All held each pack whole in memory as it came, and read each face out of it whole before writing it: the allocator kept the 96.5 MB it freed (`Malloc Large (empty)` in `vmmap`) for as long as the app ran. A pack now comes to a file beside the faces' folder, its sum taken as it comes, and each face is copied from it to its own file through a buffer (`faces::fetch`); the file goes once the folder is in place.

Looked at and left as they are:
- A tile asks whether its face is here of a short list in memory under a read lock (`fonts::ready`), and Download All asks it of the sixteen faces as the Font page is drawn; a fetch redraws the page every 120 ms while one runs, and stops with it. A failed try is tried again twice, off the window's thread.
- A face fetched is mapped from its file and read in place, as a built-in one is from the executable; at launch the faces that are here are mapped, a `stat` a pack and a listing of each folder that is.
- `hand` is a multiplication on a thread's flag, now read on an iPad too; the strip's and the rail's measures are asked of it where constants were read.
- At launch a face the settings name that is not here is fetched as Settings' tile fetches it (`Shell::fetch_chosen`): three lookups in the list of packs when every face is here, nothing fetched and no clock.
- The menu bar note's watch on other apps' presses (`sys/status_item.rs`) is there only while the note is open, and costs a message at each press in another app; closed, nothing watches.
- The blank line's rule reads the lines beside it, as it did; its answer is in the row's key, so a caret moving onto a blank line lays out that line alone. The rail's plate slides on the sidebar's own clock (`side_moved`).

Left for later:
- Idle CPU and memory on a device, an iPhone's and an iPad's (no iPad is at hand).

### Faces fetched when asked, and no Typst on an iPhone, 2026-12-07

Covers `1f5b4f1` (v0.6.2's store pictures) to the commit that adds this entry. Apple's email after build 130's upload: 100.4 MB sent, 227.7 MB once processed for the store, past the 200 MB a phone's network may download, since the executable is encrypted and no longer compresses, and it held every face built in. The faces a new install does not use are now fetched when their tile asks (`docs/design.md`, the faces; `onyx_core::faces`), and an iPhone's and an iPad's build leaves out Typst and the PDF's, Word's and the web page's writers, whose sheet is not offered there (`docs/ios.md`).

| | v0.6.2 | This pass |
|---|---|---|
| The iPhone's executable, release | not kept; 227.7 MB processed, by Apple's email | 110.7 MB |
| The Mac's executable, release | 220.6 MB | 146.4 MB |
| The Mac, a note open, idle from 12 s, `footprint` | 247 to 249 MB (363 in a first run) | 249 to 250 MB |

The memory is the same: a face built in is mapped from the executable and paged in where it is drawn, and a fetched one is mapped from its file the same way (`fonts::add_fetched`), never read into the heap. What a frame does: a tile asks whether its face is here of a list in memory (`fonts::ready`), never the disk; a fetch redraws the page every 120 ms while it runs and stops with it. A pack was held whole in memory while it was checked and unpacked; measured in the entry above, the allocator kept what that freed, and it no longer is.

### Fixes before the release, 2026-12-07

Covers `12cb2d2` to the commit that adds this entry: the fixes of a check of the whole app on the Mac, in the menu bar note and on an iPhone. Nothing runs at rest that did not. The scrollbar asks for the frame after a scroll's last step (`request_animation_frame`, `vendor/gpui-component/UPSTREAM.md`, 82), where a notify in paint was dropped: in the simulator a finger's scroll now draws its fade and stops, the last frame 1.5 seconds after the scroll's, where before the bar stayed and no frame came. A button that drops a menu keeps its bounds as it is painted (`widgets::anchor`, a frame's embed `more_box`), a rectangle a frame; a dimmed control is one layer more (`widgets::dimmed`); the menu bar note's notice is drawn only while it shows; the bar over the keys names one rectangle to the router while it shows (`name_side`), and the foot bar names its own only while drawn. A wide formula in Word is scaled by one division as it is written.

### The round after v0.6.1 measured, 2026-12-07

Covers `cb9a19a` to the commit that adds this entry: what the two entries below read, now measured, since the one under this said nothing a frame does was added and measured nothing. Release builds of `cb9a19a` and of this pass, each a probe copy with a scratch home on the sample vault (`ios/store/vault/Notebook`), the window in front, idle from 10 seconds on, over 20 seconds, each state run twice; the iPhone 17 Pro simulator with release builds of both, `ONYX_TRACE=1`, a long note (`docs/window.md` as a note) scrolled with eight pans, and the drawer opened and closed three times. The person's phone was away, so no device was measured.

| On the Mac | Before | This pass's first measure | This pass |
|---|---|---|---|
| A vault open, nothing open | 0.30 to 0.35% of a core, 132 MB | 0.30 to 0.35% of a core, 181 to 182 MB | 0.35% of a core, 137 MB (146 in one run) |
| A note open, the caret blinking | 0.90 to 1.00% of a core, 358 to 359 MB | 1.05% of a core, 364 MB | 1.05% of a core, 363 to 364 MB |
| The Export sheet open over it | 0.35% of a core, 254 to 256 MB | 0.35 to 0.40% of a core, 258 to 261 MB | 0.35% of a core, 260 MB |
| The carried faces' families read, at launch on the window's thread | | 61 ms | 14 µs |

| In the iPhone simulator | Before | This pass |
|---|---|---|
| A frame of the long note scrolling, from the window's render to its thread free | 2.6 to 2.7 ms, 3.3 at the 90th frame in a hundred, 3.9 to 4.0 at the 99th | 2.7 ms, 3.3 to 3.4 at the 90th, 4.3 to 4.4 at the 99th |
| The drawer opened and closed, its frames | 1.3 to 1.4 ms, 54 to 71 ms at most (its first frame) | 1.6 ms, 75 ms at most |
| Idle after the scroll | 6.25 to 6.55% of a core, no frame drawn | 5.75 to 6.0% of a core, no frame drawn |

The simulator's frames are the Mac's processor and say only that nothing grew; its idle cost is the simulator's own, the same with no frame drawn in either build.

Found and fixed:
- The code font's smaller cut (`fonts::cut_mono`, new in this round) asked every carried face its family at launch, and each ask copied every table of the face (`tables_at`): 91 MB of copies for the six faces of Chinese alone, 61 ms on the window's thread, and the allocator kept 45 MB of them freed (`Malloc Large (empty)` in `vmmap`) for as long as the app ran. The family is read from the name table where the file lies (`table_in`). The live heap of the two builds was within 1.2 MB; what is left of the 5 MB is the four faces of the cut (272 KB each), which the feature keeps, and how the allocator laid the rest out.

Looked at and left as they are:
- With a note open the new build's live heap is 2.5 MB smaller than before's (`heap`: 123.6 MB to 126.1, 33,000 fewer blocks), the tables' rows kept by key; the 4 MB more of footprint is the allocator's layout, not data.
- Word and the web page set a note's formulas off the window's thread: the first 17 ms (the world made, MiTeX read), each after it 2 ms, each again from memory (`pdf::MathSetter`).
- The pointer: the editor's `over` hitbox is asked once a move, a lookup in the frame's hit test; under a card the move's hit tests are at a place with nothing, and nothing is drawn unless the cursor changes. The scrollbar asks its hitbox once a move. A layer under a card (`widgets::press_off`) adds two listeners and no hitbox.
- A control's anchor (`widgets::anchor`) puts one rectangle in a small map as it is painted; a menu dropped under it reads it at the press.
- Where a new row is named (`making_at`) walks the rows in view once, at the press.
- The vault's band, its line and its switch read the vault's look and the vaults' list from memory (`folder_look::ensure`, `vault_list`, `LOOK_AGAIN`).

Left for later:
- A note scrolled by a finger in the simulator left its scrollbar showing with no frame drawn after, in both builds: the bar's fade never began, its next frame asked for in paint, where gpui drops a notify. Fixed the same day (`vendor/gpui-component/UPSTREAM.md`, 82); the fade costs the frames it draws and none after.
- What the entries below left: idle CPU and memory on the device itself, an iPad itself.

### The sidebar's head and foot after Emaki's, 2026-12-06

Covers the same span as the entry under it, from its own changes on: the wordmark a button to the vault's page and back, the vault's band with its line at the tree's head and the vault's switch at its foot, in the sidebar and the menu bar note. Nothing new at a frame but a few elements: the line's tint under the band is the vault's look, answered from memory as the mark's is (`folder_look::ensure`, `LOOK_AGAIN`), and the Home toggle runs at a press. Then the band moved to the card's head over Notes and Assets, now two pills: the same elements in another order. Then names written in place: the field is one input made with the window, drawn only where a name is being written, and the tree's new row is one piece more while it shows. The vaults' list is sorted once a read of the container (`LOOK_AGAIN`), its marks read as the menu opens, never at a frame. The media players no longer hide for a rename, which no longer covers the page. Then the frame's plates took its own ink (`frame_theme`), three colors set where the theme is copied already. Then a window's menu is asked for by the one it draws (`Menus::drawn`), one look where there were two. Then the Export sheet, down to eight choices from thirteen: fewer rows built a frame. Then the pointer: the editor lays one more hitbox and asks it at each move, a lookup in the frame's hit test; a scrim no longer occludes, which adds nothing to a frame. Word and the web page set each formula with Typst once (`pdf::MathSetter`, one world made the first time a formula asks, each formula kept by its source), off the window's thread with the rest of the file; a note with no math makes no world. Nothing measured, as nothing a frame does was added.

### After v0.6.1, 2026-12-06

Covers `cb9a19a` to the commit that adds this entry: the editor brought up to Emaki's copy of it (hairline bullets, a list mark made an item by its space, bare links, times signs, the caret kept out of a list's marker and indent, the indent of a line in an item or a fence not drawn, room around code among words).

| `markdown::analyze` on a note of 1 MB (lists, code, a table, links), the dev build (optimized), 20 runs | Before | This pass |
|---|---|---|
| As written | 20.95 ms | 20.96 ms |
| With a bare "-" on its last line, which the reader masks in a copy of the text | 20.92 ms | 20.96 ms |

Looked at and left as it is:
- `mask_bare_marks` copies the text only when a line holds a bare mark, as it does while one is typed; the copy is lost in the parse itself, as the table shows.
- `bare_links` reads the runs of words the parser hands over once each, as it reads them; `times_signs` looks at each emphasis's marks.
- `code_pads` and the plate's pad (one advance of the text face) run as a line is laid out, which is only when its key changed; a line's `lead` is part of its key.
- `writing_link` runs at a press on a link and as the pointer moves over one, never at rest.

The tables, from Emaki's: what each row of a table asks is kept by the row's key (`Cache::asks`, `row_asks`), a grid whose columns come out as they were stands (`Grid::serial`), and a row on a new grid keeps the cells whose column is as wide (`TableRow::made_of`). Before, the grid's key held every row's words, so a letter typed in a cell measured every cell again and laid out every row.

| A letter typed in a cell of a table of 60 rows and 6 columns, 12 letters posted to the copy (`CGEvent.postToPid`), `ONYX_TRACE`, the dev build (optimized) | Before | This pass |
|---|---|---|
| The note's layout a letter (`relayout`) | 5.4 ms on average, 11.9 ms at most | 2.9 ms on average, 4.8 ms at most |
| The table's grid a letter (`grids`) | 3.3 ms on average, 7.9 ms at most | 0.36 ms on average, 0.59 ms at most |

- A column moved out of sight is not painted, and the code font's cut (`fonts::cut_mono`) is made once, for the family in use.
- Emaki's look (headings, the short blank line, table words at the body's size, semibold strong words, code colors for more languages) adds no work at a frame: `blank_room` walks the run of blank lines a blank line is in as its row is keyed, and the highlighter's new queries run only where a block of that language is colored, once a block. A highlighter that panics leaves its block in one ink (`color_code`), and the reader that panics leaves the note as plain lines (`markdown::analyze`).

### v0.6.1, 2026-11-28

Covers `cb612cf` to the commit that adds this entry. The entries since v0.6.0 had looked at all that `cb612cf` holds, so this pass took up what they left for later, and the one change since: the source pane put away with the keyboard in it, which handed the caret back to the note and moved it.

| The system's keyboard asking the editor for a place (`Doc::utf16_of`, `pos_of_utf16`, `utf16_len`), the Mac's release build | Before | This pass |
|---|---|---|
| A note of 28 KB, 142 lines | 13.4 µs an ask | 0.42 µs |
| A note of 1 MB, 4,037 lines | 419 µs an ask | 0.97 µs |

| On the Mac, the sample vault (`ios/store/vault/Notebook`), idle from 10 seconds on, over 20 seconds | Before | This pass |
|---|---|---|
| A vault open, nothing open | 0.50% of a core, 136 MB, 1 wakeup | 0.35% of a core, 134 MB, 3 wakeups |
| A note open (Ideas.md) | 0.30% of a core, 241 MB, 0 wakeups | 0.15% of a core, 240 MB, 0 wakeups |

The same within what two runs of one build differ by: nothing changed runs at rest.

Found and fixed:
- Each ask of the system's keyboard (the text around the caret, the selection, the note's length, many a key and more for a Chinese one) counted the note in UTF-16 from its first line, encoding every line again. Each line's count is kept with the lines (`Doc::units`), made as the text is read and changed with it in the one place lines change (`Doc::splice`), so an ask sums numbers. A test holds every place's offset to the text's own count through edits, a change in many places, undo and redo; typing and the keyboard's corrections were checked in the simulator.
- Not of speed: the note scrolled when the source pane went with the keyboard in it, a scroll figured while the note was still laid out narrow (`docs/window.md`, The source pane). Put away with the caret on a tall picture, a window 640 points high moved the note 46 points; now nothing, and a caret out of sight is still scrolled to.

Looked at and left as they are:
- The counts cost a pass over the new lines' bytes at each change, which `splice` already copies.

Left for later:
- Idle CPU and memory on the device itself: Instruments, with the person.
- An iPad itself.

### The system's text under a finger, glass that answers a tap, 2026-11-28

Covers what came after the entry below, in the same range: words selected as the system's text views select them (the hold and its loupe, the handles, the edit menu), the keyboard's corrections and capitals, Return in a field, the glass answering from a finger's landing, and the viewer side to side on a phone.

| On the Mac, the scratch vault's long note open | This pass |
|---|---|
| Idle, over 20 seconds | 0.25% of a core, 326 MB |

Nothing of this runs on a Mac: the editor's finger, its handles and its menu are behind `cfg!(target_os = "ios")`, the glass is not drawn there, and the toolkit's keyboard aids are read only by gpui's iPhone and iPad backend. The figure is for the next pass to compare with; the note is not the one the entry below measured.

Looked at and left as they are:
- At each frame an editor with the keyboard asks where its menu stands (`settle_menu`): nothing while no menu is asked for or showing, and two of the caret's places, already laid out, while one is; UIKit is told only when the place moved.
- The handles are drawn from the same two places, only while there is a selection in the words that have the keyboard.
- The finger's two listeners are laid with the editor's others at each paint and do nothing until a hold or a landing on a handle.
- A plate and the icon under a finger are told to UIKit once as the press begins and once as it ends.
- The keyboard leaving with a phone's search or find bar: the field is told to let it go once, as its plate goes, a message to UIKit and no clock.

### One Onyx folder, a table of data as its table, find on a phone's page, 2026-11-28

Covers what came after the entry below, in the same range (`523e55e` to the commit that adds it): the assets moved into `.onyx/assets` with every link, a table of data shown as its table, the bar's pencil gone, a PDF's sidebar in a narrow frame, a file icon drawn at its size, the phone's find and search over the page, an asset that closes back to its note, and the sidebar's button freed of a pull left set.

| On the Mac | The entry below | This pass |
|---|---|---|
| A vault open, nothing open | 0.20% of a core, 133 MB | 0.20% of a core, 133 MB |
| A note open | 0.30% of a core, 259 MB | 0.20% of a core, 257 MB |

The entry below's build was run beside this one; the two are the same within what two runs differ by.

Looked at and left as they are:
- The move into `.onyx/assets` runs only where `.assets` is (one look at the folder as a vault opens, and a prefix test of each path the watcher sends); off the window's thread, it reads only the notes on the device whose words name `.assets`, and writes only those whose links change.
- A table of data's frame lays its words out again only when its width or the room changes: at the room once, to learn its width, and at its own where that differs. `Editor::widest_table` is one pass over the rows then.
- A file icon drawn at its size is a path with the size after it (`file_icons::picture`); gpui reads and keeps each once, as it kept the one size before, now one for each step of 8 points an icon is drawn at (16, 24 and 72 in use). The file is rewritten as it is read, once.
- The find's layer over the page is one element with a press listener while the find shows; the search's ground is drawn only once words are typed.

Left for later:
- What the entry below left: the keyboard's asks on a long note, idle CPU and memory on the device, an iPad itself.

### Safari's bars, glass in motion, a table past its room, 2026-11-28

Covers what came after the entry below, in the same range (`523e55e` to the commit that adds it): a phone's search and find on glass with the system's own field, the glass's motion and its stacking, a pull past a scroller's end, a link's sheet, Settings on a phone and its picture and name, a close button on the title row, the page under the keyboard, what a note embeds at the page's width on a phone, a table's columns and a table wider than its room, and a note changed on another device followed while it is open. On the iPhone 17 Pro the test note of pieces was scrolled with five pans; the Mac idled as before.

| On the iPhone | The entry below | This pass |
|---|---|---|
| A frame of the note of pieces scrolling, from the window's render to its thread free | 1.8 to 2.6 ms | 1.8 ms, 2.4 ms at the 90th frame in a hundred, 3.6 ms at the 99th, 6.6 ms at most (1,268 frames) |
| Frames a second while it scrolls | 120 | 110 to 120 |

| On the Mac | The entry below | This pass |
|---|---|---|
| A vault open, nothing open | 0.30% of a core, 132 MB | 0.25% of a core, 133 MB |
| A note open | 0.20% of a core, 255 MB | 0.25% of a core, 257 MB |

The same within what two runs of one build differ by (the entry below's build, run beside this one: 0.30% and 0.25%).

Found and fixed:
- The glass's views are stacked as gpui painted their plates (`STACK`); the order is compared with the last one told without making a list at each frame, and told only when it changes.

Looked at and left as they are:
- A plate lays a hitbox and reads it at paint for a press (`glass::plate_as`), as `press_light` does; the system is told only when a plate's press changes, and its spring is UIKit's own.
- A scroller's stretch is one lookup a frame for each scroller that can stretch (`Scrollers::stretch_of`), by its size and left; frames are asked only while a stretch comes back.
- A table wider than its room names itself to the router once a frame while it is in view, a rectangle and a small closure, and lays two gradients at most; its move sets one number (`Grid::shift`) and lays nothing out again.
- A table's columns ask nothing new of the text system: the leasts are the same measures, kept with the grid, made again only when what the grid is keyed by changes (now with `full_width` among it).
- iCloud's query runs while the app runs and wakes only on a change of the container, at most every half second (`setNotificationBatchingInterval`); its first answer is a walk of the container's items once (74 in the test vaults), on the main thread, within a millisecond of the trace. A file landed has the vault listed again once (`vault::look_again`), as coming back to the front does.
- The name shared with the phone is written on a thread of its own at launch and when it changes, only when it differs; the phone reads it once at launch on the container's thread.
- The system's field of a search sends its words over a channel at each change; the search itself is what it was.

Left for later:
- What the entry below left: the keyboard's asks on a long note, idle CPU and memory on the device, an iPad itself.

### Under a finger, 2026-11-28

Covers what came after the entry below, in the same range (`523e55e` to the commit that adds both): a press that rolls or lands on a fling, the system's viewer for a file, a file's bar and a frame's scroll under a finger, Liquid Glass for what floats (`glass.rs`), and where the keyboard goes. On the iPhone 17 Pro, the release build with `ONYX_TRACE=1` and its log, four flicks sent by `ONYX_GO` over a note of every kind of piece (four pictures, two PDFs in frames, a Word file and a table in frames, eight cards; `open=` finds it) and over the vault's largest note of words alone (16 KB). On the Mac, the release build of the entry below against this pass's, each a probe copy with a scratch home on the sample vault, idle from 10 seconds on, over 20 seconds.

| On the iPhone | Before | This pass |
|---|---|---|
| A frame of the note of pieces scrolling, from the window's render to its thread free | 8.1 ms of the frame's 8.3 in two launches of three, every frame of the run; 1.5 to 2.1 ms in the third | 1.8 to 2.6 ms in two launches of two |
| The same, the note of words alone | 1.4 ms, and 8.3 ms at the 90th frame in a hundred in the entry below's runs | 1.8 ms, 2.5 ms at the 90th in a hundred, 3.4 ms at the 99th |
| The frames of a launch | up to 8.1 ms each | 0.5 ms |
| Frames a second while a note scrolls, and at rest | 120, 0 | 120, 0 |

| On the Mac | The entry below | This pass |
|---|---|---|
| A vault open, nothing open | 0.30% of a core, 133 MB | 0.30% of a core, 132 MB |
| A note open | 0.30% of a core, 257 MB | 0.20% of a core, 255 MB |
| Idle wakeups in 20 seconds: the vault, the note | 0, 1 | 2, 4 |

The same within what two runs of one build differ by.

Found and fixed:
- A frame slept on the window's thread for the rest of its interval once one frame had fallen behind, and from the first frame of some launches: gpui's backend took each frame's drawable from the layer (`nextDrawable`), which waits for the compositor to let one go, so a frame that took 1.5 ms held the thread for 8.1 and a finger's touch waited as long to be heard. It was there in the entry below's runs too (its 90th frame in a hundred), read then as the probe's own steps. Each window has a `CAMetalDisplayLink` of its own, which brings the drawable with the frame and pauses while nothing is drawn (`vendor/gpui_ios/UPSTREAM.md`, 5). The first guess was the new glass, then the note's pictures: a stamp each side of the frame's end (`glass flush`) showed the wait was between the note's paint and the frame's end, inside the draw, and a plain note in the same state showed the same.

Looked at and left as they are:
- The glass's plates are told to the system once a frame, after it is drawn (`glass::flush`): four plates in a note's page at most, each compared with what it was told last, so a frame in which none moved tells UIKit nothing; 0.1 ms in the trace between `glass flush` and `glass told`. An icon is drawn to a picture once and kept. Off an iPhone and an iPad nothing is named and nothing flushed.
- Where a finger's presses can land is kept for a frame (`widgets::pressed_at`): a list cleared as the frame begins and a rectangle pushed by each `press_light`, on an iPhone and an iPad alone.
- A finger's pan is followed by one small struct, at its events (`Shell::finger_pan`); the router's fixed places are two rectangles asked when a gesture begins.
- Where the keyboard was (`note_keys`) asks the shown note's two focus handles once a frame.
- A frame's bar kept in sight under a finger is one subtraction a frame for each frame laid out (`frames_in_view`).
- The system's viewer is made when a file is opened and let go by the system when it is closed.

Left for later:
- What the entry below left: the keyboard's asks on a long note, idle CPU and memory on the device, an iPad itself.
- The display link's own pauses and wakes on the device, counted (`setPaused`): read from the code, one of each for a stretch of frames.

### An iPhone in the hand, 2026-11-27

Covers `523e55e` (v0.6.0) to the commit that adds this entry: the first pass measured on a device, an iPhone 17 Pro with the release build (`scripts/ios-app.sh --device`), `ONYX_TRACE=1` and its log, the steps sent by `ONYX_GO` on the test vault kept in Onyx's iCloud container (28 notes, 43 files, the largest note 28 KB). The person had found the app slow in the hand. On the Mac, release builds of v0.6.0 and of this pass, each a probe copy with a scratch home on the sample vault, idle from 10 seconds on, over 20 seconds.

| On the iPhone | Before | This pass |
|---|---|---|
| A note not opened on that phone before, from the press to its words | 1.0 to 1.6 s for the read alone, five notes in a row; 2.3 s for one of 270 bytes | 4 ms the read, the page drawn in the next frame |
| A note that embeds two PDFs, laid out the first time | 2.3 s (1.3 s and 1.0 s, a line each) | the files were at hand by then: under 20 ms |
| A note scrolling, the gap between frames | 16.7 ms (60 a second) | 8.3 ms (120 a second) |
| A frame of that scroll, from the window's render to its thread free | 1.0 ms | 1.0 to 1.4 ms |
| A key typed, to the text changed | 0.1 to 0.2 ms | the same |
| A press on a list flicked to its end | nothing for as long as the fling's count ran, a second and more | at once |

| On the Mac | v0.6.0 | This pass |
|---|---|---|
| A vault open, nothing open | 0.45% of a core, 134 MB | 0.45% of a core, 134 MB |
| A note open | 0.45% of a core, 258 MB | 0.45% of a core, 258 MB |
| Idle wakeups in 20 seconds: the vault, the note | 2, 1 | 0, 1 |

Found and fixed:
- Every file of a vault made on the Mac was on the phone by its name alone until it was first read, and each first read waited for iCloud on the window's thread: the note pressed (`vault::read` in `open_note`), and in the layout a PDF's sizes and a picture's header (`Pictures::size_of`). The whole window stood still for each. 23 of the vault's 43 files were so at that launch. A vault is asked of iCloud whole as it is shown and as the app comes forward (`sys::bring_vault`); a note not at hand is read on a thread of its own and opens when it has come (`Shell::await_note`); a size is not read until the file is here (`Pictures::waiting`, looked at twice a second while any is waited for); a vault's folder looks the same (`folder_look::ensure`). The first measure blamed the layout's fonts, since the two stalls were a second each and a second run of the same note took 3 ms: the file had come by then.
- gpui's display link asked for 60 frames a second on a screen that draws 120 (`vendor/gpui_ios/UPSTREAM.md`). `CADisableMinimumFrameDurationOnPhone` alone changed nothing; the link's own range did.
- A fling that reached its scroller's end went on counting, and the touch after it was read as stopping the fling, not as a tap (`Shell::end_fling`, `Scrollers::spent`).
- Nothing under a finger answered until the finger lifted (`widgets::press_light`): not time lost, but what made every press feel late.
- The edge swipe's steps after the first were lost and the window took no press after (`docs/window.md`, A compact window): a bug, found by the person, which a probe that sent the steps in one frame did not show.

Looked at and left as they are:
- `sys::bring_vault` walks the vault with a `lstat` a file each time the app comes to the front, on a thread of its own, one walk at a time: 43 files here, and nothing asked of the network when all are at hand.
- `vault::at_hand` at a note's opening and at a picture's first sizing: one `lstat` each, at an event and not at a frame; `folder_look::ensure` asks it only when the file's date has changed.
- The light under a finger is one canvas and one hitbox in each thing a finger presses, on an iPhone and an iPad only (`press_light` gives nothing elsewhere); the rest of a press is a flag of the thread set a frame.
- A finger's scroll sends the pointer off the window at each of its events (`finger_done`): one hit test, deferred.
- The bar over the keyboard is built only while the keyboard is in a note's words; whether it is asks the note's editor two things a frame.
- The first frame of the drawer coming out is 50 ms on the phone (its rows' words and icons drawn for the first time), once a launch. Drawing it out of sight at launch would move the cost to where nobody waits; not done.
- The display link fires at the screen's pace whether or not a frame is wanted, as upstream's did at 60: gpui draws nothing on a tick with nothing changed.

Left for later:
- What the system's keyboard asks of the editor (`text_for_range`, `selected_text_range`, `text_length_utf16`) walks the note from its start at each ask (`Doc::utf16_of`, `pos_of_utf16`, `utf16_len`): some tens of microseconds for a note of 28 KB, and a keyboard asks many times a key, a Chinese one more. Counted by `trace asks`, not yet timed with a real keyboard on a long note; a count of UTF-16 units a line, kept with the text, would answer in the line's own length.
- Idle CPU and memory on the device itself, which `ps` and `footprint` do not reach: Instruments, with the person.
- An iPad itself.

### v0.6.0, 2026-11-24

Covers `46a1280` to the commit that adds this entry, and what the entry below read later the same day without timing it: the sidebar, the menus, the sheets and the settings at a hand's size, a compact window's page as the whole screen, its drawer, one file at a time on an iPhone, a press that moves nothing (the Updates button's states, a notice hung over the page, controls of fixed widths, Export's options dimmed in place), `round_corners` shared from `widgets`, the drawer's order and More on the foot bar. A release build of the branch as the entry below measured it against a release build of this pass, each a probe copy with a scratch home on the vault of three notes, idle from 10 seconds on, over 20 seconds, measured the same way.

| | Before | This pass |
|---|---|---|
| A vault open, nothing open | 0.30% of a core, 131 MB in two runs | 0.35% of a core, 132 MB |
| A note open | 0.30% of a core, 244 MB | 0.35% of a core, 244 MB |
| Idle wakeups in 20 seconds: the vault, the note | 1 to 2, 0 | 1, 2 |

The same within what two runs of one build differ by (a tick of `ps` is 0.05% here).

Found and fixed: nothing.

Looked at and left as they are:
- On a Mac the hand's sizes and the reach are three flags of the thread set a frame (`set_in_hand`, `set_reach`) and read where a measure is made; `sys::status_bar` is empty off an iPhone and an iPad, and there tells the system only a change.
- A compact window's drawer is built only while it is out (`t_side` over 0), its scrim too; the foot bar copies the theme once a frame it is drawn, and keeps its bounds in a `Cell` for More's menu.
- One file at a time (`Shell::keep_one`): a walk of the tabs when a file is shown, never at a frame.
- The notice is one element hung over the page where it was a line under the strip; the Updates button's state is a match on four fields; the widths that hold a control's longest words are constants, measured once by hand and not by the window.
- `round_corners` paints four small paths a box that has it, as `embed::corners` did before it moved; the terminal's screen rounds its own two corners.
- Settings and Export are drawn only while they are open.

Left for later: a release build measured on a device, as below.

### The iPhone and iPad branch, 2026-11-24

Covers `e36802b` (v0.5.2) to the commit that adds this entry: gpui moved from zed `ce48461e` to `f8cfc7ed` for its iPhone and iPad backend, the toolkit built against it, and everything for an iPhone and an iPad (the insets, the compact window, the settings as a sheet, the watcher, the trash, the fixed container). The release build of v0.5.2 as installed (a copy signed ad hoc, since the signed one carries iCloud entitlements and is killed outside its bundle) against a release build of this pass, each a probe copy with a scratch home on a vault of three notes, idle from 10 seconds on, over 20 seconds: CPU from `ps -o time=`, memory from `footprint`, wakeups from `top -stats idlew`. A Mac with the person's own apps running; the memory of a copy with a note open moved by a hundred megabytes between two runs of one build (the first grammar check and the faces' loading land differently), so those two rows say only that nothing grew out of that range.

| | v0.5.2 | This pass |
|---|---|---|
| A vault open, nothing open | 0.50% of a core, 106 MB | 0.30% of a core, 119 and 132 MB in two runs |
| A note open | 1.25% of a core, 338 MB | 0.20 and 0.25% of a core, 244 and 360 MB in two runs |
| Idle wakeups in 20 seconds: the vault, the note | 4, 0 | 1 to 2, 0 to 5 |

The newer gpui costs a vault's window some 13 to 26 MB at rest, and nothing at a frame that these measures show. In an iPhone's and an iPad's simulator, a debug build, a note open and the keyboard out: 247 MB and 0.8% of a core on the iPhone, 403 MB and 1.4% on the iPad. Those are a Mac's processor and a debug build, and say nothing of a device: a release build is to be measured on one when one is built (`docs/ios.md`, Not checked).

Found and fixed:
- On an iPhone and an iPad the container was asked of the disk at every asking: `sys::fixed_container` made the app's Documents folder (`create_dir_all`, a `stat` when it is there) each time, and it is asked by the page, the card, the path bar and the settings as each frame is built. The folder is made and its path kept once (`OWN`), and the iCloud container's answer was kept already. Found by reading, not timed.
- The device's kind, for On My iPhone or On My iPad in a path (`sys::short_path`), was asked of UIKit at each path drawn; it is asked once (`PAD`).

Looked at and left as they are:
- `window.insets()` and the room figured from it at every frame (`Shell::render`): four numbers the backend keeps, and arithmetic. Off an iPhone and an iPad they are zero and the frame's outer element is one more element with no padding.
- A compact window draws the page that is off the window too: the note's card behind the sidebar's page is still in the frame. Its editor's layout is answered from what it was and its paint is clipped away, 0.02 ms and 0.01 to 0.05 ms in a trace, and a frame is drawn there only while something moves. Left in the tree so its scrollers keep their true places for the scroll router, which reads them by their bounds.
- The watcher on an iPhone and an iPad (`onyx_core::watch`) sleeps in `kevent` until a folder changes, then lists that one folder: a `stat` an entry, on its own thread. Onyx's own save of a note is such a change, so a folder of 2,000 notes is 2,000 `stat`s every two seconds while a person types in one of them. Left: it is the price of holding one descriptor a folder and not one a note, and it is off the window's thread.
- The launch waits for the iCloud container's answer, up to a second and a half on the window's thread (`sys::await_icloud`), with the launch screen showing. In a simulator the answer is at once. To be timed on a device with iCloud.
- The key bindings are made through `sys::key` (a `String` each for `secondary-`), once at launch.
- The long press's listener, the edge swipe's and the settings' `NARROW`: nothing at a frame but while a finger is down or the sheet is up.

- Later the same day, the pages with nothing open sized for a compact window, no tooltip after a touch, and each font row's first tile as a new install's: a page's words take their font from `Look::words` as the frame is built, two reference counts, and the tooltip's listener asks the window one flag when a hover begins. Then the sidebar and the menus at a hand's size: `widgets::hand` reads one flag of the thread and multiplies, a few dozen times a frame, and `tree_row_h` the same flag where a row's place is summed. Then a compact window's page as the whole screen: two more flags of the thread set a frame (`set_reach`), the status bar's ink asked a frame and told to the system only when it changes (`sys::status_bar`), and the foot bar's presence asked a frame as the strip's ends' are. Nothing runs at a frame that did not.
- Later the same day (from `451d8e8`), a compact window's drawer reordered: the vault's block and the tabs over the card, the vault's row at the tree's head left out. The same elements in another order and one row fewer, nothing new at a frame. Then More on the foot bar: one more button, and a canvas that keeps the bar's bounds as it is drawn (`foot_at`, a `Cell` set), as the vault's block has.

Left for later: a release build measured on a device (memory at launch with a large vault, the watcher's listing on a phone's storage, the iCloud wait).

### v0.5.2, 2026-11-23

Covers `abcdd95` to the commit that adds this entry: v0.5.1's release and the v0.5.2 branch (the caret under a note's words, the vault's mark, pasted tables, the source pane's look, the fonts' order and the settings' size, the file chosen and its keys, what is done to the files taken back). The release build of v0.5.1 as installed against a release build of this pass, on a scratch vault of 200 notes in 10 folders made of Onyx's and Emaki's docs, a note of 20,000 lines (1 MB) and a note of 150 tables ruled under their heads; the window in front, the keyboard in the note.

| | v0.5.1 | This pass |
|---|---|---|
| The note of 20,000 lines with the source pane beside it, idle from 40 seconds on | 29.3% of a core, 704 MB | 2.8% of a core, 601 MB |
| Layouts of that note over 5 ms in 30 idle seconds, the pane open | 232 | 3 |
| That note alone, idle from 40 seconds on | 1.55% of a core, 688 MB | 0.85 to 1.6% of a core, 615 to 673 MB |
| A vault open, nothing open | 0.75% of a core, 107 MB | 0.70% of a core, 108 MB |
| The note of 150 tables, idle | 1.5% of a core, 387 MB | 1.55% of a core, 388 MB |
| Idle wakeups in 10 seconds: the note alone, and with the source pane | 21, 6 to 7 | 8 to 9, 7 to 10 |

Found and fixed:
- Beside the source pane the whole note was laid out twice at every frame, so twice at every blink of the caret and twice at every key: the note's sheet asked for its reading width, wider than the room the pane left it, and `max_w_full` cut it, so the editor was measured at the width asked (634 in the probe) and again at the width cut to (330), and each layout took the other's place in the editor's one kept layout. It was so since the source pane came, in v0.5.1 too, and showed only on a long note. The sheet's width is now within its room where it is figured (`Shell::sheet_w`), which the find bar reads too. The sheet stands where it stood: the note's part of a shot before and after is the same pixel for pixel. The first measure of this pass blamed nothing, since no pass had timed the pane open with a long note.

Looked at and left as they are, nothing of them at a frame or in a row:
- The file chosen (`Shell::choose`, the menu bar note's `chosen`): a compare of one path at a tab shown; an asset's row is lit by one compare, not by a walk of the rows chosen.
- The files' journal (`file_undo.rs`, `fsops.rs`): the holding folder is read once at launch and once at a quit or a change of vault; a removal is a rename, and reads the assets again off the main thread.
- A table ruled under its head (`rhythm::widths_of`): two short lists of lengths a table, only for a separator that could be widths, when the note is read.
- The editor filling its sheet (`Editor::fill_page`), the source pane's edges (`render_source`, a frame asked for only while its sheet's top moves), the vault's tile (`tile_ink`), the line numbers' lane: arithmetic.
- The menu bar note and the terminal beside the note measure the note at one width a frame, as the note alone does.

Left for later: nothing.

### v0.5.0, 2026-11-16, the list left for later

Covers what the entry below left for later, in the same commit range, with the same release builds of `635b63e` and of this pass on the same scratch vault, a GIF of 360 frames of 1600 × 840 (28 MB, as Emaki's) and R's reference manual (a PDF of 3,948 pages, 10 MB) added to it; PDF timings from a throwaway test of the dev build.

| | Before | This pass |
|---|---|---|
| The GIF in its own tab | 4,136 MB, standing still | 351 MB, playing, 18% of a core |
| A note showing the manual, open | 744 MB | 302 MB |
| The manual paged through in its frame | 872 MB | 418 MB |
| Five of its pages drawn | 215 ms | 29 ms |
| Its pages' sizes read a second time | 37 ms | 20 µs |

Found and fixed:
- A picture in its own tab, and in the viewer, was drawn from its path: gpui kept it, every frame of a GIF and each on the GPU, until the app quit. `pictures.rs` is Emaki's per-view cache, its GIF and WebP player and its tests; the tab, the viewer and the Assets card's SVGs draw through it.
- A PDF was read and parsed again for every page drawn, for its sizes, its text and its outline; its pages were kept by count; a frame scrolled away kept a dozen; and its text, 460 MB for the manual, was read for every PDF a note showed, whether its words were looked at or not.
- A link card whose page could not be reached was fetched again at every opening, two cards of one link fetched twice, its cache was never pruned and was named by a hasher not promised to stay the same between builds; a card's pictures stayed on the GPU after it went.
- A picture's source not where it said walked the whole vault on the main thread, at every letter of a link typed; the sources met were never let go of, nor the pixels of pictures taken out of the note; a note gone from the disk left its tab's pictures on the GPU.
- The Assets card drew every file at every frame; the tree looked up each row in the chosen list by a walk of it, and copied the list for every chosen row it drew; the folds' motions and the tabs' widths kept a key for everything ever seen.
- The source pane made its spelling marks again at every blink of the note's caret; a language other than English sent the whole note to the system's checker at each pause, where only the blocks not seen before go now; undo kept every step for as long as the tab was open (now 1,000).
- The menu bar note watched each tab's folder with a stream and a thread of its own; it keeps one a folder now. Its closed tabs were never let go of past the last few.
- The font list matched every family of the system at every draw while it was open; a hidden player asked the window for the keyboard at every frame.

Measured and left as they are:
- `vault::tree` on the main thread as a vault is shown, 15 to 20 ms for 5,000 notes, once an opening: what follows the opening reads the tree at once.
- The traffic lights placed at every frame (`fold_lights`), some twenty calls to the system, kept for their place.
- The theme copied a few times a frame, small.
- The source pane copies and compares the note at each key, linear in the note.
- The settings' window is drawn at each of the main window's draws, which now stop with the caret behind another app.
- The menu bar note builds its remembered tabs' editors at launch, a few.
- A GIF playing costs 18% of a core, its frames decoded and drawn at their pace.

Left for later: nothing.

### v0.5.0, 2026-11-16

Covers everything up to `635b63e` and the commit that adds this entry: the first pass, over the whole app. Five reviewers read it by part (the frame and the sidebar; the menu bar note, settings and the shared drawing; the editor; pictures and embedded files; the terminal, watchers and threads), and their findings were checked against the code and measured. Release builds of `635b63e` and of this pass, on a scratch vault of 200 notes in 10 folders, Onyx's and Emaki's docs as notes, a note of 830 KB (20,000 lines) of them, ten photos of 6016 × 6016 in its assets and a note showing them; the window in front.

| | Before | This pass |
|---|---|---|
| A vault open, nothing open, with ten large photos in its assets | 2,243 MB | 107 MB |
| A key typed in the note of 20,000 lines (debug) | 235 ms, every line laid out again | 0.9 ms; an Enter 7.6 ms |
| A frame with nothing changed in that note (debug), each ask of the layout | the whole note's lines walked, hashed and their rows looked up | 0.02 to 0.04 ms |
| That note focused, idle, from 40 seconds on | 1.9% CPU, 667 MB | 1.4% CPU, 494 MB |
| The terminal open and quiet, idle wakeups in 10 seconds | 8 | 3 |
| A vault open and quiet, idle wakeups in 10 seconds | 12 | 6 |
| The note of ten photos | 474 MB | 508 MB (the ten pictures at 2400 pixels, as before; read two at a time) |

Found and fixed:
- The Assets card's thumbnails were made at every vault's opening, whether or not the card was open, every picture at once, each decoded whole: the allocator kept the 2.1 GB it freed. Now only while the card is open, two at a time, each read at the size it needs (Rules).
- The editor laid every line out again at every ask of its layout (several a frame, and the window is drawn at every blink of the caret), and a measure with no width laid it out at 600 points. A letter typed made every line under it new, its key being of whole-text offsets, and an Enter every row under it, rows being kept by index; a code block's colors were read again by its grammar under every line added above it, and each range of its colors was walked against every line of the block. Whether the selection touched a span summed every line above the caret for every span of every line.
- The caret blinked on in a window behind another app's, and in the menu bar note's after its window went: the whole window drawn twice a second for no one.
- The hidden menu bar note followed every key typed in the main window in a note both held: the whole note copied four times, read again and checked again, at every key.
- The terminal looked at its shell 30 times a second while it showed, and drew a shell that had ended 30 times a second; closing the window left every shell running with its threads and screen.
- Every autosave walked the whole vault's tree again (the save comes back as a change), and the watcher was looked at every 300 ms while a vault was open.
- The menu bar note's tree was copied whole at every draw, and its pages before a vault read the configuration and the container's folder several times a draw; the vault blocks and tiles looked at their vault's looks file four times each a draw; the person's picture was looked for on the disk twice a draw; the search copied all its results at every draw to show 40; the folder sheet read the configuration twice a draw.
- The spelling check copied the whole note twice at every key to throw the copies away at the next; it takes them once the pause is up.
- The window's state was written once for every change asked, each flushed to the disk; a write behind which newer ones wait is passed over.
- Every tab's pictures stayed on the GPU when a vault was shown or closed, and the menu bar note's when its tab closed.

Measured and left as they are: the first spelling and grammar check of a note, off the main thread, about 5 seconds of a core for the note of 20,000 lines, then answered from its kept runs; the window drawn at each blink in front (1.2 to 1.4% of a core), which a kept view of the editor alone would bring down.

Left for later:
- A picture opened in its own tab, and its viewer, are drawn from the path, which gpui keeps decoded, every frame of a GIF, and on the GPU, until the app quits: port Emaki's `pictures::Kept`, with a GIF played a frame at a time. SVG rows in the Assets card the same, small.
- A PDF's pages are kept by count, not size (about 120 MB at a frame's width, 1 GB at 4× zoom), a frame scrolled out of view keeps its pages, every page read parses the whole file again, and its pages' sizes are read on the main thread in the layout.
- A link card that could not be read writes no cache, so it is fetched again at every opening; the cache is never pruned and its key is `DefaultHasher`'s; two cards of one link fetch twice.
- A picture's source not seen before is found by walking the vault on the main thread in the layout; `Pictures::found` and `drawn` keep sources no longer in the note until it closes; a deleted note's tab (`drop_tab`) does not let its pictures go on the GPU.
- The Assets card draws every file at every frame, and the tree's chosen rows are looked up by a scan per row; `Motion` and `Tabs::fit` keep keys for every folder and title ever seen.
- The source pane copies and diffs the whole note at each key; a language other than English checks the whole note at each pause; undo has no bound.
- The menu bar note watches each tab's folder with a stream of its own; builds every remembered tab's editor at launch; reads the person's name at every opening.
- Settings: the font list matched against every family at every draw while it is open, and the window drawn at every one of the main window's.
- A hidden player asks the window for the keyboard at every frame (`sync_players`); the traffic lights are placed at every frame (`fold_lights`); the theme is copied several times a frame.
- `vault::tree` runs on the main thread as a vault is shown or renamed.
- Not measured here: the window behind another app's, which a probe cannot put there without taking the person's screen; read from the code, nothing in it wakes now but a terminal's output and the watcher's changes.
