//! The file browser: the panel that asks for a folder, for files and for a
//! place to save, the studio's own (`crates/file-browser`, one source for
//! every product), with what is Onyx's of it: what it asks for (the
//! container, From Obsidian's two folders, the person's picture, a file for
//! a note, a file for Emaki's message, an export's place), the folders used
//! last, and what a file moved there means to the notes open. The person
//! may have the system's in its place (Settings, General). An iPhone and an
//! iPad ask in the system's own, where an app reaches no folder but
//! through it.

use std::future::Future;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};

use file_browser::{Ask, Host, Kept, Pictures, Want};
use gpui::*;
use onyx_core::{paths, vault};

use crate::i18n::t;
use crate::ui_state::UiState;
use crate::{pictures, sys};

/// `file_browser` in the settings, for the system's.
pub(crate) const SYSTEM: &str = "system";

/// How many folders are listed as used last.
const RECENT_MOST: usize = 6;

/// Which of the two it is: asked while the window itself is at work, so it
/// is not read out of it.
static IS_SYSTEM: AtomicBool = AtomicBool::new(false);

pub(crate) fn take(kind: &str) {
    IS_SYSTEM.store(kind == SYSTEM, Ordering::Relaxed);
}

pub(crate) fn install(cx: &mut App) {
    file_browser::install(Rc::new(Onyx), cx);
    cx.bind_keys(file_browser::key_bindings());
}

struct Onyx;

impl Host for Onyx {
    fn app(&self) -> &'static str {
        "Onyx"
    }

    fn language(&self) -> &'static str {
        crate::i18n::lang()
    }

    fn hold(&self) -> PathBuf {
        paths::state_dir().join("held-panel")
    }

    /// A probe's copy says what would go to the trash, and leaves it.
    fn trash(&self, path: &Path) -> Result<(), String> {
        if std::env::var_os("ONYX_GO").is_some() {
            eprintln!("trash {}", path.display());
            return Ok(());
        }
        vault::trash(path)
    }

    fn trashes(&self) -> bool {
        std::env::var_os("ONYX_GO").is_none()
    }

    fn reveal(&self, path: &Path) {
        sys::reveal(path);
    }

    fn kept(&self) -> Kept {
        UiState::load().browser()
    }

    fn keep(&self, kept: Kept, _: &mut App) {
        let mut ui = UiState::load();
        ui.browser = Some(kept);
        ui.save_later();
    }

    fn system(&self, _: &App) -> bool {
        IS_SYSTEM.load(Ordering::Relaxed)
    }

    /// The folders it was last used in, then the vaults shown last.
    fn recent(&self, _: Option<&str>, _: &App) -> Vec<String> {
        let ui = UiState::load();
        let mut out: Vec<String> = Vec::new();
        for dir in ui.panel_recent.iter().chain(&ui.recent_vaults).filter(|d| d.is_dir()).map(|d| d.to_string_lossy().to_string()) {
            if out.len() < RECENT_MOST && !out.contains(&dir) {
                out.push(dir);
            }
        }
        out
    }

    fn pictures(&self, cx: &mut App) -> Option<Rc<dyn Pictures>> {
        Some(Rc::new(Drawn(pictures::Kept::new(cx))))
    }

    /// A note open in the main window follows a file moved here.
    fn moved(&self, from: &Path, to: Option<&Path>, cx: &mut App) {
        let Some(to) = to else { return };
        // The links to it follow, in a vault.
        crate::shell::links::went(from, to, cx);
        if let Some(shell) = cx.try_global::<crate::MainShell>().and_then(|m| m.0.upgrade()) {
            shell.update(cx, |s, cx| s.moved_elsewhere(&[(from.to_path_buf(), to.to_path_buf())], cx));
        }
    }

    fn root(&self, panel: Stateful<Div>) -> Stateful<Div> {
        panel.on_action(|_: &crate::CloseWindow, window, _| window.remove_window()).on_action(|_: &crate::shell::CloseTab, window, _| window.remove_window())
    }

    fn comes_forward(&self) -> bool {
        !sys::behind()
    }

    fn opened(&self, window: &mut Window) {
        if std::env::var_os("ONYX_GO").is_some() {
            sys::keep_on_top(window);
        }
    }
}

struct Drawn(Entity<pictures::Kept>);

impl Pictures for Drawn {
    fn draws(&self, name: &str) -> bool {
        vault::is_picture(Path::new(name))
    }

    fn source(&self, from: ImageSource, most: u32) -> ImageSource {
        pictures::through(&self.0, from, most)
    }

    fn is_empty(&self, cx: &App) -> bool {
        self.0.read(cx).is_empty()
    }
}

/// What will be chosen: nothing where the person let it be. The folder it
/// was chosen in is one used last.
fn asked(ask: Ask, cx: &mut App) -> impl Future<Output = Vec<PathBuf>> + use<> {
    let folder = ask.want == Want::Folder;
    let answer = file_browser::ask(ask, cx);
    async move {
        let chosen = answer.await.ok().flatten().map(|c| c.files()).unwrap_or_default();
        if let Some(used) = chosen.first().and_then(|p| if folder { Some(p.as_path()) } else { p.parent() }) {
            let mut ui = UiState::load();
            ui.panel_recent.retain(|p| p != used);
            ui.panel_recent.insert(0, used.to_path_buf());
            ui.panel_recent.truncate(RECENT_MOST);
            ui.save_later();
        }
        chosen
    }
}

async fn one(asked: impl Future<Output = Vec<PathBuf>>) -> Option<PathBuf> {
    asked.await.into_iter().next()
}

/// The container: a folder there already, `now` chosen, or one made with
/// New Folder, which offers the name Onyx.
pub(crate) fn container(now: Option<PathBuf>, cx: &mut App) -> impl Future<Output = Option<PathBuf>> + use<> {
    one(asked(Ask::new("container", Want::Folder, t("Choose Container…").trim_end_matches('…').to_string(), "icons/folder-open.svg", t("Choose")).start(Some(paths::documents())).choose(now).fresh("Onyx"), cx))
}

/// One of From Obsidian's two folders, `key` which.
pub(crate) fn obsidian(key: &'static str, now: Option<PathBuf>, cx: &mut App) -> impl Future<Output = Option<PathBuf>> + use<> {
    one(asked(Ask::new(key, Want::Folder, t("From Obsidian"), "icons/folder-open.svg", t("Choose")).choose(now).fresh("Onyx"), cx))
}

/// The person's picture.
pub(crate) fn picture(cx: &mut App) -> impl Future<Output = Option<PathBuf>> + use<> {
    one(asked(Ask::new("picture", Want::Files { many: false }, t("Picture"), "icons/photo.svg", t("Choose")).takes(|name| vault::is_picture(Path::new(name))), cx))
}

/// Files for the note, at its caret.
pub(crate) fn insert(cx: &mut App) -> impl Future<Output = Vec<PathBuf>> + use<> {
    asked(Ask::new("insert", Want::Files { many: true }, t("Insert"), "icons/plus.svg", t("Insert")), cx)
}

/// Files for the message in Emaki's panel.
pub(crate) fn attach(cx: &mut App) -> impl Future<Output = Vec<PathBuf>> + use<> {
    asked(Ask::new("attach", Want::Files { many: true }, t("Attach"), "icons/plus.svg", t("Attach")), cx)
}

/// The browser's window, while it is open.
pub(crate) fn window(cx: &App) -> Option<AnyWindowHandle> {
    file_browser::browser(cx)?.read(cx).window()
}

/// For a probe: `go=<folder>` in the browser.
pub(crate) fn go(folder: &str, cx: &mut App) {
    if let Some(b) = file_browser::browser(cx) {
        b.update(cx, |b, cx| b.probe(&format!("panelgo:{folder}"), cx));
    }
}
