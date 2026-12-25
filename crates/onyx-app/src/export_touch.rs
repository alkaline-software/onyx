//! What an iPhone and an iPad have in the place of Export: Share, which
//! sets the note as the PDF a Mac's Export makes and hands it to the
//! system's share sheet, where it is sent, saved or printed. The sheet
//! itself is not offered (`docs/ios.md`): the window is written for it
//! (`shell.rs`), and the rest of this stands in its place, so the window's
//! code is one on every system. Its menu entries are left out
//! (`menu::NOT_HERE`).

use std::path::{Path, PathBuf};
use std::time::Duration;

use gpui::{actions, AnyElement, AppContext as _, Context, Window};
use onyx_core::{pdf, vault};

use crate::i18n::{t, tf};
use crate::shell::Shell;

/// How long a PDF may take before a line says it is being made.
const QUIET: Duration = Duration::from_millis(500);

/// Where what is shared is written: emptied of what was shared before,
/// as an app a file was handed to may read it long after the sheet goes.
fn shared_dir() -> std::io::Result<PathBuf> {
    let dir = std::env::temp_dir().join("onyx-share");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

actions!(onyx_export, [ExportNow, PagePrev, PageNext]);

/// The sheet, which is never open.
pub(crate) enum ExportSheet {}

impl ExportSheet {
    pub(crate) fn path(&self) -> &Path {
        match *self {}
    }
}

impl Shell {
    /// A file handed to the system's share sheet: a note as a PDF, its
    /// changes and all, set as Export sets it by default on the region's
    /// paper, off the window's thread; any other file as it is.
    pub(crate) fn share(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let from = self.share_from(window);
        if !vault::is_note(&path) {
            crate::sys::share(&path, from);
            return;
        }
        let look = crate::fonts::pdf_look(&self.cfg);
        let options = onyx_core::config::PdfConfig::default();
        let paper = pdf::paper_of_locale(&sys_locale::get_locale().unwrap_or_default()).to_string();
        let title = vault::title(&path);
        let root = self.vault_root().map(Path::to_path_buf);
        let held = self.text_of_tab(&path, cx);
        let made = cx.background_spawn(async move {
            let text = match held {
                Some(text) => text,
                None => vault::read(&path).map_err(|e| e.to_string())?,
            };
            let laid = pdf::lay_out(&pdf::Note { text: &text, title: &title, path: &path, vault: root.as_deref() }, &look, &options, &paper);
            let bytes = laid.and_then(|laid| laid.pdf());
            // What Typst keeps is for a sheet's next layout, and there is none.
            pdf::forget();
            let file = shared_dir().map_err(|e| e.to_string())?.join(format!("{}.pdf", title.replace(['/', ':'], "-")));
            std::fs::write(&file, bytes?).map_err(|e| e.to_string())?;
            Ok::<PathBuf, String>(file)
        });
        self.sharing += 1;
        let turn = self.sharing;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(QUIET).await;
            let _ = this.update(cx, |s, cx| {
                if s.sharing == turn {
                    s.say_quietly(t("Making the PDF…").to_string(), "icons/file-type-pdf.svg", cx);
                }
            });
        })
        .detach();
        cx.spawn(async move |this, cx| {
            let made = made.await;
            let _ = this.update(cx, |s, cx| {
                // Another asked for since has the folder.
                if s.sharing != turn {
                    return;
                }
                s.sharing += 1;
                s.hush(cx);
                match made {
                    Ok(file) => crate::sys::share(&file, from),
                    Err(e) => s.say(tf("The note could not be shared: {why}", &[("why", &e)]), cx),
                }
            });
        })
        .detach();
    }

    pub(crate) fn open_export(&mut self, _: PathBuf, _: &mut Window, _: &mut Context<Self>) {}

    pub(crate) fn close_export(&mut self, _: &mut Window, _: &mut Context<Self>) {}

    pub(crate) fn print_note(&mut self, _: PathBuf, _: &mut Window, _: &mut Context<Self>) {}

    pub(crate) fn pick_export(&mut self, _: &'static str, _: &str, _: &mut Window, _: &mut Context<Self>) {}

    pub(crate) fn render_export(&mut self, _: &mut Window, _: &mut Context<Self>) -> Option<AnyElement> {
        None
    }

    pub(crate) fn probe_export(&mut self, _: &str, _: &mut Context<Self>) {}

    pub(crate) fn go_export_page(&mut self, _: usize, _: &mut Context<Self>) {}

    pub(crate) fn export_to(&mut self, _: &Path, _: &mut Window, _: &mut Context<Self>) {}
}
