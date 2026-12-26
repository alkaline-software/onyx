//! The pictures the window draws, from four places in turn.
//!
//! `Icon::new(IconName::…)` and `Icon::default().path(…)` resolve through
//! the app's `AssetSource`, and this one asks:
//!
//! - what Onyx carries itself, in `assets/`: `icon/`, the app's own icon at
//!   each size `scripts/make-icon.sh` writes, and `icons/`, what it alone
//!   draws: the vault's page's garden (`home/`), From Obsidian's folders and
//!   arrow (`convert/`), the menu bar item's picture, the app icon in one ink,
//!   filled while its note is open (`menubar-note.svg`,
//!   `menubar-note-open.svg`, `sys/status_item.rs`), and two marks that are
//!   others': Obsidian's crystal and Emaki's scroll;
//! - `folder-icons/`, what a folder may be given (`folder_look.rs`);
//! - what the studio's panes alone draw (`file_view::load`);
//! - the studio's icons (`icons`), the same in every product;
//! - the toolkit's own set.
//!
//! The folders are built in whole, so a file put there is served: no list
//! to keep beside them.

use std::borrow::Cow;

use gpui::{AssetSource, Result, SharedString};

#[derive(rust_embed::RustEmbed)]
#[folder = "assets"]
#[include = "icons/**"]
#[include = "icon/*.png"]
pub struct Own;

pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if path.starts_with("folder-icons/") {
            return Ok(crate::folder_look::svg(path).map(Cow::Owned));
        }
        // What the studio's panes alone draw.
        #[cfg(not(target_os = "ios"))]
        let theirs = file_view::load(path);
        #[cfg(target_os = "ios")]
        let theirs = None;
        if let Some(own) = Own::get(path).map(|f| f.data).or(theirs).or_else(|| icons::load(path)) {
            return Ok(Some(own));
        }
        gpui_component_assets::Assets.load(path)
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut v = gpui_component_assets::Assets.list(path)?;
        v.extend(icons::list(path));
        v.extend(Own::iter().filter(|p| p.starts_with(path)).map(|p| SharedString::from(p.into_owned())));
        Ok(v)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SRC: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/src");

    /// Every icon the window names by path is carried: one that is not
    /// draws nothing, and nothing says so.
    #[test]
    fn every_named_icon_is_carried() {
        let missing = icons::missing(SRC, |path| Assets.load(path).ok().flatten().is_some());
        assert!(missing.is_empty(), "carried by nothing: {missing:?}");
    }

    /// A button's icon moves under the pointer and a segment's as it is
    /// chosen: all of them, or the one that does not reads as broken.
    /// Obsidian's mark is its own and stands still.
    #[test]
    fn no_icon_stands_still_among_the_moving() {
        let still: Vec<_> = icons::moving::unmoved(SRC, &["choice_pill", "small_pill", "disc_pill", "lively"], &["segmented"]).into_iter().filter(|icon| icon != "icons/crystal.svg").collect();
        assert!(still.is_empty(), "nothing to play: {still:?}; name them in the icons' draw/motion.txt, and a segment's in on.txt too");
    }

    /// One thing has one icon, in every menu and every row. The names listed
    /// say two things.
    #[test]
    fn a_name_has_one_icon() {
        const SAID_OF_TWO: &[&str] = &["choose", "english", "open", "system"];
        let apart: Vec<_> = icons::told_apart(SRC).into_iter().filter(|(name, _)| !SAID_OF_TWO.contains(&name.as_str())).collect();
        assert!(apart.is_empty(), "{apart:#?}");
    }

    /// A cursor is named for what a press does (`cursors::Cursor`).
    #[test]
    fn no_cursor_is_named_by_its_shape() {
        let found = cursors::by_shape(SRC);
        assert!(found.is_empty(), "name what a press there does: {found:#?}");
    }

    /// What the toolkit draws by itself is of the studio's set too.
    #[test]
    fn the_toolkits_icons_are_the_studios() {
        let theirs: Vec<_> = gpui_component_assets::Assets.list("icons/").unwrap().into_iter().filter(|p| p.ends_with(".svg") && icons::load(p).is_none()).collect();
        assert!(theirs.is_empty(), "the toolkit's own: {theirs:?}");
    }

    #[test]
    fn the_app_icon_is_carried() {
        for size in ["icon/icon-128.png", "icon/icon-512.png"] {
            assert!(Own::get(size).is_some(), "{size}: run scripts/make-icon.sh");
        }
    }
}
