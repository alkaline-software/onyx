//! What an iPhone and an iPad have in the place of Export: Share, which
//! sets the note as the PDF a Mac's Export makes and hands it to the
//! system's share sheet, where it is sent, saved or printed. The sheet
//! itself is not offered (`docs/ios.md`): the window is written for it
//! (`shell.rs`), and the rest of this stands in its place, so the window's
//! code is one on every system. Its menu entries are left out
//! (`menu::NOT_HERE`).

use std::path::PathBuf;
use std::time::Duration;

use gpui::{AppContext as _, Context, Window};
use file_core::export::{self, Options, Text};
use onyx_core::vault;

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
        let options = Options { paper: export::paper_of_locale(&sys_locale::get_locale().unwrap_or_default()).into(), ..Default::default() };
        let title = vault::title(&path);
        let links = crate::note::links();
        let held = self.text_of_tab(&path, cx);
        let made = cx.background_spawn(async move {
            let text = match held {
                Some(text) => text,
                None => vault::read(&path).map_err(|e| e.to_string())?,
            };
            let of = Text { text: &text, title: &title, path: &path, links: &*links, quarto: false, math: file_core::math::Dialect::Tex };
            let laid = export::set::lay_out(&of, &look, &options, &options.paper);
            let bytes = laid.map(|laid| laid.bytes().clone());
            // What Typst keeps is for a sheet's next layout, and there is none.
            export::forget();
            let file = shared_dir().map_err(|e| e.to_string())?.join(format!("{}.pdf", title.replace(['/', ':'], "-")));
            std::fs::write(&file, &*bytes?).map_err(|e| e.to_string())?;
            Ok::<PathBuf, String>(file)
        });
        self.sharing += 1;
        let turn = self.sharing;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(QUIET).await;
            let _ = this.update(cx, |s, cx| {
                if s.sharing == turn {
                    s.say_quietly(t("Making the PDF…").to_string(), "files/light/pdf.svg", cx);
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

    pub(crate) fn print_note(&mut self, _: PathBuf, _: &mut Window, _: &mut Context<Self>) {}
}
