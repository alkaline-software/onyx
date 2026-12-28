//! What the panes ask of Onyx (`file_view::Host`): how a note reads and is
//! written down, what a `[[name]]` leads to in its vault, what is done to a
//! file it names; and what of the settings the panes go by.

use super::*;

use std::cell::Cell;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use file_core::notes::{self, Notes, Offer};
use file_view::drafts::Draft;
use file_view::export::Wants;
use file_view::{Asked, Choice, Host};

use crate::ui_state::UiState;


thread_local! {
    /// How the note at hand is laid out, by the window that draws it.
    static PAGE: Cell<Option<file_view::Page>> = const { Cell::new(None) };
    static KEPT: RefCell<Option<file_view::Kept>> = const { RefCell::new(None) };
    static LOOK: RefCell<Option<Look>> = const { RefCell::new(None) };
    static AIDS: RefCell<Option<Aids>> = const { RefCell::new(None) };
    /// Why no app took a file, for the note in front to say.
    static UNOPENED: RefCell<Option<futures::channel::mpsc::UnboundedSender<String>>> = const { RefCell::new(None) };
    /// What the last run left typed and not written.
    static DRAFTS: RefCell<HashMap<PathBuf, Draft>> = RefCell::new(HashMap::new());
}

/// The page a window has for a note's words, for the draw at hand.
pub(super) fn set_page(page: file_view::Page) {
    PAGE.set(Some(page));
}

pub(super) fn draft_of(path: &Path) -> Option<Draft> {
    DRAFTS.with_borrow_mut(|d| d.remove(path))
}

/// The panes made ready, once as the app begins, after the toolkit and the
/// fonts and before a key is bound.
pub(crate) fn install(cx: &mut App) {
    file_view::install(Rc::new(Onyx), cx);
    file_core::together::keep_in(onyx_core::paths::state_dir().join("together"));
    vault::take_turns(vault::Turns {
        alone: |file, does| Onyx.alone(file, does),
        wrote: |file, was, when, now| Onyx.wrote(file, was, when, now),
    });
    file_view::shortcuts::install(file_view::shortcuts::Window { groups: &[file_view::shortcuts::PAGES], taken: &[], context: crate::shell::KEY_CONTEXT });
    DRAFTS.set(file_view::drafts::load());
    let editor = onyx_core::config::Config::load().editor;
    let look = crate::shell::Shell::look_of(&editor, cx);
    settle(&look, &Aids::of(&editor), cx);
    let (tell, mut told) = futures::channel::mpsc::unbounded();
    UNOPENED.set(Some(tell));
    cx.spawn(async move |cx| {
        use futures::StreamExt as _;
        while let Some(why) = told.next().await {
            cx.update(|cx| {
                let front = cx.active_window().map(|w| w.window_id());
                if let Some(note) = all().into_iter().find(|n| stand::window_of(n).is_some_and(|w| Some(w.window_id()) == front)) {
                    note.say(Said::Bad(why), cx);
                }
            });
        }
    })
    .detach();
    // What could not be written as the app ends is kept for the next launch.
    cx.on_app_quit(|cx| {
        for note in all() {
            let _ = note.write(cx);
        }
        file_view::drafts::settle(cx);
        async {}
    })
    .detach();
}

/// What of the settings the panes go by, where it is another.
pub(crate) fn settle(look: &Look, aids: &Aids, cx: &mut App) {
    set_look(look, cx);
    set_aids(aids, cx);
}

pub(super) fn set_look(look: &Look, cx: &mut App) {
    let faces = |l: &Look| (l.text_family.clone(), l.mono_family.clone(), l.cjk_family.clone(), l.text_fallbacks.clone());
    if LOOK.with_borrow(|l| l.as_ref().map(faces)) == Some(faces(look)) {
        return;
    }
    crate::fonts::carry_cjk(&look.cjk_family);
    crate::fonts::cut_mono(&look.mono_family, cx);
    file_view::fonts::set(look.text_family.clone(), look.text_fallbacks.clone().unwrap_or_else(|| FontFallbacks::from_fonts(Vec::new())), cx);
    LOOK.set(Some(look.clone()));
    keep_mono(cx);
    set_panes(cx);
}

/// The panes set code in the theme's mono face: the settings' own.
pub(crate) fn keep_mono(cx: &mut App) {
    if let Some(mono) = LOOK.with_borrow(|l| l.as_ref().map(|l| l.mono_family.clone())) {
        gpui_component::Theme::global_mut(cx).mono_font_family = mono;
    }
}

pub(super) fn set_aids(aids: &Aids, cx: &mut App) {
    if AIDS.with_borrow(|a| a.as_ref() == Some(aids)) {
        return;
    }
    AIDS.set(Some(aids.clone()));
    set_panes(cx);
}

fn set_panes(cx: &mut App) {
    let (Some(look), Some(aids)) = (LOOK.with_borrow(Clone::clone), AIDS.with_borrow(Clone::clone)) else { return };
    file_view::pane::set(file_view::Settings { preview: look.text_px, editor: look.mono_px, whole: (look.text_px, look.mono_px), raw: false, writing: aids.check.then_some(aids.language), formats: Vec::new() }, cx);
}

// -- a vault's notes ------------------------------------------------------------

/// How long a list of a vault's files answers for: a note asks for many names
/// in a row, and what is made, moved or gone says so (`library_changed`).
const LISTED: std::time::Duration = std::time::Duration::from_secs(20);

type Lists = HashMap<PathBuf, (std::time::Instant, Arc<vault::Named>)>;

/// The files of each vault asked about.
static FILES: Mutex<Option<Lists>> = Mutex::new(None);

fn files(root: &Path) -> Arc<vault::Named> {
    let held = |all: &Option<Lists>| all.as_ref().and_then(|all| all.get(root)).filter(|(at, _)| at.elapsed() < LISTED).map(|(_, list)| list.clone());
    if let Some(list) = held(&FILES.lock().unwrap_or_else(|e| e.into_inner())) {
        return list;
    }
    let list = Arc::new(vault::Named::new(root));
    FILES.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_default().insert(root.to_path_buf(), (std::time::Instant::now(), list.clone()));
    list
}

/// Files of a vault were made, moved or thrown away: what the open notes name
/// is looked for again.
pub(crate) fn library_changed(cx: &mut App) {
    *FILES.lock().unwrap_or_else(|e| e.into_inner()) = None;
    file_view::notes_changed(cx);
}

/// The vault a note is in, by the notes that are open.
fn root_of(from: &Path) -> Option<PathBuf> {
    ROOTS.lock().unwrap_or_else(|e| e.into_inner()).iter().filter(|r| from.starts_with(r)).max_by_key(|r| r.as_os_str().len()).cloned()
}

/// The vaults with a note open, for a question asked off the window's thread.
static ROOTS: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

pub(super) fn root_opened(root: Option<&Path>) {
    let mut all = ROOTS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(root) = root.filter(|r| !all.iter().any(|a| a == r)) {
        all.push(root.to_path_buf());
    }
}

struct Vaults;

impl Notes for Vaults {
    fn library(&self) -> bool {
        true
    }

    fn find(&self, from: &Path, name: &str) -> Option<PathBuf> {
        let root = root_of(from);
        let absolute = Path::new(name);
        if absolute.is_absolute() && absolute.is_file() {
            return Some(absolute.to_path_buf());
        }
        match root {
            Some(root) => vault::find_named(&root, from, name, || files(&root)),
            None => vault::find_file(None, from, name),
        }
    }

    fn offers(&self, from: &Path, typed: &str, frame: bool) -> Vec<Offer> {
        let Some(root) = root_of(from) else { return Vec::new() };
        let of = |file: &PathBuf| {
            let called = if vault::is_note(file) { vault::title(file) } else { file.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default() };
            notes::answers(&called, typed)?;
            let folder = file.parent().and_then(|p| p.strip_prefix(&root).ok()).filter(|p| !p.starts_with(vault::OWN)).map(|p| p.to_string_lossy().to_string()).unwrap_or_default();
            Some(Offer { write: called.clone(), name: called, detail: folder, file: Some(file.clone()) })
        };
        let all = files(&root);
        notes::ranked(all.files.iter().filter(|f| *f != from && (frame || vault::is_note(f))).filter_map(of), typed)
    }

    fn keep(&self, from: &Path, ext: &str, bytes: &[u8]) -> Result<PathBuf, String> {
        let root = root_of(from).ok_or("no vault")?;
        vault::add_asset(&root, &crate::pictures::pasted_name(ext), bytes).map_err(|e| e.to_string())
    }

    fn bring(&self, from: &Path, file: &Path) -> Result<PathBuf, String> {
        let root = root_of(from).ok_or("no vault")?;
        vault::copy_asset(&root, file).map_err(|e| e.to_string())
    }

    fn reference(&self, from: &Path, file: &Path) -> Option<String> {
        Some(vault::reference(from, file))
    }

    fn renames(&self, file: &Path) -> bool {
        !vault::is_note(file) && root_of(file).is_some()
    }

    fn at_hand(&self, file: &Path) -> bool {
        vault::at_hand(file)
    }
}

/// How the panes were left. An export sheet never opened here has what
/// Onyx's own, before the studio's, was last left with.
fn kept_before() -> file_view::Kept {
    use onyx_core::config::{Config, PdfConfig};
    let mut ui = UiState::load();
    let folder = ui.export_folder.take();
    let was = Config::load().pdf;
    if ui.files.export.is_none() && (folder.is_some() || was != PdfConfig::default()) {
        let face = if was.face.is_empty() { String::new() } else { crate::fonts::text_family(&was.face, "").to_string() };
        let PdfConfig { paper, landscape, margins, size, name, numbers, contents, attached, .. } = was;
        let text = file_core::export::Options { paper, landscape, margins, size, name, numbers, contents, attached, ..Default::default() };
        ui.files.export = Some(file_view::export::Kept { text: Some(text), face, folder, ..Default::default() });
        ui.clone().save_later();
    }
    ui.files
}

// -- the product ------------------------------------------------------------------

struct Onyx;

/// How a file a note names is found and read, for the note made into another.
#[cfg(target_os = "ios")]
pub(crate) fn links() -> Arc<dyn file_core::export::Links + Send + Sync> {
    Arc::new(file_view::export::Named(Arc::new(Vaults)))
}

/// Said over the note in front, by what has no window at hand.
fn tell(words: String) {
    UNOPENED.with_borrow(|to| {
        if let Some(to) = to {
            let _ = to.unbounded_send(words);
        }
    });
}

impl Host for Onyx {
    fn kept(&self) -> file_view::Kept {
        KEPT.with_borrow_mut(|k| k.get_or_insert_with(kept_before).clone())
    }

    fn keep(&self, kept: file_view::Kept) {
        KEPT.set(Some(kept.clone()));
        let mut ui = UiState::load();
        ui.files = kept;
        ui.save_later();
    }

    /// No list of a file's headings is offered.
    fn navigation(&self) -> file_view::Navigation {
        file_view::Navigation::Apart
    }

    /// The Editing Tools, the find and Export stand in the window's own places.
    fn acts(&self) -> file_view::Acts {
        file_view::Acts::Apart
    }

    fn rows(&self) -> file_view::Rows {
        if file_view::touch::ON { file_view::Rows::Finger } else { file_view::Rows::Tall }
    }

    fn draws_tools(&self) -> bool {
        true
    }

    fn notes(&self) -> Arc<dyn Notes> {
        Arc::new(Vaults)
    }

    fn page(&self) -> file_view::Page {
        let capitals = AIDS.with_borrow(|a| a.as_ref().is_some_and(|a| a.capitals));
        file_view::Page { saves: Some(super::super::SAVE_AFTER), capitals, ..PAGE.get().unwrap_or_default() }
    }

    fn alone(&self, file: &Path, does: &mut dyn FnMut()) {
        // Not to be had in a moment, it is written all the same, as whole as
        // ever: words are not kept from the disk by a program that hangs.
        if !crate::shell::together::here().alone(file, does) {
            does();
        }
    }

    fn began(&self, file: &Path, saved: &str, disk: &str) -> Option<Arc<str>> {
        file_core::together::began(file, saved, disk, &*crate::shell::together::here())
    }

    fn wrote(&self, file: &Path, was: &str, when: Option<std::time::SystemTime>, now: &str) {
        if crate::sys::cloud::keeps_versions(file) {
            file_core::together::wrote(file, was, when, now);
        }
    }

    fn bring(&self, file: &Path) {
        crate::sys::bring(file);
    }

    fn over_words(&self, pane: &Entity<Pane>, _: &mut Window, _: &mut App) -> Option<AnyElement> {
        of_pane(pane)?.kept.borrow_mut().over.take()
    }

    fn export(&self) -> Wants {
        let face = |f: &crate::fonts::Face| (SharedString::from(f.name), SharedString::from(f.family));
        let faces = [crate::fonts::SERIFS, crate::fonts::SANS].map(|of| of.iter().filter(|f| !f.family.is_empty() && crate::fonts::ready(f.key)).map(face).collect());
        Wants { links: Arc::new(file_view::export::Named(self.notes())), linked: true, faces: faces.into() }
    }

    fn asked(&self, what: Asked, cx: &mut App) {
        let (from, said) = match what {
            // The note is made by the window, as it makes one for a name.
            Asked::Make { from, name } => (from, Said::Name(name)),
            Asked::Rename { from, file, name } => (from, Said::Rename(file, name)),
            Asked::Choice { from, file, id } => (from, Said::Choice(id, file)),
            Asked::Joined { file } => (file, Said::Joined),
            Asked::Pressed { file } => (file, Said::Pressed),
            Asked::Written { .. } => return,
        };
        // Of a note open in two windows, the one in front asked.
        let front = cx.active_window().map(|w| w.window_id());
        let shown = all().into_iter().filter(|n| n.path() == from).max_by_key(|n| stand::window_of(n).is_some_and(|w| Some(w.window_id()) == front));
        if let Some(note) = shown {
            note.say(said, cx);
        }
    }

    fn choices(&self, file: &Path) -> Vec<Choice> {
        crate::shell::file_choices(file)
    }

    fn choices_here(&self, _: &Path) -> Vec<Choice> {
        crate::shell::note_choices()
    }

    /// Insert's own menu, last in the system's at a finger's caret, as the
    /// system's Notes has its attachments there.
    fn choices_at_caret(&self) -> Vec<Choice> {
        vec![Choice { id: "insert", icon: "icons/plus.svg", words: crate::i18n::t("Insert…").to_string() }]
    }

    fn covers(&self, key: &'static str, shown: f32) -> Option<AnyElement> {
        crate::glass::cover_by(key, shown)
    }

    fn open_elsewhere(&self, path: &Path) {
        // A script's run opens nothing.
        if std::env::var_os("ONYX_GO").is_some() && cfg!(not(target_os = "ios")) {
            eprintln!("open {}", path.display());
        } else if let Err(why) = crate::sys::open_or_say(&path.to_string_lossy()) {
            tell(why);
        }
    }

    fn unopened(&self, address: &str) {
        tell(crate::i18n::tf("No app on this computer opens {what}", &[("what", &address)]));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::prelude::v1::test;

    /// What a name leads to and what is offered as one is typed, in a vault.
    #[test]
    fn a_name_is_found_in_its_notes_vault() {
        let root = std::env::temp_dir().join(format!("onyx-names-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let root = root.canonicalize().unwrap();
        let put = |name: &str| {
            let path = root.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, "x").unwrap();
            path
        };
        let (home, trip, picture) = (put("Home.md"), put("Trips/Hawaii.md"), put(".onyx/assets/pictures/sea.png"));
        root_opened(Some(&root));
        let vaults = Vaults;
        assert_eq!(vaults.find(&home, "Hawaii"), Some(trip.clone()));
        assert_eq!(vaults.find(&home, "hawaii"), Some(trip.clone()));
        assert_eq!(vaults.find(&home, "sea.png"), Some(picture.clone()));
        assert_eq!(vaults.find(&home, "Nowhere"), None);
        let offered = |typed: &str, frame| vaults.offers(&home, typed, frame).into_iter().map(|o| (o.write, o.detail)).collect::<Vec<_>>();
        assert_eq!(offered("ha", false), [("Hawaii".to_string(), "Trips".to_string())]);
        assert!(offered("sea", false).is_empty());
        assert_eq!(offered("sea", true)[0].0, "sea.png");
        assert!(vaults.renames(&picture) && !vaults.renames(&trip) && !vaults.renames(Path::new("/elsewhere/a.png")));
        std::fs::remove_dir_all(&root).unwrap();
    }
}
