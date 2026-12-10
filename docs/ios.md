# An iPhone and an iPad

Everything about Onyx on an iPhone and an iPad in one place: what to set up once, how to build it and put it in a simulator or on a device, how it works there and what is gated, how a change is checked there, and how a version goes to the App Store and through its review. The Mac's release is `docs/release.md`; the iPhone's and the iPad's starts from the same commit.

Where it stands: the same app as the Mac's, drawn by gpui's own backend for them (`gpui_ios`: UIKit, Metal, CoreText, carried in `vendor/gpui_ios` with six changes, `UPSTREAM.md` there), built for `aarch64-apple-ios` and, for a simulator, `aarch64-apple-ios-sim`. It is checked in simulators (an iPhone 17 Pro and Pro Max, an iPad Pro 11-inch and 13-inch on iOS 26 and 27.2, an iPhone SE on iOS 18) and on an iPhone 17 Pro and an iPad Pro 11-inch (M5) (What a device showed, below). The store's record is Onyx by Alkaline; its first version, 1.0.0, build 133, was sent for review on December 7, 2026.

## Rules

- **On an iPhone and an iPad no face of the system's is asked for by name** as a run's family or the wordmark's. gpui there cannot read the traits Core Text gives the system's named faces (Optima, Helvetica, Arial, PingFang SC on iOS 26): it skips each such face, falls back to its own last faces (`.ZedSans`, which is IBM Plex Sans, carried for that, `fonts::FACES`), and where one passes its check core-text unwraps a trait that is not a number and panics. The faces named behind a run (`fonts::cjk_behind`) are a cascade Core Text reads itself, and are safe. Taking IBM Plex Sans out of the carried faces made every launch there panic at the first word.
- **What an iPhone and an iPad cannot do is gated with what happens instead**, as for the other systems (`docs/platform.md`): no shell (`terminal_none.rs` stands in the terminal's place), no menu bar note, no second window (the settings are a sheet of the main one), no panel to choose a folder or a file in (the container is fixed, `sys::fixed_container`), no file manager to show a file in and no printing (their choices are left out of every menu, `menu::NOT_HERE`), no Export (`export_none.rs`), and no update of its own (`update::from_store`).
- **Every per-system call in `sys.rs` has a body for an iPhone and an iPad**, and `scripts/release-check.sh` type-checks `aarch64-apple-ios` with everything else, so a line that builds only on a Mac is found before a tag.
- **Changes to gpui's backend go in `vendor/gpui_ios/`**, a copy of the pinned gpui's own, each marked `(Studio addition.)` and listed in its `UPSTREAM.md`, and moved with the pin.
- **Nothing on the window's thread reads a file that is not on the device** (`vault::at_hand`, What a device showed, below).
- **What a finger presses lays `widgets::press_light` first in itself, nothing is reached by a hover alone, and what floats stands on the system's glass** (A finger, and Glass, below; `AGENTS.md` has the short form).
- **A build's number is taken once for a version** (the count of commits, `ONYX_BUILD` over it), so a second upload of a version needs a commit of its own.
- **Nothing goes to review without the person's word** (`store-ios.R --submit`), and nothing is sent to App Store Connect that has not been tried on a device or in a simulator first.
- **The download stays under 200 MB** (The size, below): nothing large is built into the executable.

## One-time setup

### On the Mac

- Xcode, with the iOS platform and its simulators (`xcodebuild -downloadPlatform iOS` when a new Xcode comes without them). From Xcode 27 the simulators' window is DeviceHub, in Xcode's own folder (`open -a /Applications/Xcode.app/Contents/Applications/DeviceHub.app`), where Simulator.app was; nothing here needs it open, since every script drives a simulator from the command line.
- `rustup target add aarch64-apple-ios aarch64-apple-ios-sim`: the device's target, which `release-check.sh` type-checks too, and a simulator's.
- `brew install xcodegen`, for `scripts/touch.R`'s UI test (A finger through UIKit, below).
- R's `httr2`, `jose`, `openssl` and `jsonlite` for `scripts/store-ios.R`, and `png` for `scripts/store-shots.R`.

### In the developer account

At developer.apple.com, Certificates, Identifiers & Profiles, signed in with the account whose team signs the Mac's release (the Mac's and the iPhone's app are one App ID). An account of a person shows the person's name as the store's seller; a company's name there takes an organization's account, with a legal entity and a D-U-N-S number.

1. **The App ID** (Identifiers, +, App IDs, App): explicit, `com.alkalinesoftware.onyx`, with iCloud on. The Mac's release made it, with the container `iCloud.com.alkalinesoftware.onyx` (Identifiers, iCloud Containers) assigned to it (`docs/release.md`, One-time setup); the iPhone and the iPad use both as they are, so a vault in iCloud is on every device.
2. **The certificates**, which Xcode makes: Settings, Apple Accounts, the team, Manage Certificates, + Apple Development, then + Apple Distribution.
3. **Each device a build is tried on** (Devices, +; the platform iOS, iPadOS, tvOS, watchOS, visionOS): a name that tells it from an older one with the same name, and its UDID, which `xcrun devicectl list devices` gives with the device joined. A device replaced keeps its row; Disable takes it out of new profiles, and a hundred iPhones a year may be registered.
4. **The development profile** (Profiles, +, iOS App Development): the App ID, the Apple Development certificate, the devices (no Macs; Offline support No, which lasts a year), named `Onyx Development`. Downloaded and kept beside the Mac's as `~/Library/MobileDevice/Provisioning Profiles/Onyx_Development.mobileprovision` (`ONYX_IOS_PROFILE` names another). A device added later needs the profile made again with it.
5. **The store's profile** (Profiles, +, App Store Connect, under Distribution): the App ID and the Apple Distribution certificate, named `Onyx App Store`, kept as `Onyx_App_Store.mobileprovision` beside it (`ONYX_IOS_STORE_PROFILE` names another).

### In App Store Connect

1. **The app's record** (Apps, +, New App): the platform iOS, the bundle ID above, the SKU `onyx` (a label for the account's own reports, unique among its apps and shown to no one), and a name. The store takes a name once across every country, and Onyx alone was taken, so the record is Onyx by Alkaline; the name under the icon is the bundle's own, Onyx, which need not be unique. The version the record starts with is renamed by `store-ios.R` to Cargo.toml's.
2. **The API key the scripts use** (Users and Access, Integrations, App Store Connect API, Team Keys, +): access App Manager. Its `.p8` file is offered once: keep it as `~/.appstoreconnect/private_keys/AuthKey_<key id>.p8`, where `altool` looks, and the key's ID and the page's Issuer ID in the shell's profile, typed by the person, never written in the repository:

```
! echo 'export ASC_KEY_ID=<key id>' >> ~/.zshrc
! echo 'export ASC_ISSUER_ID=<issuer id>' >> ~/.zshrc
```

3. **What `store-ios.R` sets once and keeps from a version to the next**, through the API: the category (Productivity), the age rating's answers (none of anything, 4+), the content rights (no third party's content), the price (free), the countries (all but mainland China, which wants a filing number, and the European Union's 27, which want a trader's status declared under the Digital Services Act), and the notes for the reviewer (`ios/store/review_notes.txt`: what the app is for and who for, how to start it with no account, the outside services it reaches, that no region differs, the open licenses of what it carries, and no purchases; the answer to App Review's first question under 2.1, which asked for them in every version). The banners App Store Connect shows about mainland China (a security assessment, a statement on generated content) and the EU's trader status are for selling there, and block nothing elsewhere.
4. **What the API does not take, set by the person on the app's page:**
   - **App Privacy** (under General): Get Started, "No, we do not collect data from this app", Save, then Publish; the privacy policy's address is `https://github.com/alkaline-software/onyx/blob/main/PRIVACY.md`. Onyx collects nothing (`PRIVACY.md`), so the label is Data Not Collected.
   - **App Review Information**, on the version's page: Sign-in required off, and the contact's first and last name, phone with its country code, and email. The notes are `store-ios.R`'s.
   - **Pricing and Availability**: iPhone and iPad Apps on Apple Silicon Macs off, since the Mac has its own app from GitHub's releases and the Mac App Store is not used (`docs/release.md`, The stores); and Apple Vision Pro off, where Onyx has never been tried. Save at the top right.
   - **Release of a version**, at the foot of the version's page: left as it is, a version goes on the store as soon as it is approved; Manually release this version lets the person choose the day.
5. **Export compliance** is never asked: `ITSAppUsesNonExemptEncryption` is false in `ios/Info.plist`, since Onyx uses no encryption but the system's own (HTTPS).

### The device

A device takes a development build only when it is registered and named in the development profile (above), and with **Developer Mode** on: Settings, Privacy & Security, Developer Mode (offered there once a build has been sent to it), on; the device restarts, and once unlocked asks to confirm. A build is installed only while the device is unlocked, and starts only then.

## Building and running

### In a simulator

```
cargo build -p onyx-app --target aarch64-apple-ios-sim
scripts/ios-app.sh "iPhone 17 Pro"
```

`scripts/ios-app.sh` makes the bundle, installs it in the simulator named (else the one booted, else an iPad), boots it if it is not, and starts the app with every `ONYX_` variable handed on (`--stay` installs and does not start it, `--log <file>` keeps what the app prints). A simulator's build is signed by nobody, under the dev build's own identifier, and keeps its vaults in the app's own folder, not in iCloud. A simulator is made once for a device and a system the Mac does not list yet:

```
xcrun simctl list devicetypes; xcrun simctl list runtimes
xcrun simctl create "iPad Pro 11 (iOS 27.2)" com.apple.CoreSimulator.SimDeviceType.iPad-Pro-11-inch-M5-12GB com.apple.CoreSimulator.SimRuntime.iOS-27-2
```

To see it and press it by hand, open DeviceHub and choose it in its list; a probe never needs it open (Checking, below).

### On a device

```
cargo build --release -p onyx-app --target aarch64-apple-ios
scripts/ios-app.sh --device
```

The release build, signed with the Apple Development certificate, `ios/Onyx.entitlements` and the development profile, under Onyx's own identifier: it takes the place of the store's copy there and opens the person's vaults in Onyx's iCloud container. The debug build is too slow in the hand to say anything. The device is the one joined to the Mac, by cable or on the same network, unlocked, with Developer Mode on (One-time setup, The device).

### The bundle

No packager makes one from a Cargo manifest, so `scripts/ios-bundle.sh` does, for both scripts: the executable, `ios/Info.plist` (the whole of it: gpui's scene delegate `GPUIIosSceneDelegate`, the launch screen as a color, the orientations, the screen's own pace on an iPhone (`CADisableMinimumFrameDurationOnPhone`), the languages, Files' access to the app's Documents, the iCloud container, no encryption to declare), the privacy manifest `ios/PrivacyInfo.xcprivacy`, and `ios/Assets.xcassets` compiled by `actool` (the icon, the full square with no alpha channel, from `make-icon.sh`; `LaunchGround`, the frame's ground light and dark). Its version is Cargo.toml's and its build number `ONYX_BUILD`, which `release-ios.sh` sets to the count of commits (0 for a simulator's or a device's try). `IPHONEOS_DEPLOYMENT_TARGET` in `.cargo/config.toml` is the oldest system, iOS 17, for the compiler and every C dependency, and the script writes it as `MinimumOSVersion`.

What an iPhone's build leaves out is gated in the manifests, not only in the code: Typst and the PDF's, Word's and the web page's writers are `onyx-core`'s dependencies off iOS alone, so they are not compiled for it, and the core's `pdf`, `docx` and `html` commands are not there either.

## How it works there

### Files, iCloud and the system's services

- **The container is fixed** (`sys::fixed_container`): Onyx's iCloud container when the bundle has one, the Mac's own (`iCloud.com.alkalinesoftware.onyx`, `ios/Onyx.entitlements`), so a vault made on either is on both; else the app's own Documents, which Files shows as On My iPhone, Onyx. An app there reaches no other folder and gpui has no folder panel, so Choose Container… and Close Container are not offered, and Settings, General says where the container is. The iCloud answer is waited for at launch, up to a second and a half (`sys::await_icloud`), since the first page drawn is the container's vaults.
- **The app's own folder moves** when the app is updated or restored (`…/Containers/Data/Application/<a new id>/`). Every path the window remembers is read through `sys::rehome` (`UiState::rehome`), which takes a path under an older folder to the same place under this one. The settings and the state are in `Library/Application Support/Onyx` there (`paths::root`), not `~/.onyx`: the one place an app may make a folder that is backed up and that Files does not show.
- **The vault's watcher is Onyx's own** (`onyx_core::watch`): the `notify` crate's watcher there opens a descriptor for every file of the tree, and an app may hold a few hundred. Onyx's holds one for each folder, lists a folder again when it changes and says what came, went or has another time or length. A note another app writes in place changes no folder, so every folder is listed again when the app comes back to the front (`vault::look_again`, from the window's activation), the only time that can have happened.
- **The trash** is `NSFileManager.trashItem` (`vault::trash`), Recently Deleted in Files. The system has one only for what is in the app's Documents or in iCloud; what Onyx holds out of a vault (`file_undo`) is under its support folder, so such a thing is moved into Documents first and trashed from there. In a simulator both end in `Documents/.Trash`.
- **A note changed on another device comes while it is open** (`sys::follow_icloud`, a `NSMetadataQuery` of the container's documents, running while the app runs). iCloud tells the device a file changed elsewhere and brings it only when asked, or when a query is running, as this one is; it lands in place, which changes no folder, so the vault's watcher never heard it and the note stayed as it was until it was opened again. Each file seen older here than in iCloud is asked for if it is not already coming, and once it is the newest the window has the vault looked over (`sys::icloud_landed`, `vault::look_again`), which finds it as any write from outside and joins it into the open note. On an iPhone 17 Pro a line added on the Mac was in the open note about a minute later, iCloud's own time.
- **The person's name comes from the Mac** (`sys::share_name`): an iPhone tells an app no name, so a Mac's Onyx writes the name it greets by into `Profile/name.txt` in Onyx's iCloud container, outside its `Documents`, which iCloud Drive does not show, and an iPhone's reads it at launch on the container's thread (a few seconds at most) as the gray name in Settings and the greeting's.
- **A picture for the person is chosen in the system's picker of the photos** (`sys::pick_picture`, `PHPickerViewController`, which needs no leave to read the library): the picture is drawn as it is seen, its short side at most 1024 points, written as a PNG and kept as on a Mac.

### The window and the keyboard

- **What the system keeps of the window is left clear** (`Shell::safe`, from `window.insets()`): the status bar, the home indicator, the sides of a turned iPhone, and the keyboard while it is out. The window's parts are laid out in the room that is left, on the frame's ground, and the status bar's ink is light on the frame, which is dark in both appearances, and follows the page in a compact window, whose note runs under it on its own paper (`sys::status_bar`; `docs/window.md`, A compact window).
- **The system's own parts of the window wear Onyx's appearance** (`sys::interface_style`, from `look::apply`): the window's `overrideUserInterfaceStyle` is Onyx's Light or Dark, and the system's own for System, so the keyboard and the edit menu are dark under a dark Onyx on a light iPhone. Set before the system's appearance is read, or System would read the one asked.
- **The keyboard comes out for a handler that says it takes text and how long its text is.** gpui's backend asks `accepts_text_input` and `text_length_utf16` before it takes the keyboard's focus: the editor answers the first with yes there alone (on a Mac it says no, for its keys' sake, `docs/editor.md`), and with no while it reads only, so a note that takes no change brings no keyboard out, and the toolkit's fields are given the second (`vendor/gpui-component`, `UPSTREAM.md`). A handler missing either shows a caret and no keyboard. The system may put the keyboard away with the words still its owner (a finger drawn down into it), so a press in the words asks for it again (`Window::request_virtual_keyboard`).
- **The keyboard comes only where it was asked for.** A text that takes typing and has the keyboard's focus brings the keys out, so focus is not given to a note's words for anything but a press in them: a piece selected leaves the keyboard where it is (`select_object`), a tap that opens the viewer gives none, what closes over the page gives the keyboard back to the words only when they had it before it came (`Shell::note_keys`, `focus_editor_or_shell`), and a compact window's drawer takes it from the note it comes over.
- **In a note the touch keyboard has no aids of its own**: no capitals, corrections, suggestions, smart quotes or dashes (`Editor::text_input_configuration`, `vendor/gpui_ios/UPSTREAM.md`, 7). A sentence's capital and the spelling and grammar marks are the editor's, as on a Mac and in Emaki's composer (`docs/editor.md`, Spelling, grammar and capitals); with the keyboard's own, a capital deleted came back at the next letter and words were changed as they were typed. A tap in a mark brings its corrections in the system's edit menu. The toolkit's fields still correct, capitalize and suggest (`vendor/gpui-component`, `UPSTREAM.md`, 79), but in a field kept `plain` (a link's address); gpui's default turns every aid off, and a note's name came out in small letters with no suggestions. Its Return in a field where Enter submits (a new note's name, a rename) submits, as the key does (78); it arrives as a line break typed, never as the key.
- **A hardware keyboard's keys are gpui's keys** (`vendor/gpui_ios/UPSTREAM.md`, 6): a key pressed on a Magic Keyboard is the same keystroke as on a Mac, so the bindings work there (⌘A, ⌘ and ⌥ with the arrows, ⌫ held, ⌘Z, ⌘C, ⌘B, ⌘N), and a key no binding takes goes on to UIKit, which types it or hands it to the input method. While an input method composes, every key is the input method's.
- **A menu keeps clear of what the system keeps** (`widgets::float_margin`): gpui holds a menu inside the window, and the keyboard is part of the window there, so a menu opened low stood half under the keys.

### A finger

- **A finger is read by gpui**: a tap is a press and a release, a pan scrolls with its own momentum through the scroll router, a swipe from the screen's edge is `on_back_gesture`. A finger held still is the right button (`Shell::render`'s listener for `LongPressEvent`), so every menu a right click opens is there, but in a note's words, which are the system's text's (below). Nothing follows a finger as a held button follows a pointer: an edge is not dragged, and a row or a tab is not moved.
- **gpui acts on a touch only once it knows what it is**, a tap at the lift and a scroll at the first move, and it draws no hover's style after a touch, so nothing under a finger said it was felt until the finger had left. What a finger presses lays `widgets::press_light` first in itself: a wash of the ink while a finger rests there, asked for 90 ms after the finger lands (`Shell::finger_down`), as the system's own lists wait, so a finger that lands to scroll flashes nothing. The window hears the landing as gpui's offer of a touch drag (`TouchDragEvent`, which nothing claims). When the press is over, by a lift, a scroll begun or a held finger's menu, the pointer gpui left where the finger touched is sent off the window (`Shell::finger_done`): left there, an `on_hover` listener under it stayed on. A new thing a finger presses needs the light, or it is the one thing on the screen that does not answer.
- **A fling goes on by gpui's own count for as long as its speed lasts**, a second and more after a hard flick, whether its scroller reached its end at once or not, and a touch while it counts is read as one that stops the fling, never a tap: a list flicked to its end took no press for that long. The router says when an event moved nothing (`Scrollers::spent`), and the window ends the fling there with a touch of its own making, begun and taken back at once (`Shell::end_fling`), the one thing that ends gpui's count.
- **A press gpui reads as a pan is a press all the same** (`Shell::finger_pan`). gpui decides what a touch is before it knows what is under it: one that moved ten points is a pan (eight until the backend gave its own tuning, `vendor/gpui_ios/UPSTREAM.md`), and one that lands while a fling still counts stops the fling wherever it lands, and neither is ever a tap. A button of the system's takes both, nothing there being scrolled, and a thumb stretched to a corner rolls: the sidebar's button took one press in a few, and after a flick of the note no button answered for two seconds and more. The window follows each finger's pan and, when the finger lifts, presses where it began in two cases: the pan began on a thing a finger presses (`widgets::pressed_at`, the places `press_light` was laid in the frame) over nothing that scrolls, and went no further than `ROLL`, 24 points; or the touch landed during a fling outside the scroller that was flinging and stayed within a tap's reach (the note still coasts and a button on the bar is pressed). A pan begun over nothing that scrolls leaves no fling to count. What floats over a scroller and is no part of it says where it is (`Scrollers::fixed`: the bar at the foot, the sidebar's button), so a gesture begun on it belongs to nothing that scrolls and the note under it stays still. The sidebar's button stands at the screen's edge, where a press that rolls is the system's edge swipe by then: such a swipe begun on the button and let go within `ROLL` is the press it was (`side_pull_goes`), and a second tap in a row there is not a second press.
- **Nothing under a finger comes and goes with a pointer.** What a pointer's hover brings on a Mac is brought another way there, or a tap flickers it on and off: a file's bar shows while its piece is the one selected (`Editor::pointer_on`, `Embed::settle_bar`), a tab's file keeps its bar, and the bar stays in sight while the piece is, below the page's fading edge, a frame being taller than what a phone shows of it (`frames_in_view`, `Embed::set_head_down`). A frame as wide as the page stood in the way of every pull up the note, so it scrolls by itself only while it is the piece selected, by a tap in it, and else the pull is the note's (`Embed::router`). A card is a link under a finger and a tap follows it; a picture's tap opens the viewer; a finger held on either selects it and gives its menu. The bar's buttons are a finger's size there (`HEAD_H` 44, `BUTTON` 34).
- **Words are selected as the system's own text views select them** (`editor/touch.rs`, `sys/text_touch.rs`). A double tap takes a word and a triple a line. A finger held on words picks up the caret with the system's loupe over it (`UITextLoupeSession`) and lets it go where it lifts; in a note that reads only it takes the word and runs by words. The selection's two ends have handles as the system draws them (a bar as tall as the caret, a knob over the start and under the end, in the caret's ink), which a finger that lands on one drags, the loupe over the end it moves (a `TouchDragEvent` claimed as it begins, so the page does not scroll); an end does not pass the other. A double or a triple tap, a hold or a handle let go, and a tap on the caret where it stands bring the system's edit menu over the selection (`UIEditMenuInteraction`, its words the window's own: Cut, Copy, Paste, Select, Select All, as the words allow), whose choices come back to the window as actions on the words that have the keyboard (`sys::listen_edit_menu`); it follows what it stands over as the page scrolls and goes when the selection changes. A finger held on a link, a picture, a task's box or a table's handle is not the words' and keeps the app's menu. The caret is not taken where a finger lands, as a handle is: the second tap of a double one lands where the first put it.
- **Every step of the edge swipe is sent to where it began**, and what claimed it has moved from under there by the second (`docs/window.md`, A compact window): the steps after the first are heard by the window, not by an element.
- **No tooltip comes after a touch** (`vendor/gpui-component`, `UPSTREAM.md`, 77): gpui leaves the pointer where a tap ended, so the button tapped was hovered from then on and showed its tooltip, keys and all, until the next touch. The keys themselves are bound as on a Mac, for a keyboard joined to the device. gpui's backend reports no pointer's hover there, a trackpad's on an iPad neither, so no tooltip shows on either yet.
- **A pull past a scroller's end stretches and springs back** (`scroll.rs`, `stretch`): gpui holds a scroller's offset to its ends at every frame, so the router keeps how far a finger went past an end and the scroller itself is moved by UIKit's curve of it (`stretch_of`, a relative top where the scroller is laid out); let go it comes back as a spring, and a fling that reaches an end goes past it by its speed and comes back. The note, the sidebar, the assets, the search, the settings and the page before a vault stretch. A stretch held by a finger is not a spent gesture, or the window's end of a fling cancelled the finger's own pan.

### Glass, search and find

- **What floats stands on the system's glass** (`glass.rs`, `sys::glass`). gpui draws the window into one layer and cannot blur what is behind an element, so a plate of glass is a view of UIKit's laid over gpui's: Liquid Glass (`UIGlassEffect`) on iOS 26 and later, the thin material before it. What is under such a view is blurred by it, so a plate's icons are drawn by the system too, in the plate, from the app's own files (an SVG drawn once to a template picture); a plate holds icons and washes, never words gpui would set in Onyx's faces, so a menu, a sheet and the sidebar stay gpui's own. The one place a plate holds words is a search's or a find's field and its count, which are the system's own (`glass::field`, a `UITextField`, and `glass::label`, a `UILabel`): its keyboard, input methods, clear button and Search key are the system's, and what it says comes back to the window as `glass::FieldEvent`s over a channel the window listens to. A plate with a field takes touches, the field's own and, on the rest of the plate, the next responder's, gpui's view. UIKit's text field keeps its input traits on an object of its own, so objc2's check of a message finds no such method on the field and they are sent bare (`trait_to`). A plate and its marks name themselves as they are painted (`glass::plate`, `icon`, `wash`, `field`, `label`) and the frame's are told to the system once it is drawn (`glass::flush`, which tells it only what changed); the views take no press, so the element that named the plate is still what is pressed. The views stack as gpui painted their plates, not as they were made (`bringSubviewToFront`, told only when the order changes): made in another order, the keyboard's bar stood over the find's bar laid at the same place. The glass moves as the system's does: Liquid Glass condenses into place as a plate comes (its effect set in a spring of UIKit's) and melts back as it goes while it shows (a field on it lets the keyboard go as the melt begins, not as it ends, so the keyboard leaves at a tap as Safari's does), and a plate a finger is on swells on a spring, more for a small button than a wide bar, the icon nearest the finger rising in it, and settles back as the finger lifts (a plate's hitbox read as `press_light` reads its own; placed by bounds and center so the scale holds). It answers from the finger's landing (`widgets::finger_down`), not after the wait `press_light` keeps, and a tap's lift waits for the swell to come whole (`SWELL`), so a short tap shows as a hold does, as the system's buttons answer a tap. Liquid Glass is the system's interactive glass (`isInteractive`) and takes the touch for its own light; UIKit sends a touch a view does not use on to the next responder, gpui's view behind it, so the press still reaches the element. The system's views stand over everything gpui draws: what gpui draws over a plate says so (`glass::cover` in a scrim, a sheet's ground, a menu's card; `cover_by` for a drawer or a viewer that says how far it has come), and a plate painted before a cover that lies on it fades as the cover comes and returns as it goes, while one painted after it (a sheet's own close button) stays. On glass: the bar at the page's foot, the bar over the keyboard and its button, the sidebar's button and the close button at the title row's other end, a phone's search and find bars, the settings' close button and the viewer's buttons; and every button of an icon alone that stays where it is, as the system's own single buttons are (`widgets::glass_button`): the sidebar's and the search's on an iPad too, standing apart as round plates do, the tabs' row's ends (Source and More on an iPad; Reading belongs to a compact window, whose bar carries it) and its plus, the card's head tools (Collapse All Folders, New Note and New Folder, New Vault), the gear, the drawer's tools and an iPad's find bar's buttons, each round and its plate dark or light as its ground (the sidebar's frame is dark in either appearance, and light glass lost its icons there), a button that is on washed in the accent under its icon. A tool on a row that scrolls (a folder's own, under the pointer) and a piece's bar in a note stay gpui's: the system's glass is not clipped by gpui's scroll. The card the rail flies out covers what is under it (`glass::cover`). Elsewhere `glass::on` is false and each draws the plate it always did.
- **Search and find are Safari's on a phone** (`Shell::safari`, `render_safari_bar`): a bar at the foot, over the keyboard while it is out, of a round button that closes it, a pill with the system's own field (and, for find, its count) and, for find, a pill of the previous and the next. The foot bar's magnifier finds in the note showing, as Safari's finds in its page, and searches the notes on the vault's page; the drawer's searches the notes. The search's bar stands over what was showing, which stays in sight until words are typed; then the notes found cover it from the top on the page's ground. A press anywhere but a bar and a note found puts either away, as the X does (`find-off`, the search's own ground); the page still scrolls under the find, since the router goes by where a gesture begins. A field's words are put in it and the keyboard given or taken by a number asked once (`search_set`, `search_focus`), so a frame never fights a press the person made in it. While the keyboard is the note's, its bar stands where the find's would and the find's waits.

### Sizes and layout

What each part looks like in a compact window, and the sizes for a hand, are in `docs/window.md` (A compact window, What the system keeps of the window) and `docs/design.md` (The window, On an iPhone and an iPad).

- **A window narrower than 720 is compact** (`docs/window.md`, A compact window): an iPhone upright, an iPad's narrow window.
- **An iPad is drawn for a finger, at any width** (`widgets::in_hand`, true in every window there; `widgets::hand` takes a Mac's 13 points to 16): the sidebar, the strip and its buttons, the path's row, the menus, the settings and the sheets. At a Mac's sizes an iPad's window as wide as a Mac's had words of 12 points and rows for a pointer. What is laid out otherwise in a compact window (no plus after the tabs, what a note embeds the page's width) asks `widgets::compact`. The settings' sheet is a finger's size too, and where the room is narrower than that (an iPad upright) the faces' tiles stand two to a row.
- **One file is open at a time on an iPhone** (`sys::one_file`), with no tabs' row; an iPad has the Mac's tabs (`docs/window.md`, A compact window).
- **What a note embeds stands the page's whole width on a phone** (`widgets::full_width`): a picture (never past its own size, which would blur it), a file's frame and a large card, whatever width the note asks, and its bar has no width or place to set and its edge takes no drag. A table stands the page's width too, its columns as wide as their words ask with the room left shared (`docs/editor.md`, Tables).

### Left out for now

Export and printing (the sheet is laid out for a wide window and ends in the save panel), and with them Typst and the PDF's, Word's and the web page's writers, which are not built there (`onyx-core`'s Cargo.toml; `export_none.rs` stands in for the sheet, and `onyx_core::marks` holds what the editor reads that `pdf.rs` did), and a picture pasted from the clipboard (gpui's clipboard there is text).

### What a device showed

A release build is put on an iPhone 17 Pro (`scripts/ios-app.sh --device`, signed with the Apple Development certificate, `ios/Onyx.entitlements` and the development profile, under Onyx's own identifier): it installs, starts, and works in the hand as in the simulator, with the vaults of Onyx's iCloud container. A device takes the build only when it is registered in the developer account and named in the profile, and with Developer Mode on, which the device offers in Settings once a build has been sent to it (One-time setup, above).

What a device showed that a simulator could not, each measured there with `ONYX_TRACE` (`docs/optimize.md`, the log):

- **A file in iCloud may be on the device by its name alone**, its contents fetched when it is first read, and that read waits for the network: 1.0 to 1.6 seconds for a note of a few hundred bytes, on the window's thread, at every note not opened on that phone before; a PDF a note embeds the same, in the layout. A Mac keeps its files, so it was never seen there. `vault::at_hand` says whether a file's contents are here (one `lstat`, the system's `SF_DATALESS` flag), and nothing on the window's thread reads a file that is not: a vault is asked for whole as it is shown and as the app comes back to the front (`sys::bring_vault`, `NSFileManager.startDownloadingUbiquitousItem` for each file not at hand, on a thread of its own), a note pressed before it has come is read on a thread of its own and opens when it is here, its row wearing a cloud meanwhile (`Shell::await_note`), a picture or a PDF's size is not read until the file has come (`Pictures::size_of`, `waiting`), and a vault's folder looks likewise (`folder_look::ensure`). A simulator's files are the Mac's and are always at hand; `brctl evict <file>` on the Mac makes one that is not.
- **The screen draws 120 frames a second and gpui's display link asked for 60** (`vendor/gpui_ios/UPSTREAM.md`).
- **A frame waited for its drawable.** gpui's backend paced the window from a `CADisplayLink` and took each frame's drawable from the layer, which waits until the compositor lets one go: once one frame fell behind, every frame of that scroll slept out the rest of its 8.3 ms on the window's thread, and it began so at whole launches. A simulator never shows it. Each window has a `CAMetalDisplayLink` of its own now, which brings the drawable with the frame (`vendor/gpui_ios/UPSTREAM.md`, 5).
- A frame of a note scrolling is 1 to 3 ms there, with pictures, frames and cards in it or none, and a key typed changes the text in a tenth of one.

### Not checked

Not tried yet: the system's field of a search under a real finger and the system's keyboard, the glass's spring under a real press, the picker of the photos on a device, glass on a system before iOS 26 (the thin material, seen in no simulator yet), Recently Deleted as Files shows it, the system keyboard's quotes and dashes under real keys (smart punctuation is off in a note, and probes type through `insertText:`, which it does not touch), a trackpad on an iPad, the screen turned, Split View and Stage Manager, and a vault with no network while its files are not at hand (a note pressed then waits with its cloud until the network is back). A probe's touches go through gpui's reading of them, and typing through UIKit's `insertText:` (Checking, below), not through the screen, so what a real finger and the system's keyboard do is seen only on a device.

## Checking

A change a person sees is looked at here too (`docs/principles.md`, The standard; `docs/probing.md` for the Mac's copy and the steps both share).

A simulator stands in for the device, with no Simulator window open: it is booted and driven from the command line, and nothing reaches the person's screen.

```
cargo build -p onyx-app --target aarch64-apple-ios-sim
ONYX_HOME=<scratch>/home ONYX_VAULT=<scratch>/vault ONYX_GO='tap=70,276;wait=500;tap=200,300' scripts/ios-app.sh --log <file.log> "iPhone 17 Pro"
xcrun simctl io "iPhone 17 Pro" screenshot <file.png>
```

`scripts/ios-app.sh` makes the bundle, installs it in the simulator named (else the one booted, else an iPad) and starts it with every `ONYX_` variable handed on. Each variable is handed on whole, spaces and all. A simulator's app reads the Mac's own files, so the scratch home and vault are the Mac's. `ONYX_SHOT` takes no picture there: `simctl io … screenshot` does, from outside, whenever it is asked, so wait for the steps first. `--log` keeps what the app prints (`where`, `files`, `uikeys`), through the simulator's console; `where` says how many files are open too (`open 1`), which on an iPhone is never more than one.

A device is the person's own: `scripts/ios-app.sh --device` signs the release build with the development profile and puts it on the device joined to the Mac, under Onyx's own identifier, so it stands where the store's copy would and opens the person's vaults. `ONYX_GO` and `--log` work there as in a simulator, but nothing on a device is a probe's to change, and a scratch home or vault on the Mac means nothing to it. A scratch copy goes into the app's own container instead, where neither iCloud nor Files sees it (`xcrun devicectl device copy to --domain-type appDataContainer --domain-identifier com.alkalinesoftware.onyx --source <vault> --destination tmp/qa/<name>`), and `~/` in `ONYX_HOME` and `ONYX_VAULT` is that container (`ONYX_HOME=~/tmp/qa/home ONYX_VAULT=~/tmp/qa/QA`), so the person's settings and vaults stay as they were. `xcrun devicectl device capture screenshot --device <id> --destination <file.png>` takes the device's picture. Look at a device with the person, for what a simulator cannot say: iCloud, speed in the hand, a real finger.

The steps of `ONYX_GO` for a finger and a keyboard, each in its turn, in the window's points from its top left (the status bar is part of the window, so a row's place is its place in the picture divided by the screen's scale):

| Step | What it does |
|---|---|
| `tap=<x>,<y>[,<taps>]` | a touch begun and ended there; `2` a double tap |
| `pan=<x>,<y>,<to x>,<to y>` | a touch begun at the first place, moved to the second in ten steps and lifted: what is under it scrolls, and goes on by its own momentum |
| `longtap=<x>,<y>` | a touch held 700 ms, then lifted: the right button there, so a row's or a note's menu |
| `back=<how far>` | the swipe from the screen's edge, begun 12 points in and pulled in ten steps with a frame drawn between each, 0 to 1, let go there: past a half the system says it went back. `back=<how far>,1` leaves the finger down there. Sent in one frame, as it once was, it could not show a step lost to a page that had moved |
| `roll=<x>,<y>,<dx>,<dy>` | a thumb's tap that rolls: down there, moved by so much in four steps, and lifted. Past ten points gpui reads it as a pan, and on a button it is to press all the same |
| `panhold=<x>,<y>,<to x>,<to y>` | a finger's pan as `pan=` moves, held at its end 1.5 s before it lifts: a scroller pulled past its end shows its stretch then; `holds` on stderr as it stops |
| `rest=<x>,<y>` | a finger that rests there 450 ms and is taken back by the system: no tap, no long press, and for that while what is under it is lit. `rests` on stderr as it lands, to time a picture by |
| `open=<part>` | the vault's first note with that in its name, shown: for a device, whose paths a script does not know |
| `uikeys=<words>` | typed as the keyboard types them, `\n` its Return: handed to the view that has the keyboard by UIKit's own `insertText:`, a key at a time, each in a turn of the run loop of its own (in one, the words were a paste, which gets no capital), and `uikeys true` on stderr when a view took them |
| `uidelete` | the keyboard's delete key once, the same way |

`tap`, `pan`, `roll`, `rest`, `longtap` and `back` go into gpui as the screen's touches do and through its own reading of them, so they check everything from there on, not UIKit's hit test. `uikeys` and `uidelete` go the whole way a typed key does (UIKit, gpui's backend, the input handler), which `type=` skips; they need the keyboard out, which it is once a tap has put the caret in words or in a field. A mouse's steps (`press=`, `drag=`) work there too and say nothing about a finger.

`reading` turns Reading on or off (`docs/window.md`), as the sidebar's step does, as the copy starts. `mark` prints `mark` at its turn: a script that watches the log takes a picture at each, so one launch gives a picture of every state the steps pass through. A press during a fling is `pan=…;wait=-900;tap=…`, the tap landing while the pan's momentum still counts. A tap while the keyboard is out lands on the window under the keys, where no finger reaches: keep such steps above the keyboard.

The system's glass is not gpui's to draw, so `shoot` does not show it: `simctl io … screenshot` does.

### A finger through UIKit

`touch.R`'s `turn left`, `turn right` and `turn upright` turn the device, which stays so for the launches after. `ONYX_GO`'s touches go into gpui and skip UIKit, so they cannot check what UIKit does with a finger: the glass under it, the system's edit menu and loupe, the keyboard's own keys. `scripts/touch.R` starts the app installed in a simulator from a UI test (`scripts/touch/`, an XcodeGen project built once) and gives it XCTest's touches, which go the whole way a finger does:

```
Rscript scripts/touch.R "iPhone 17 Pro" 'wait 2500;double 129,319;wait 800;shot /tmp/a.png;menu;pick Copy' ONYX_HOME=<scratch>/home ONYX_VAULT=<scratch>/vault ONYX_TRACE=<scratch>/trace.log
```

The steps, in points from the screen's top left: `tap x,y`, `double x,y`, `hold x,y[,ms]`, `drag x,y,tx,ty[,held ms]` (down, held, moved and lifted), `holddrag x,y,tx,ty[,held ms]` (held long enough to be a hold first, then moved), `keys <letters>` (each pressed on the system keyboard, `\n` its Return, whatever it is labeled), `wait ms`, `shot <file.png>`, `menu` (prints the system's edit menu's choices) and `pick <choice>` (presses one). The `ONYX_` variables after the steps go to the app. A UI test's app has no console, so `ONYX_TRACE=/path` writes the trace to that file. XCTest waits on each step, so a picture in the middle of a hold or a drag is taken from a recording (`simctl io … recordVideo`) cut into frames.

Look at an iPhone and an iPad both, each in its states: no vault, a vault with no note, a note, the keyboard out and its bar, Reading on, the settings' sections, a menu. A small iPhone on an older system is worth a simulator of its own (an iPhone SE on iOS 18: 375 points wide, a home button, 60 frames).

On a device `ONYX_TRACE='~/tmp/m/trace.log'` writes the trace to that file in the app's own folder (`--log` keeps nothing from a device), and `xcrun devicectl device copy from --domain-type appDataContainer --domain-identifier com.alkalinesoftware.onyx --source tmp/m/trace.log` brings it back; a vault copied to `tmp/m` the same way (`copy to`) and named by `ONYX_VAULT='~/tmp/m/<vault>'` is the person's iCloud's no part. It says what a simulator cannot, the Mac's processor and disk being what a simulator runs on: `stamp <ms> shell render begins` at each frame and `turn ends` when the window's thread is free again, `open note`, `note read`, `tab shown` round a note's opening, `trace after_edit(analyze+renumber)` and `trace after_edit(writing)` for what a key costs (the note read again, and the marks carried and the capital given), `trace slow line` for a line that took over 2 ms to lay out (what it is made of, never its words), `trace bring <n> files not at hand` as a vault is asked of iCloud, `glass flush` and `glass told` round the frame's plates told to the system (the frame is drawn and presented by the first of them), and `trace asks` for what the system's keyboard asked of the editor between two frames. The core's CLI runs in a simulator as a plain process, for what the system answers there: `xcrun simctl spawn <simulator> target/aarch64-apple-ios-sim/debug/onyx-core trash <path>`.

A device's idle CPU, memory and wakeups, which `ps`, `footprint` and `top` do not reach, are Instruments': `xcrun xctrace record --device <id> --template 'Activity Monitor' --all-processes --time-limit 30s --output idle.trace`, then `Rscript scripts/activity.R idle.trace Onyx 10` for the span from 10 seconds on. Start it within a few seconds of the app's launch: later, or with `--attach`, it waited for the device "to boot" and gave up, or found no process by its name. `--launch` is refused, the build not being debuggable. For where the time goes, the Time Profiler template the same way with a build that keeps its symbols (`CARGO_PROFILE_RELEASE_STRIP=none`), its addresses read with `atos -l <load address>`.

## The App Store release

A version goes to the store from the commit the Mac's release is tagged at (`docs/release.md`, Each release), with the same number: the bump, the changelog and the tag are the Mac's. Its build, the store's page and the review are this section's.

### 1. Build it and try it on the device

```
cargo build --release --locked -p onyx-app --target aarch64-apple-ios
scripts/ios-app.sh --device                  # the device joined and unlocked
```

On the device: it opens, a vault in iCloud shows, a note opens and takes typing, and Settings open. Nothing is sent that has not been tried.

### 2. Send the build

```
zsh -ic 'cd <repository> && scripts/release-ios.sh --no-build --upload'
```

Through an interactive shell, the one that reads `ASC_KEY_ID` and `ASC_ISSUER_ID` from `~/.zshrc` (an agent's does not). `release-ios.sh` makes the bundle (`ios-bundle.sh`), signs it with the Apple Distribution certificate, `ios/Onyx.entitlements` and the store's profile, zips it as `dist/Onyx-ios.ipa`, has App Store Connect check it and sends it; `--validate` stops after the check, which keeps nothing there. It ends with `sent dist/Onyx-ios.ipa`. The package is about 100 MB, and the upload goes at the line's speed: 4 minutes on a good line, 22 at 75 KB/s. `altool` prints lines about `SSZipArchive` and `CDUploaderStateInfoResumeFilePath` on the way; they are noise, and the last lines say whether it was sent.

The build's number is the count of commits, and the store takes a number once for a version: a second upload of the same version needs a new commit, or `ONYX_BUILD` set higher. Apple then processes the build, a few minutes to half an hour; it shows under TestFlight when it is done, and Apple's email says so, or says what is wrong (the size, a missing key in `Info.plist`).

### 3. The pictures, when what they show has changed

```
cargo build -p onyx-app --target aarch64-apple-ios-sim
Rscript scripts/store-shots.R
```

`store-shots.R` takes the pictures in two simulators of its own, made the first time (Onyx Shots Phone, an iPhone 17 Pro Max, 1320 by 2868; Onyx Shots Pad, an iPad Pro 13-inch, 2064 by 2752: the two sizes the store asks for, `APP_IPHONE_67` and `APP_IPAD_PRO_3GEN_129`), on the sample vault in `ios/store/vault/`, in English, at 9:41, into `dist/store/`: five of an iPhone (a note, the drawer, dark, writing with the keyboard, Settings) and three of an iPad (a note, the source beside it, Settings). Its taps are places in the window's points, so a change to the sidebar's rows, to the sizes or to the vault's folders moves them: look at every picture before it is sent. They go to the first language, and the other shows the same ones.

### 4. The store's page

```
zsh -ic 'cd <repository> && Rscript scripts/store-ios.R'                 # the version, the build, the words, the pictures
zsh -ic 'cd <repository> && Rscript scripts/store-ios.R --no-pictures'   # the same without sending the pictures again
```

`store-ios.R` writes the version being prepared through the App Store Connect API, and makes one when the last is already out: its number (Cargo.toml's; a version not yet out is renamed, as 0.6.2 became 1.0.0), the newest build of that version Apple has finished with, the copyright line, and for each language under `crates/onyx-app/ios/store/` (`en-US`, `zh-Hans`) the name, the line under it, the description, the keywords, the promotional text, the support page and the privacy page (`PRIVACY.md` on `main`, which has to be there when the reviewer follows the link). From the second version on, each language gets a `release_notes.txt`, the store's What's New, from that version's release notes, brief as they are. It runs again without harm: every call writes what the repository says. It stops if Apple has not finished with a build of the version yet: wait and run it again.

### 5. Send it to review, on the person's word

```
zsh -ic 'cd <repository> && Rscript scripts/store-ios.R --no-pictures --submit'
```

It ends with `sent to review: <version>`, and the page says Waiting for Review. `--withdraw` takes it out of review, as Remove from Review on the page does, so a new build can be chosen for the same version (its build number is the commit count, so it needs a commit of its own): sent again with `--submit`, the review starts over.

### The review

Apple's email says half of apps are reviewed within 24 hours and nine in ten within 48. The page goes from Waiting for Review to In Review, then Pending Developer Release (when the version is released by hand) or Ready for Distribution, and the version is on the store a few hours after that, in every country chosen. Nothing is wanted from the person while it waits. A question or a rejection comes as an email and as a message under App Review on the app's page (the Resolution Center): answer there, or fix what it names, upload a build of a new commit, choose it (`store-ios.R`) and send it again. The email names no reason; the reason is on the App Review page alone, which the API does not read, so the person pastes it.

The first review of 1.0.0 (December 7, 2026) was guideline 2.1, Information Needed: a screen recording made on a physical device on the newest system, starting at the app's launch and showing the usual use, and seven answers (what the app is for and who for, how to reach its features, the outside services, regional differences, regulated or protected material, purchases), given in a reply on the App Review page and kept in the notes for the reviewer. The answers are `review_notes.txt`; the recording is made on the person's iPhone (Control Center's Screen Recording) and goes as the attachment of the version's App Review Information, where the reviewer sees it; the API takes it there even while the version waits for review (`POST /v1/appStoreReviewAttachments`, its parts sent, then `uploaded` with the file's MD5), so a reply sent without it needs no cancelled submission. A new build of the same version may be chosen for it, as build 137 was (the version number changes only once a version is out). A rejected version stays in its submission, Unresolved Issues, and goes back to review only from there, on the store's page: open the submission under App Review, press Edit on the version, Update Review on the version's page, then Resubmit to App Review. The API refuses both ways ("Version is not ready to be submitted yet" when the submission is sent again, and the version is not let into a new one), so `store-ios.R --submit` stops and says so while a submission is held; a submission it once opened that way stayed as an empty draft until it was deleted on the page.

### The size

Apple's limit for a download over a phone's network is 200 MB, counted on the package as it sends it: the executable encrypted, which no longer compresses, and the rest compressed. Anything built into the executable counts whole: with every face built in, the first upload was 227.7 MB processed, and Apple's email said so. So the app carries only the faces a new install uses and fetches the rest from the repository's `fonts` release (`docs/design.md`, the faces; `docs/release.md`, The fonts fetched when asked), and Typst and the export writers, which nothing there uses, are not built for it. The executable is about 110 MB now. Apple's email after an upload says the size when a build is past the limit.

### When something fails

- **`release-ios.sh` or `store-ios.R` says `ASC_KEY_ID` and `ASC_ISSUER_ID` are not set** while they are in `~/.zshrc`: an agent's shell does not read it, only an interactive one does. Run the script through `zsh -ic`, as above.
- **The device refuses the build**: Developer Mode is off (One-time setup, The device), or the device is not in the development profile (a new phone with an old one's name: compare the UDID in the account with `xcrun devicectl list devices`, add it and make the profile again).
- **The build is installed and does not start**: the device is locked. Unlock it and run `ios-app.sh --device` again.
- **The upload is refused for its build number**: that number was taken for the version. Commit, or set `ONYX_BUILD` higher.
- **Apple's email says the build is over 200 MB for a phone's network**: something large went into the executable (The size). Find it with the executable's size before and after, take it out of the iOS build, and send a new build.
- **`store-ios.R --submit` stops on a rejected submission**: a version Apple rejected goes back to review only from its submission on the store's page (The review).
- **`store-ios.R` finds no build**: Apple has not finished with it. Wait for the email, or for it under TestFlight.
- **A crash notice on the Mac after a simulator's run** names Onyx: a simulator's copy stopped by a probe or a crash there, not the Mac's. Its report is in `~/Library/Logs/DiagnosticReports`.
- **Every launch panics at the first word**: a face of the system's was asked for by name, or IBM Plex Sans left the carried faces (Rules).
