//! A new note, folder or vault while its name is being written: nothing of it
//! is on the disk until the name is kept. Its row stands in the list it was
//! asked for in as if it were there (`with_made`), a note is written in from a
//! file of Onyx's own out of the vault (`aside`), and ↩ or a press in the
//! note's words makes it. Let go, there is nothing to take away: no file, no
//! step to undo, and nothing another device of a shared vault ever heard of.

use super::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Kind {
    Note,
    Folder,
    Vault,
}

/// What is being made.
pub(super) struct Making {
    pub kind: Kind,
    /// Where it will be by the name offered: what its row, its tab and its
    /// field go by meanwhile. Nothing is there.
    pub path: PathBuf,
    /// What stands for it out of the vault: a note's file, a vault's folder.
    aside: Option<PathBuf>,
    /// The name is written in the note's own title, over its words.
    pub titled: bool,
    /// Left with a name it cannot have: the field stays, to be gone back to.
    refused: bool,
    was: Was,
    /// What showed as its name first stood there to be written.
    stood: Option<Stood>,
}

/// What a press beside a name may turn to: with none of it changed the press was
/// to leave the name alone, and all is as it was before.
type Stood = (contents::Tab, Option<PathBuf>, Option<PathBuf>, bool, bool, HashSet<PathBuf>);

/// Where the person was, to be there again.
pub(super) struct Was {
    vault: Option<PathBuf>,
    shown: Option<PathBuf>,
    last_shown: Option<PathBuf>,
    sidebar: bool,
    side: SideView,
    unfolded: HashSet<PathBuf>,
    folder: Option<PathBuf>,
    place: contents::pages::Place,
    keys: Option<FocusHandle>,
}

/// Where what is being made stands meanwhile, out of every vault.
pub(crate) fn aside() -> PathBuf {
    onyx_core::paths::state_dir().join("making")
}

/// What the launch before was making as it ended goes.
pub(super) fn clear() {
    let _ = std::fs::remove_dir_all(aside());
}

/// Whether a vault is only being named.
pub(crate) fn is_aside(root: &Path) -> bool {
    root.starts_with(aside())
}

/// The tree with the entry being made in its place, by its name.
pub(crate) fn with_made(mut tree: vault::Entry, path: &Path, folder: bool) -> vault::Entry {
    fn put(of: &mut vault::Entry, path: &Path, entry: &mut Option<vault::Entry>) {
        if path.parent() == Some(of.path.as_path()) {
            let Some(entry) = entry.take() else { return };
            let at = of.children.iter().position(|c| (c.dir == entry.dir && vault::tree_cmp(&entry.path, &c.path).is_lt()) || (entry.dir && !c.dir)).unwrap_or(of.children.len());
            return of.children.insert(at, entry);
        }
        if let Some(on) = of.children.iter_mut().find(|c| c.dir && path.starts_with(&c.path)) {
            put(on, path, entry);
        }
    }
    let name = if folder { vault::shown_name(path).unwrap_or_default() } else { vault::title(path) };
    put(&mut tree, path, &mut Some(vault::Entry { name, path: path.to_path_buf(), dir: folder, children: Vec::new() }));
    tree
}

impl Shell {
    pub(super) fn was(&self, window: &Window, cx: &App) -> Was {
        Was {
            vault: self.vault_root().map(Path::to_path_buf),
            shown: self.shown.clone(),
            last_shown: self.last_shown.clone(),
            sidebar: self.sidebar_open,
            side: self.side_view,
            unfolded: self.vault.as_ref().map(|v| v.unfolded.clone()).unwrap_or_default(),
            folder: self.home.folder(),
            place: self.home.place(),
            keys: window.focused(cx),
        }
    }

    /// What is being made, by where it will be.
    pub(super) fn is_made(&self, path: &Path) -> bool {
        self.making.as_ref().is_some_and(|m| m.path == path)
    }

    /// The vault's tree as it is read, with what is being made in it.
    pub(super) fn tree_with_made(&self, tree: vault::Entry) -> vault::Entry {
        match self.making.as_ref().filter(|m| m.kind != Kind::Vault) {
            Some(m) => with_made(tree, &m.path, m.kind == Kind::Folder),
            None => tree,
        }
    }

    fn show_made(&mut self, cx: &mut Context<Self>) {
        let Some(tree) = self.vault.as_mut().map(|v| std::mem::replace(&mut v.tree, vault::Entry { name: String::new(), path: PathBuf::new(), dir: true, children: Vec::new() })) else { return };
        let tree = self.tree_with_made(tree);
        if let Some(v) = self.vault.as_mut() {
            v.tree = tree;
        }
        self.home.tree_changed();
        cx.notify();
    }

    /// A note or a folder of this name begun in `dir`, its name to be written at
    /// a place. A note stands on its page meanwhile, where there is room beside
    /// the list or its own title is the place.
    pub(super) fn begin_making(&mut self, dir: &Path, name: &str, folder: bool, at: NameAt, was: Was, window: &mut Window, cx: &mut Context<Self>) {
        let path = if folder { dir.join(name) } else { dir.join(format!("{name}.md")) };
        let titled = at == NameAt::Title;
        let mut making = Making { kind: if folder { Kind::Folder } else { Kind::Note }, path: path.clone(), aside: None, titled, refused: false, was, stood: None };
        let page = !folder && (titled || !self.compact);
        if page {
            let file = aside().join(path.file_name().unwrap_or_default());
            if let Err(e) = onyx_core::paths::write_atomic(&file, b"") {
                return self.say(tf("The note could not be made: {why}", &[("why", &e)]), cx);
            }
            making.aside = Some(file);
        }
        let file = making.aside.clone();
        self.making = Some(making);
        self.show_made(cx);
        if let Some(file) = file {
            let note = Note::open(&file, "", String::new(), self.set_of(), cx);
            let sub = Self::listen(&note, cx);
            let title = self.make_title(&path, window, cx);
            self.tabs.push(Tab::new(path.clone(), note, title, sub));
            self.sort_tabs();
            self.show_tab(&path, window, cx);
            self.write_in_made(&path, cx);
        }
        if folder {
            if let Some(v) = self.vault.as_mut() {
                v.unfolded.insert(path.clone());
            }
        }
        if at == NameAt::Row {
            self.keep_path_in_sight(&path);
        }
        self.write_name(path, at, window, cx);
    }

    /// A vault begun in a container: on its own empty page with its name in the
    /// title, or as a row of the list of the vaults.
    pub(super) fn begin_vault(&mut self, container: &Path, at: NameAt, window: &mut Window, cx: &mut Context<Self>) {
        let name = vault::free_stem(container, t("Notes"), true);
        let mut making = Making { kind: Kind::Vault, path: container.join(&name), aside: None, titled: false, refused: false, was: self.was(window, cx), stood: None };
        if at == NameAt::Sheet {
            let path = making.path.clone();
            self.making = Some(making);
            return self.write_name(path, at, window, cx);
        }
        let root = aside().join(&name);
        if let Err(e) = std::fs::create_dir_all(&root) {
            return self.say(tf("The vault was not made: {why}", &[("why", &e)]), cx);
        }
        making.aside = Some(root.clone());
        self.making = Some(making);
        self.show_vault(root.clone(), window, cx);
        self.write_name(root, at, window, cx);
    }

    /// The name kept, `by_hand` with ↩ or a press in the note's words: it is
    /// made now. False where it cannot be by that name, which is said and stays
    /// in its field.
    pub(super) fn keep_made(&mut self, by_hand: bool, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(m) = &self.making else { return true };
        let typed = if m.titled { self.note_title(&m.path, cx) } else { self.rename_input.read(cx).value().to_string() };
        let typed = one_line(&typed);
        // Left with nothing typed, or its own title empty, it has the name offered.
        let offered = vault::shown_name(&if m.kind == Kind::Note { m.path.with_extension("") } else { m.path.clone() }).unwrap_or_default();
        let name = if typed.is_empty() && (!by_hand || m.titled) { offered } else { typed };
        let (kind, dir) = (m.kind, m.path.parent().map(Path::to_path_buf).unwrap_or_default());
        let made = match kind {
            Kind::Vault => vault::as_name(&name).and_then(|n| if dir.join(n).exists() { Err(std::io::ErrorKind::AlreadyExists.into()) } else { vault::new_vault(&dir, &name) }),
            _ => vault::create(&dir, &name, kind == Kind::Folder),
        };
        let made = match made {
            Ok(made) => made,
            Err(e) => {
                let of = if kind == Kind::Note { m.path.clone() } else { dir };
                if let Some(tab) = self.tabs.iter_mut().find(|t| self.making.as_ref().is_some_and(|m| m.titled && m.path == t.path)) {
                    tab.refused = Some(name.clone());
                }
                if let Some(m) = self.making.as_mut() {
                    m.refused = true;
                }
                self.say(name_refused(&of, &name, &e), cx);
                return false;
            }
        };
        let Some(m) = self.making.take() else { return true };
        self.rename = None;
        match kind {
            Kind::Vault => self.vault_made(made, m, window, cx),
            Kind::Folder => {
                if let Some(v) = self.vault.as_mut() {
                    v.unfolded.remove(&m.path);
                    if self.rename_at == NameAt::Row {
                        v.unfolded.insert(made.clone());
                    }
                }
                self.reread_tree(cx);
                self.save_ui(window);
                if by_hand {
                    self.focus_editor_or_shell(window, cx);
                }
                if self.rename_at == NameAt::Row {
                    self.keep_path_in_sight(&made);
                }
            }
            Kind::Note => self.note_made(made, m, by_hand, window, cx),
        }
        cx.notify();
        true
    }

    fn note_made(&mut self, made: PathBuf, m: Making, by_hand: bool, window: &mut Window, cx: &mut Context<Self>) {
        match m.aside {
            // Its page is the file's from now on, with whatever was written in it.
            Some(aside) => {
                if let Some(ix) = self.tabs.iter().position(|t| t.path == m.path) {
                    let _ = Self::write_tab(&self.tabs[ix], cx);
                }
                if std::fs::rename(&aside, &made).is_err() {
                    let _ = std::fs::copy(&aside, &made);
                    let _ = std::fs::remove_file(&aside);
                }
                let root = self.vault_root().map(Path::to_path_buf);
                if let Some(tab) = self.tabs.iter_mut().find(|t| t.path == m.path) {
                    tab.refused = None;
                    tab.note.moved(made.clone(), root, cx);
                }
                self.follow_moves(&[(m.path, made.clone())], window, cx);
                self.keep_path_in_sight(&made);
            }
            None => {
                self.reread_tree(cx);
                self.keep_path_in_sight(&made);
                if by_hand {
                    self.open_note(made.clone(), window, cx);
                }
            }
        }
        if by_hand {
            self.write_in_made(&made, cx);
            if cfg!(target_os = "ios") {
                self.page_forward(window, cx);
            }
            if let Some(note) = self.shown_file().filter(|n| !n.locked(cx) && n.path() == made) {
                note.focus(window, cx);
            }
        }
    }

    fn vault_made(&mut self, made: PathBuf, m: Making, window: &mut Window, cx: &mut Context<Self>) {
        library::forget_vaults();
        match m.aside {
            Some(aside) => {
                self.show_vault(made, window, cx);
                let _ = std::fs::remove_dir_all(aside);
            }
            None => self.go_to_vault(made, window, cx),
        }
    }

    /// The making let go of: nothing was made, and there is nothing to say.
    /// `back` where the person asked for just that (Esc, the cross): they are
    /// where they were, and else where they have gone meanwhile.
    pub(super) fn drop_made(&mut self, back: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(m) = self.making.take() else { return };
        self.rename = None;
        let was = m.was;
        if m.kind == Kind::Vault {
            if let Some(aside) = m.aside.filter(|a| self.vault_root() == Some(a.as_path())) {
                self.vault_dropped(was, window, cx);
                let _ = std::fs::remove_dir_all(aside);
            }
            return cx.notify();
        }
        let showed = self.shown.as_ref() == Some(&m.path);
        if let Some(ix) = self.tabs.iter().position(|t| t.path == m.path) {
            self.tabs[ix].note.no_changes(cx);
            self.tabs.remove(ix).note.let_go(window, cx);
        }
        self.closed_tabs.retain(|p| *p != m.path);
        if let Some(aside) = m.aside {
            let _ = std::fs::remove_file(aside);
        }
        if showed {
            self.shown = None;
        }
        if let Some(v) = self.vault.as_mut() {
            v.unfolded.remove(&m.path);
            if back {
                v.unfolded = was.unfolded;
            }
        }
        self.choice.marked.retain(|p| *p != m.path);
        self.reread_tree(cx);
        if back {
            self.set_side_view(was.side, window, cx);
        }
        // Not under a hand that has taken to the sidebar meanwhile.
        if back && self.sidebar_open != was.sidebar {
            self.toggle_sidebar(window, cx);
        }
        if showed {
            match was.shown.filter(|p| p.is_file()) {
                Some(shown) => self.open_note(shown, window, cx),
                None => window.focus(&self.focus, cx),
            }
            self.last_shown = was.last_shown;
        }
        if back && self.hand_home() {
            if self.home.folder() != was.folder {
                self.home.go(was.folder);
            }
            self.home.stand_at(&was.place);
        }
        if back {
            match was.keys.filter(|_| cfg!(not(target_os = "ios"))) {
                Some(keys) => window.focus(&keys, cx),
                None => self.focus_editor_or_shell(window, cx),
            }
        }
        self.save_ui(window);
        cx.notify();
    }

    fn vault_dropped(&mut self, was: Was, window: &mut Window, cx: &mut Context<Self>) {
        match was.vault.filter(|r| r.is_dir()) {
            Some(root) => {
                self.switch_vault(root, window, cx);
                match was.shown.filter(|p| p.is_file()) {
                    Some(shown) => self.open_note(shown, window, cx),
                    None => self.show_home(window, cx),
                }
                if self.sidebar_open != was.sidebar && !self.compact {
                    self.toggle_sidebar(window, cx);
                }
            }
            None => self.close_vault(window, cx),
        }
    }

    /// The field left for somewhere else: a finger's going is not to have it
    /// made, and on a computer it is kept by the name in it, as the Finder keeps
    /// a new folder. False where that name cannot be.
    pub(super) fn leave_made(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if cfg!(target_os = "ios") {
            let left = self.stood();
            let back = self.making.as_ref().is_some_and(|m| m.stood.as_ref() == Some(&left));
            self.drop_made(back, window, cx);
            return true;
        }
        self.keep_made(false, window, cx)
    }

    /// Another vault is on its way in: a note or a folder is as if its field were
    /// left, and a vault being named is made without being gone to, or not at all.
    pub(super) fn leave_making(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.making.as_ref().is_none_or(|m| m.kind != Kind::Vault) {
            self.leave_made(window, cx);
            return self.making = None;
        }
        let Some(m) = self.making.take() else { return };
        if let (true, Some(dir)) = (cfg!(not(target_os = "ios")), m.path.parent()) {
            let name = one_line(&self.rename_input.read(cx).value());
            let _ = vault::new_vault(dir, if name.is_empty() { t("Notes") } else { &name }).or_else(|_| vault::new_vault(dir, &library::vault_name(&m.path)));
            library::forget_vaults();
        }
        if let Some(aside) = m.aside {
            let _ = std::fs::remove_dir_all(aside);
        }
    }

    fn stood(&self) -> Stood {
        let unfolded = self.vault.as_ref().map(|v| v.unfolded.clone()).unwrap_or_default();
        (self.home.tab(), self.home.folder(), self.shown.clone(), self.sidebar_open, self.search_open || self.settings_in || self.side_view != SideView::Notes, unfolded)
    }

    /// Asked as each frame is built: whether the keyboard has left its name, or
    /// another note, page or card has come where it stood.
    pub(super) fn made_left(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.making.as_ref().is_some_and(|m| m.stood.is_none()) {
            let stood = self.stood();
            self.making.iter_mut().for_each(|m| m.stood = Some(stood.clone()));
        }
        let Some(m) = &self.making else { return };
        let field = match m.titled {
            // On into its words.
            true if self.shown_file().is_some_and(|n| n.focused(window, cx)) => {
                self.keep_made(true, window, cx);
                return;
            }
            true => self.tabs.iter().find(|t| t.path == m.path).map(|t| t.title.read(cx).focus_handle(cx)),
            false => Some(self.rename_input.read(cx).focus_handle(cx)),
        };
        let written = field.is_some_and(|f| f.is_focused(window));
        if m.refused {
            if written {
                self.making.iter_mut().for_each(|m| m.refused = false);
            }
            return;
        }
        let row = !m.titled && self.rename_at == NameAt::Row;
        let gone = !written
            || self.search_open
            || self.settings_in
            || (m.titled && (self.shown.as_ref() != Some(&m.path) || (self.compact && self.sidebar_open)))
            || (row && (self.side_view != SideView::Notes || !self.sidebar_open))
            || (!m.titled && self.rename_at == NameAt::Page && (!self.hand_home() || (self.compact && self.sidebar_open)))
            || (self.rename_at == NameAt::Sheet && m.kind == Kind::Vault && !self.hand.sheet_open);
        if gone {
            self.leave_made(window, cx);
        }
    }

    /// Laid in the field of a name, for a press beside it to be known.
    pub(super) fn names_at(&self) -> impl IntoElement {
        let at = self.name_at.clone();
        canvas(move |b, _, _| at.set(b), |_, _, _, _| ()).absolute().inset_0()
    }

    /// A press at `at` while a name is written: beside it the keyboard goes, but
    /// where what was pressed has taken it.
    pub(super) fn name_left(&mut self, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        if !self.naming() || self.menus.open.is_some() || self.name_at.get().contains(&at) {
            return;
        }
        let was = window.focused(cx);
        cx.defer_in(window, move |this, window, cx| {
            if this.naming() && window.focused(cx) == was {
                window.focus(&this.focus, cx);
                cx.notify();
            }
        });
    }

    /// The vault being made in a container's list.
    pub(super) fn made_vault_in(&self, container: &Path) -> Option<PathBuf> {
        self.making.as_ref().filter(|m| m.kind == Kind::Vault && m.aside.is_none() && m.path.parent() == Some(container)).map(|m| m.path.clone())
    }

    /// Whether the title being written in is of what is being made.
    pub(super) fn makes_titled(&self, field: &Entity<TextareaState>) -> bool {
        self.making.as_ref().is_some_and(|m| m.titled && self.tabs.iter().any(|t| t.path == m.path && t.title == *field))
    }

    fn note_title(&self, path: &Path, cx: &App) -> String {
        self.tabs.iter().find(|t| t.path == path).map(|t| t.title.read(cx).value().to_string()).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::with_made;
    use core::prelude::v1::test;
    use onyx_core::vault::Entry;
    use std::path::Path;

    #[test]
    fn what_is_being_made_stands_in_its_place() {
        let of = |path: &str, dir, children| Entry { name: String::new(), path: path.into(), dir, children };
        let tree = || of("/v", true, vec![of("/v/A", true, vec![of("/v/A/z.md", false, vec![])]), of("/v/Z", true, vec![]), of("/v/a.md", false, vec![]), of("/v/z.md", false, vec![])]);
        let names = |tree: &Entry| tree.children.iter().map(|c| c.path.to_string_lossy().to_string()).collect::<Vec<_>>();
        assert_eq!(names(&with_made(tree(), Path::new("/v/Untitled.md"), false)), ["/v/A", "/v/Z", "/v/a.md", "/v/Untitled.md", "/v/z.md"]);
        assert_eq!(names(&with_made(tree(), Path::new("/v/New folder"), true)), ["/v/A", "/v/New folder", "/v/Z", "/v/a.md", "/v/z.md"]);
        assert_eq!(names(&with_made(tree(), Path::new("/v/A/Untitled.md"), false).children[0]), ["/v/A/Untitled.md", "/v/A/z.md"]);
        // In a folder that is not there it stands nowhere.
        assert_eq!(with_made(tree(), Path::new("/v/Gone/Untitled.md"), false), tree());
    }
}
