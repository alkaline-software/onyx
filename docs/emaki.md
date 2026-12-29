# Emaki's panel

The person's Emaki beside the note, for asking an agent about the vault. About `crates/onyx-app/src/emaki.rs`, the end of `sys.rs` (Emaki's panel), and `Shell::toggle_emaki`. Emaki's `docs/beside.md` has the protocol and the other half.

**Nothing of Emaki is in Onyx.** Onyx finds the Emaki on the computer, starts a copy of it as a panel, and tells it the room, the vault's folder and the look. What the panel shows is that Emaki's, so an Onyx left as it is has the newest Emaki. A feature wanted in the panel is made in Emaki.

**It is a part of this window.** Emaki has no window for it. Each frame it draws is a surface of graphics memory (`sys::Frame`), painted in the panel's place with `Window::paint_surface` like anything else there: menus, sheets and tips go over it, it slides with its sheet, and a picture of the window has it. A frame held here is not drawn in again by Emaki until it is let go.

## Rules

- **What Emaki says that Onyx does not know is passed over** (`EmakiPanel::heard`), and a word Onyx says is never taken to be needed by Emaki. Either may be years older than the other.
- **A key that has to do with the window, the vault or the note is in `WINDOWS`.** Every other is the panel's while the keyboard is in it, before any binding here hears it (`EmakiPanel::key`). A new key of the window's that is left out does nothing from the panel.
- **A key that types goes by the system's input method first** (`types`, the `EntityInputHandler`). Sent on as a key, Chinese and Japanese could not be written there.
- `vendor/gpui`'s renderer draws the frames: upstream's renderer takes a video's surface alone.

## What it does

⌘⇧A, the View menu's Emaki and the strip's button (`icons/emaki.svg`, the app's scroll) open it at the page's right: a sheet as the source's is, with a grip as the source's has, at a width of its own (`emaki_w`, kept; `EMAKI_W` to begin with, never under `EMAKI_LEAST`). It stays until it is put away, through the last tab closed too. Whether it shows is not kept past a launch. The first opening starts Emaki, which takes a second or two with its icon pale in the place; after that its copy runs on behind a place put away, its sessions with it, until Onyx quits or its window closes, and the panel is there at once. Nothing is drawn for it while it is put away or the window is out of sight (`sync`).

It has the vault's sessions and nothing else: Emaki keeps a panel to its folder, which is always the vault's own, however deep the note showing is. Another vault opened is told to it as its folder.

The keyboard goes to the composer as it opens and back to the note as it goes. The pointer, the wheel, files dropped on it and an input method's words are handed on. A gesture begun in it is its own wherever the pointer is carried (`Scrollers::name_own`). A link in a conversation to a note, a picture or a PDF of the vault's opens here in a tab (`open_from_emaki`). Files to attach are chosen in Onyx's own panel (`choose`), since Emaki's app is not in front.

**Without it** (`State`): not installed, its icon, a line and Download Emaki (its site); too old to be a panel (no `EmakiBeside` in its Info.plist), the same with Open Emaki; it did not open, Try Again. In the first two it is looked for every two seconds while the place is open, and opens by itself once it is there. One that ends after it was up is started again at once, its last frame standing meanwhile, since a newer Emaki may have taken its place.

The Emaki taken is the person's, found by its identifier, else a developer's own build (`sys::emaki_app`). `ONYX_EMAKI` names another for a probe, or says `missing` or `old`. Only the Mac has the panel.
