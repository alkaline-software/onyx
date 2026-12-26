//! A file of the vault's that is no note, open: read off the window's
//! thread, then shown as its kind is, its words in the editor with nothing
//! to type in, a picture or a PDF in the frame a note shows it in, a video or
//! a sound in the system's player, or why nothing is.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::prelude::FluentBuilder as _;
use gpui::*;
use gpui_component::{v_flex, ActiveTheme as _};
use onyx_core::preview;

use super::{Note, Set};
use crate::editor::{EditorEvent, Seen, Viewing};
use crate::embed::{Embed, TabAsk};
use crate::i18n::t;

/// The room a file keeps from the page's edges.
const PAD: f32 = 24.;
/// How long a player waits for the page to have faded in: the system's view
/// is drawn over the window's drawing, whole at once.
const PLAYER_WAIT: Duration = Duration::from_millis(200);

/// What an open file holds beside its words.
pub(super) struct File {
    body: Rc<RefCell<Body>>,
    /// When it was opened: a player waits for the page's fade.
    opened: Instant,
}

/// What it is shown as, for as long as it is held.
pub(super) struct Shown(Rc<RefCell<Body>>);

enum Body {
    /// Still being read off the window's thread.
    Reading,
    /// Read as markdown, in the editor.
    Words,
    /// A picture or a PDF, in the frame a note shows it in, with its bar over
    /// it (`Embed::for_tab`).
    Frame(Entity<Embed>),
    /// A video or a sound in the system's player.
    Play(crate::media::Player),
    /// What is not drawn here, and why, in the window's words.
    Not(String),
}

impl File {
    pub fn body(&self) -> Shown {
        Shown(self.body.clone())
    }

    /// Renamed or moved: its frame follows.
    pub fn moved(&self, to: PathBuf, cx: &mut App) {
        if let Body::Frame(frame) = &*self.body.borrow() {
            frame.update(cx, |m, cx| m.moved_to(to, cx));
        }
    }
}

impl Shown {
    /// The pages' pixels and the player let go of, the keyboard back with the
    /// window.
    pub fn let_go(&self, window: &mut Window, cx: &mut App) {
        match std::mem::replace(&mut *self.0.borrow_mut(), Body::Reading) {
            Body::Frame(frame) => frame.update(cx, |m, cx| m.let_go(window, cx)),
            Body::Play(player) => {
                drop(player);
                crate::sys::keys_to_window(window);
            }
            _ => {}
        }
    }
}

impl Note {
    /// Any other file of the vault, to be looked at. It is read off the
    /// window's thread and drawn as it comes, and `ground` is what a player
    /// stands on.
    pub fn open_file(path: &Path, set: Set, ground: Hsla, window: &mut Window, cx: &mut App) -> Self {
        let look = set.look.clone();
        let note = Self::made(path, Set { reading: true, ..set }, cx);
        note.kept.borrow_mut().file = Some(File { body: Rc::new(RefCell::new(Body::Reading)), opened: Instant::now() });
        let path = path.to_path_buf();
        let read = cx.background_spawn(async move {
            let read = preview::read(&path);
            let size = matches!(read, preview::Preview::Picture).then(|| crate::sys::picture_size(&path)).flatten();
            let sizes = if matches!(read, preview::Preview::Pdf { .. }) { preview::pdf_sizes(&path).unwrap_or_default() } else { Vec::new() };
            (read, size, sizes)
        });
        let weak = note.downgrade();
        window
            .spawn(cx, async move |cx| {
                let (read, size, sizes) = read.await;
                let _ = cx.update(|window, cx| {
                    let Some(note) = weak.upgrade() else { return };
                    let body = match read {
                        preview::Preview::Markdown { text, cut } => {
                            let text = if cut { format!("{text}\n\n*{}*\n", t("Only the start of the file is shown.")) } else { text };
                            note.editor.update(cx, |e, cx| e.set_text(&text, cx));
                            Body::Words
                        }
                        preview::Preview::Picture => note.frame(None, size, look, cx),
                        preview::Preview::Pdf { .. } if !sizes.is_empty() => note.frame(Some(sizes), None, look, cx),
                        preview::Preview::Pdf { .. } => Body::Not(t(preview::REASONS[6]).to_string()),
                        preview::Preview::Media { video } => {
                            let ground = Rgba::from(ground);
                            let hex = format!("{:02x}{:02x}{:02x}", (ground.r * 255.).round() as u8, (ground.g * 255.).round() as u8, (ground.b * 255.).round() as u8);
                            match crate::media::Player::open(window, &note.path(), video, &hex) {
                                Some(player) => {
                                    // Shown once the page has faded in.
                                    let editor = note.editor.downgrade();
                                    cx.spawn(async move |cx| {
                                        cx.background_executor().timer(PLAYER_WAIT).await;
                                        let _ = editor.update(cx, |_, cx| cx.emit(EditorEvent::Found));
                                    })
                                    .detach();
                                    Body::Play(player)
                                }
                                None => Body::Not(t("Video and sound play in their own app.").to_string()),
                            }
                        }
                        preview::Preview::None(why) => Body::Not(t(&why).to_string()),
                    };
                    if let Some(file) = &note.kept.borrow().file {
                        *file.body.borrow_mut() = body;
                    }
                    note.editor.update(cx, |_, cx| cx.emit(EditorEvent::Found));
                });
            })
            .detach();
        note
    }

    /// The frame a picture or a PDF stands in, made over the editor and what
    /// it keeps of its pictures (a PDF's page sizes put there first, as a
    /// note's layout puts them). What it asks, the note says.
    fn frame(&self, pdf: Option<Vec<(f32, f32)>>, picture: Option<(u32, u32)>, look: super::Look, cx: &mut App) -> Body {
        let path = self.path();
        let store = self.editor.read(cx).store();
        if let Some(sizes) = pdf {
            store.borrow_mut().pdfs.insert(path.clone(), crate::layout::PdfFile { sizes, ..Default::default() });
        }
        let editor = self.editor.downgrade();
        let frame = cx.new(|cx| Embed::for_tab(path, picture, editor.clone(), store, look, cx));
        cx.subscribe(&frame, move |frame, ev: &TabAsk, cx| {
            let said = match ev {
                TabAsk::Menu(at) => EditorEvent::FileMenu(*at),
                TabAsk::View(from) => {
                    let (path, size) = (frame.read(cx).path().to_path_buf(), frame.read(cx).picture_size().unwrap_or((1, 1)));
                    EditorEvent::View(Viewing { pictures: vec![Seen { path, size, drawn: None }], at: 0, from: *from })
                }
            };
            let _ = editor.update(cx, |_, cx| cx.emit(said));
        })
        .detach();
        Body::Frame(frame)
    }

    /// Whether what shows is words, as a note's page has them: a note, or a
    /// file read as markdown.
    pub fn reads_as_words(&self) -> bool {
        self.kept.borrow().file.as_ref().is_none_or(|f| matches!(&*f.body.borrow(), Body::Words))
    }

    /// The page of a file that is not words. `outside` opens it with the
    /// system's app, where nothing of it is drawn here.
    pub fn file_page(&self, outside: impl Fn(&mut Window, &mut App) + 'static, cx: &App) -> AnyElement {
        let kept = self.kept.borrow();
        let Some(file) = &kept.file else { return div().into_any_element() };
        let theme = cx.theme();
        let body = match &*file.body.borrow() {
            Body::Reading | Body::Words => div().into_any_element(),
            Body::Frame(frame) => div().size_full().p(px(PAD)).child(frame.clone()).into_any_element(),
            // The system's view is put over this room as it is laid out, so
            // it moves in the frame the page does.
            Body::Play(player) => {
                let place = player.placer();
                div().size_full().p(px(PAD)).child(canvas(move |bounds, _, _| place(bounds), |_, _, _, _| {}).size_full()).into_any_element()
            }
            Body::Not(why) => {
                let name = kept.path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                v_flex()
                    .size_full()
                    .items_center()
                    .justify_center()
                    .gap(px(14.))
                    .child(crate::file_icons::of_file(&name, theme.mode.is_dark(), 48.).size(px(48.)))
                    .child(div().text_size(px(13.)).text_color(theme.muted_foreground).child(why.clone()))
                    // Not on an iPhone or an iPad, where a file is no other app's to open.
                    .when(cfg!(not(target_os = "ios")), |d| {
                        d.child(crate::widgets::small_pill("asset-open-app", "icons/external-link.svg", t("Open with Default App"), crate::widgets::Press::Primary, false, theme).on_click(move |_, window, cx| {
                            crate::widgets::swallow_click(window, cx);
                            outside(window, cx)
                        }))
                    })
                    .into_any_element()
            }
        };
        div().size_full().child(body).into_any_element()
    }

    /// A picture or a PDF drawn a step larger or smaller, or as it opened.
    pub fn zoom(&self, step: Option<bool>, _: &Window, cx: &mut App) {
        let frame = self.kept.borrow().file.as_ref().and_then(|f| match &*f.body.borrow() {
            Body::Frame(frame) => Some(frame.clone()),
            _ => None,
        });
        if let Some(frame) = frame {
            frame.update(cx, |m, cx| m.zoom_step(step, cx));
        }
    }

    /// Whether a player shows, `on` while its page is in sight with nothing
    /// over it: the system's view is drawn over all the window draws. True
    /// where one has just gone from sight, which gives the keyboard back.
    pub fn sync_player(&self, on: bool) -> bool {
        let kept = self.kept.borrow();
        let Some(file) = &kept.file else { return false };
        let waited = file.opened.elapsed() >= PLAYER_WAIT;
        let Body::Play(player) = &mut *file.body.borrow_mut() else { return false };
        let on = on && waited && player.is_placed();
        let first = player.first_sync();
        (player.show(on) || first) && !on
    }

    /// For a probe: what its player has read.
    pub fn print_player(&self) {
        match self.kept.borrow().file.as_ref().map(|f| f.body.borrow()).as_deref() {
            Some(Body::Play(player)) => player.print_state(),
            _ => eprintln!("media no player"),
        }
    }
}
