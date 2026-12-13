//! From Obsidian…: the window that makes an Onyx container of an Obsidian
//! one (`onyx_core::obsidian`). The folder copied from stands at its left,
//! the one copied to at its right, an arrow between them, and nothing else
//! is asked: everything else is read from the vaults themselves, each one's
//! attachment folder among it. What Obsidian used last on this computer
//! stands at the left already, and Onyx's own container at the right.
//!
//! Each folder lists its vaults: the left one those there are, the right one
//! those that will be, the ones coming by the names they will have. While it
//! copies, the arrow fills as far as it has come. The window has the close
//! button alone, which lets it go as Cancel does, with nothing left behind.
//!
//! The drawings are layers of one color each, from `scripts/convert-art.R`.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::prelude::FluentBuilder as _;
use gpui::*;
use gpui_component::scroll::ScrollableElement as _;
use gpui_component::{h_flex, v_flex, ActiveTheme as _, Icon, Sizable as _};

use onyx_core::obsidian::{self, Found, Halt, How, Mend, Place, Progress, Report};
use onyx_core::vault;

use super::library::{vault_badge, vault_name};
use super::{CloseTab, Shell};
use crate::i18n::{count, phrase, t, tf};
use crate::panel::{self, Ask, For};
use crate::widgets::{choice_pill, kbd_hint, Press};

/// The bar is read this often while it moves.
const LOOK: Duration = Duration::from_millis(40);
/// And is seen at least this long, so a small container's is no flash.
const LEAST: Duration = Duration::from_millis(900);
/// The most lines of a list at the end.
const MOST_ROWS: usize = 200;

const WINDOW: Size<Pixels> = size(px(760.), px(462.));
const BAR_H: f32 = 52.;
const FOOT_H: f32 = 64.;
const SIDE: f32 = 28.;
/// A folder's card, and the arrow's room between the two.
const CARD_W: f32 = 264.;
const CARD_R: f32 = 14.;
/// The folder's drawing, at the size the script draws it, and the arrow's.
const ART: (f32, f32) = (132., 100.);
const TRAIL: (f32, f32) = (152., 56.);
const ROW_H: f32 = 26.;

#[derive(Clone, Copy, PartialEq)]
enum End {
    From,
    To,
}

/// The window while it is open.
#[derive(Default)]
pub(crate) struct FromObsidian {
    window: Option<AnyWindowHandle>,
    from: Option<PathBuf>,
    /// What is in it, once it has been looked through: none where nothing
    /// of Obsidian's is.
    found: Option<Option<Arc<Found>>>,
    /// The folder chosen for it, the container that makes, the names the
    /// vaults will have in it, and the vaults it has.
    to: Option<PathBuf>,
    place: Option<Place>,
    names: Vec<String>,
    there: Vec<PathBuf>,
    /// The folders were changed this many times: an answer about others
    /// than the ones there now is passed by.
    asked: u64,
    run: Option<Run>,
    /// What could not be copied and which links were mended, said before
    /// the window goes.
    left: Option<Report>,
    /// Why nothing was made.
    error: Option<String>,
    lists: [ScrollHandle; 3],
}

struct Run {
    progress: Arc<Progress>,
    /// The part of the arrow that is filled, on its way to what is done.
    shown: f32,
}

/// The window's root: the main view's state, drawn in a window of its own,
/// as the settings are.
struct View {
    shell: WeakEntity<Shell>,
    focus: FocusHandle,
}

impl Render for View {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let focus = self.focus.clone();
        match self.shell.upgrade() {
            Some(s) => s.update(cx, |s, cx| s.render_from_obsidian(focus, window, cx)),
            None => div().into_any_element(),
        }
    }
}

/// "2 vaults, 36 notes, 13 files".
fn tally(vaults: usize, notes: usize, files: usize) -> String {
    [count(vaults, "{n} vault", "{n} vaults"), count(notes, "{n} note", "{n} notes"), count(files, "{n} file", "{n} files")].join(t(", "))
}

/// The window, centered on the screen, as wide and as tall as it ever is.
fn open(shell: WeakEntity<Shell>, cx: &mut App) {
    let title: SharedString = t("From Obsidian").into();
    let titlebar = if cfg!(target_os = "macos") {
        TitlebarOptions { title: Some(title), appears_transparent: true, traffic_light_position: Some(point(px(17.), px(19.))) }
    } else {
        TitlebarOptions { title: Some(title), appears_transparent: false, traffic_light_position: None }
    };
    let opened = cx.open_window(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, WINDOW, cx))),
            titlebar: Some(titlebar),
            is_resizable: false,
            is_minimizable: false,
            app_id: Some("Onyx".into()),
            app_owns_titlebar_drag: true,
            ..Default::default()
        },
        |window, cx| {
            let focus = cx.focus_handle();
            window.focus(&focus, cx);
            let view = cx.new(|cx: &mut Context<View>| {
                if let Some(s) = shell.upgrade() {
                    cx.observe(&s, |_, _, cx| cx.notify()).detach();
                }
                cx.on_release(|this: &mut View, cx| {
                    if let Some(s) = this.shell.upgrade() {
                        s.update(cx, |s, _| s.obsidian_gone());
                    }
                })
                .detach();
                View { shell: shell.clone(), focus }
            });
            cx.new(|cx| gpui_component::Root::new(view, window, cx))
        },
    );
    match opened {
        Ok(handle) => {
            cx.activate(true);
            let _ = shell.update(cx, |s, _| {
                if let Some(o) = s.obsidian.as_mut() {
                    o.window = Some(handle.into());
                }
            });
            let _ = handle.update(cx, |_, window, _| {
                crate::sys::close_only(window);
                if std::env::var_os("ONYX_GO").is_some() {
                    crate::sys::keep_on_top(window);
                }
                window.activate_window();
            });
        }
        Err(e) => eprintln!("onyx: could not open From Obsidian: {e}"),
    }
}

impl Shell {
    /// The window shown, with what is known already. Not where the app has
    /// one container of its own and reaches no folder of another app's.
    pub(crate) fn open_from_obsidian(&mut self, cx: &mut Context<Self>) {
        if crate::sys::fixed_container().is_some() {
            return;
        }
        self.menus.close(cx);
        if let Some(window) = self.obsidian.as_ref().and_then(|o| o.window) {
            cx.defer(move |cx| {
                let _ = window.update(cx, |_, window, _| window.activate_window());
            });
            return;
        }
        self.obsidian = Some(FromObsidian { to: self.container(), ..Default::default() });
        let this = cx.entity().downgrade();
        cx.defer(move |cx| open(this, cx));
        self.obsidian_look(cx);
        // What Obsidian used last, unless a folder was chosen meanwhile.
        let known = cx.background_spawn(async { obsidian::known() });
        cx.spawn(async move |this, cx| {
            let Some(dir) = known.await else { return };
            let _ = this.update(cx, |s, cx| {
                if s.obsidian.as_ref().is_some_and(|o| o.from.is_none()) {
                    s.obsidian_set(End::From, dir, cx);
                }
            });
        })
        .detach();
        cx.notify();
    }

    pub(crate) fn obsidian_window(&self) -> Option<AnyWindowHandle> {
        self.obsidian.as_ref()?.window
    }

    /// The window closed, whoever asked: what runs is stopped.
    fn obsidian_gone(&mut self) {
        if let Some(run) = self.obsidian.take().and_then(|o| o.run) {
            run.progress.stop();
        }
    }

    /// Esc and Cancel: what runs is stopped and the window stays, as it was
    /// before; else it goes.
    fn cancel_from_obsidian(&mut self, window: &mut Window) {
        match self.obsidian.as_ref().and_then(|o| o.run.as_ref()) {
            Some(run) => run.progress.stop(),
            None => window.remove_window(),
        }
    }

    fn obsidian_choose(&mut self, end: End, cx: &mut Context<Self>) {
        let o = self.obsidian.as_ref();
        let ask = match end {
            End::From => Ask::new(For::Obsidian).beside(o.and_then(|o| o.from.clone())),
            End::To => Ask::new(For::Convert).beside(o.and_then(|o| o.to.clone())),
        };
        let rx = panel::ask(ask, cx);
        cx.spawn(async move |this, cx| {
            let Some(dir) = rx.await.ok().and_then(|p| p.into_iter().next()) else { return };
            let _ = this.update(cx, |s, cx| s.obsidian_set(end, dir, cx));
        })
        .detach();
    }

    fn obsidian_set(&mut self, end: End, dir: PathBuf, cx: &mut Context<Self>) {
        let Some(o) = self.obsidian.as_mut().filter(|o| o.run.is_none()) else { return };
        match end {
            End::From => {
                o.from = Some(dir);
                o.found = None;
            }
            End::To => {
                o.to = Some(dir);
                o.place = None;
            }
        }
        self.obsidian_look(cx);
        cx.notify();
    }

    /// Both folders looked at, off the window's thread.
    fn obsidian_look(&mut self, cx: &mut Context<Self>) {
        let current = self.container();
        let Some(o) = self.obsidian.as_mut() else { return };
        o.asked += 1;
        o.error = None;
        let (asked, from, to) = (o.asked, o.from.clone(), o.to.clone());
        let known = o.found.clone();
        let looked = cx.background_spawn(async move {
            let found = from.as_ref().map(|f| known.unwrap_or_else(|| obsidian::look(f).map(Arc::new)));
            // The folder the vaults are in, which the one chosen may mean.
            let from = found.as_ref().and_then(|f| f.as_ref()).map(|f| f.folder.clone()).or(from);
            let place = to.map(|t| obsidian::place(&t, from.as_deref().unwrap_or(Path::new("")), current.as_deref()));
            let (names, there) = match &place {
                Some(Place::In(dir, _)) => (found.as_ref().and_then(|f| f.as_ref()).map(|f| f.names_in(dir)).unwrap_or_default(), vault::vaults_in(dir)),
                _ => Default::default(),
            };
            (found, place, names, there)
        });
        cx.spawn(async move |this, cx| {
            let (found, place, names, there) = looked.await;
            let _ = this.update(cx, |s, cx| {
                if let Some(o) = s.obsidian.as_mut().filter(|o| o.asked == asked) {
                    if let Some(Some(f)) = &found {
                        o.from = Some(f.folder.clone());
                    }
                    (o.found, o.place, o.names, o.there) = (found, place, names, there);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// The container copied, when both folders are ones it can go by.
    fn convert_obsidian(&mut self, cx: &mut Context<Self>) {
        let Some(o) = self.obsidian.as_mut().filter(|o| o.run.is_none() && o.left.is_none()) else { return };
        let (Some(Some(found)), Some(Place::In(to, _))) = (o.found.clone(), o.place.clone()) else { return };
        let progress = Arc::new(Progress::default());
        o.error = None;
        o.run = Some(Run { progress: progress.clone(), shown: 0. });
        let began = Instant::now();
        let made = cx.background_spawn({
            let progress = progress.clone();
            async move { obsidian::convert(&found, &to, &progress) }
        });
        // The arrow, until the copying is done.
        let bar = cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(LOOK).await;
            let part = progress.part();
            let gone = this.update(cx, |s, cx| {
                let Some(run) = s.obsidian.as_mut().and_then(|o| o.run.as_mut()) else { return };
                let shown = run.shown + (part - run.shown) * 0.3;
                if (shown - run.shown).abs() > 0.0005 {
                    run.shown = shown;
                    cx.notify();
                }
            });
            if gone.is_err() {
                break;
            }
        });
        cx.spawn(async move |this, cx| {
            let made = made.await;
            if made.is_ok() {
                cx.background_executor().timer(LEAST.saturating_sub(began.elapsed())).await;
            }
            drop(bar);
            // In the main window, which shows what was made.
            let _ = cx.update(|cx| {
                let Some(main) = cx.try_global::<crate::MainShell>().map(|m| m.1) else { return };
                let _ = main.update(cx, |_, window, cx| this.update(cx, |s, cx| s.obsidian_made(made, window, cx)));
            });
        })
        .detach();
        cx.notify();
    }

    /// The container made: it is Onyx's, its first vault's page showing, and
    /// the window goes, unless there is something to tell first
    /// (`render_obsidian_left`).
    fn obsidian_made(&mut self, made: Result<Report, Halt>, window: &mut Window, cx: &mut Context<Self>) {
        let report = match made {
            Ok(report) => report,
            Err(halt) => {
                if let Some(o) = self.obsidian.as_mut() {
                    o.run = None;
                    if let Halt::Failed(why) = halt {
                        o.error = Some(tf("Nothing was made: {why}", &[("why", &why)]));
                    }
                }
                return cx.notify();
            }
        };
        if self.container().as_deref() != Some(report.container.as_path()) {
            self.use_container(report.container.clone(), window, cx);
        }
        super::library::forget_vaults();
        crate::menubar::files_changed(cx);
        if let Some(first) = report.vaults.first() {
            self.home_to_vault(first.clone(), window, cx);
        }
        let told = report.failed.is_empty() && report.mended.is_empty();
        match self.obsidian.as_mut() {
            Some(o) if !told => {
                o.run = None;
                o.left = Some(report);
            }
            o => {
                let sheet = o.and_then(|o| o.window);
                self.say_quietly(tf("Converted from Obsidian: {what}.", &[("what", &tally(report.vaults.len(), report.notes, report.files))]), "icons/diamond.svg", cx);
                window.activate_window();
                cx.defer(move |cx| {
                    if let Some(sheet) = sheet {
                        let _ = sheet.update(cx, |_, window, _| window.remove_window());
                    }
                });
            }
        }
        cx.notify();
    }

    /// For a probe: `obsidian`, then `obsidian=from:<folder>`,
    /// `obsidian=to:<folder>` as the panel would answer, `obsidian=go`.
    pub(super) fn probe_obsidian(&mut self, what: &str, cx: &mut Context<Self>) {
        match what.split_once(':') {
            Some(("from", dir)) => self.obsidian_set(End::From, dir.into(), cx),
            Some(("to", dir)) => self.obsidian_set(End::To, dir.into(), cx),
            _ if what == "go" => self.convert_obsidian(cx),
            _ => self.open_from_obsidian(cx),
        }
    }

    // -- how it is drawn ------------------------------------------------------------

    fn render_from_obsidian(&self, focus: FocusHandle, _: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let Some(o) = self.obsidian.as_ref() else { return div().size_full().bg(theme.background).into_any_element() };
        let (body, foot) = match &o.left {
            Some(report) => (self.render_obsidian_left(report, cx), self.render_obsidian_done(cx)),
            None => (self.render_obsidian_ends(o, cx), self.render_obsidian_foot(o, cx)),
        };
        let title = o.left.is_none().then(|| div().text_size(px(15.)).font_weight(FontWeight::SEMIBOLD).child(t("From Obsidian")));
        let bar = panel::drag_region(h_flex().h(px(BAR_H)).flex_shrink_0().justify_center().items_center()).children(title);
        v_flex()
            .id("obsidian-window")
            .key_context("FilePanel")
            .track_focus(&focus)
            .size_full()
            .bg(theme.background)
            .text_color(theme.foreground)
            .text_size(px(13.))
            .on_action(cx.listener(|_, _: &CloseTab, window, _| window.remove_window()))
            .on_action(cx.listener(|_, _: &crate::CloseWindow, window, _| window.remove_window()))
            .on_key_down(cx.listener(|this, e: &KeyDownEvent, window, cx| {
                if e.keystroke.modifiers.modified() {
                    return;
                }
                let told = this.obsidian.as_ref().is_some_and(|o| o.left.is_some());
                match e.keystroke.key.as_str() {
                    "enter" if !told => this.convert_obsidian(cx),
                    "escape" | "enter" => this.cancel_from_obsidian(window),
                    _ => return,
                }
                cx.stop_propagation();
            }))
            .child(bar)
            .child(body)
            .child(foot)
            .into_any_element()
    }

    /// The two folders and the arrow between them.
    fn render_obsidian_ends(&self, o: &FromObsidian, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let running = o.run.is_some();
        let (quiet, bad) = (theme.muted_foreground, theme.danger);
        let from_says = match (&o.from, &o.found) {
            (Some(_), None) => Some((t("Looking…").to_string(), quiet)),
            (_, Some(None)) => Some((t("Not an Obsidian container").to_string(), bad)),
            (_, Some(Some(f))) => Some((tally(f.vaults().count(), f.notes, f.files), quiet)),
            _ => None,
        };
        let (dir, to_says) = match &o.place {
            Some(Place::Obsidians) => (o.to.clone(), Some((t("This folder is Obsidian’s").to_string(), bad))),
            Some(Place::In(dir, n)) if *n > 0 => (Some(dir.clone()), Some((count(*n, "Beside {n} vault there", "Beside {n} vaults there"), quiet))),
            Some(Place::In(dir, _)) => (Some(dir.clone()), (!dir.exists()).then(|| (t("A new folder").to_string(), quiet))),
            None => (o.to.clone(), None),
        };
        // The vaults there are, each with its notes; and those there will
        // be, the ones coming first, by the names they will have.
        let mut from_rows = Vec::new();
        if let Some(Some(f)) = &o.found {
            for (root, notes) in f.vaults().zip(f.notes_of()) {
                let name = vault_name(root);
                from_rows.push(Self::obsidian_row(vault_badge(root, &name, 16., &theme, cx), name, Some(div().text_size(px(12.)).text_color(quiet).child(count(notes, "{n} note", "{n} notes")).into_any_element()), false));
            }
        }
        let mut to_rows = Vec::new();
        if let (Some(Place::In(dir, _)), Some(Some(_))) = (&o.place, &o.found) {
            for name in &o.names {
                let plus = Icon::default().path("icons/plus.svg").with_size(px(13.)).text_color(theme.primary).into_any_element();
                to_rows.push(Self::obsidian_row(vault_badge(&dir.join(name), name, 16., &theme, cx), name.clone(), Some(plus), false));
            }
        }
        for root in &o.there {
            let name = vault_name(root);
            to_rows.push(Self::obsidian_row(vault_badge(root, &name, 16., &theme, cx), name, None, true));
        }
        let k = o.run.as_ref().map(|r| r.shown.clamp(0., 1.));
        let trail = |ink: Hsla| svg().path("icons/convert/trail.svg").absolute().left_0().top_0().w(px(TRAIL.0)).h(px(TRAIL.1)).text_color(ink);
        // Pale until there is somewhere to go, then in the accent; while it
        // copies, filled with it as far as it has come.
        let ready = matches!(o.found, Some(Some(_))) && matches!(o.place, Some(Place::In(..)));
        let pale = theme.foreground.opacity(0.28);
        let arrow = div()
            .relative()
            .w(px(TRAIL.0))
            .h(px(TRAIL.1))
            .flex_shrink_0()
            .child(trail(if ready && !running { theme.primary } else { pale }))
            .children(k.map(|k| div().absolute().left_0().top_0().h_full().w(px(TRAIL.0 * k)).overflow_hidden().child(trail(theme.primary))));
        // Level with the two folders, and under it how far it has come, in
        // room that is there whether it is said or not.
        let done = div().h(px(20.)).text_size(px(13.)).font_weight(FontWeight::MEDIUM).text_color(theme.foreground).children(k.map(|k| format!("{:.0}%", (k * 100.).floor())));
        h_flex()
            .flex_1()
            .min_h_0()
            .px(px(SIDE))
            .items_stretch()
            .child(self.render_obsidian_end(End::From, o.from.clone(), from_says, from_rows, &o.lists[0], running, cx))
            .child(v_flex().flex_1().items_center().pt(px(1. + 16. + (ART.1 - TRAIL.1) / 2. + 2.)).gap(px(4.)).child(arrow).child(done))
            .child(self.render_obsidian_end(End::To, dir, to_says, to_rows, &o.lists[1], running, cx))
            .into_any_element()
    }

    fn obsidian_row(badge: Div, name: String, end: Option<AnyElement>, pale: bool) -> AnyElement {
        h_flex().h(px(ROW_H)).flex_shrink_0().px(px(16.)).gap(px(8.)).items_center().when(pale, |d| d.opacity(0.5)).child(badge).child(div().flex_1().min_w_0().truncate().child(name)).children(end).into_any_element()
    }

    /// One end: the folder's drawing with the app's own mark on it, its name,
    /// where it is and what it has, the whole of that a button that chooses
    /// another, and under a line its vaults.
    fn render_obsidian_end(&self, end: End, dir: Option<PathBuf>, says: Option<(String, Hsla)>, rows: Vec<AnyElement>, scroll: &ScrollHandle, off: bool, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let dark = theme.mode.is_dark();
        let from = end == End::From;
        // Obsidian's end in its violet, Onyx's in the window's accent; one
        // with no folder yet has no color and nothing on it.
        let hue: Hsla = if from { rgb(if dark { 0xA99BE8 } else { 0x7A68C8 }).into() } else { theme.primary };
        let set = dir.is_some();
        let tint = if set { hue } else { theme.foreground };
        let k = if set { 1. } else { 0.4 };
        let layer = |name: &'static str, ink: Hsla| svg().path(format!("icons/convert/{name}.svg")).absolute().left_0().top_0().w(px(ART.0)).h(px(ART.1)).text_color(ink);
        let ink = theme.foreground.opacity(if set { 0.85 } else { 0.35 });
        let card = theme.muted.opacity(if dark { 0.45 } else { 0.4 });
        let ground = theme.background.blend(card);
        let art = div()
            .relative()
            .w(px(ART.0))
            .h(px(ART.1))
            .flex_shrink_0()
            .child(layer("folder-back", ground.blend(tint.opacity(0.3 * k))))
            // Light enough in the dark for the navy of Onyx's mark to show on it.
            .child(layer("folder-front", ground.blend(tint.opacity(if !dark { 0.14 } else if set { 0.42 } else { 0.2 } * k))))
            .child(layer("folder-line", ink))
            .when(set, |d| d.child(img(if from { "icons/convert/obsidian.svg" } else { "icons/convert/onyx.svg" }).absolute().left_0().top_0().w(px(ART.0)).h(px(ART.1))));
        let cloud = dir.as_deref().is_some_and(crate::sys::in_icloud);
        let shown = dir.as_deref().map(crate::sys::short_path);
        let name = shown.as_ref().map(|s| s.rsplit(std::path::MAIN_SEPARATOR).next().unwrap_or(s).to_string());
        let lit = theme.foreground.opacity(0.045);
        let head = v_flex()
            .id(if from { "obsidian-from" } else { "obsidian-to" })
            .flex_shrink_0()
            .items_center()
            .pt(px(16.))
            .pb(px(12.))
            .px(px(16.))
            .rounded_t(px(CARD_R - 1.))
            .when(!off, |d| d.cursor_pointer().hover(move |s| s.bg(lit)).on_click(cx.listener(move |this, _, _, cx| this.obsidian_choose(end, cx))))
            .child(art)
            .child(div().h(px(8.)))
            .child(
                h_flex()
                    .max_w_full()
                    .gap(px(6.))
                    .items_center()
                    .child(div().min_w_0().truncate().text_size(px(18.)).line_height(px(24.)).child(match &name {
                        Some(name) => self.look.styled(name.clone(), theme.foreground),
                        None => self.look.styled(t("Choose a folder…").to_string(), theme.muted_foreground),
                    }))
                    .child(Icon::default().path("icons/chevrons-up-down.svg").with_size(px(13.)).flex_shrink_0().text_color(theme.muted_foreground)),
            )
            .child(
                h_flex()
                    .h(px(18.))
                    .max_w_full()
                    .gap(px(5.))
                    .items_center()
                    .text_size(px(12.))
                    .text_color(theme.muted_foreground)
                    .children(shown.map(|s| h_flex().min_w_0().gap(px(5.)).when(cloud, |d| d.child(Icon::default().path("icons/cloud.svg").with_size(px(13.)).flex_shrink_0())).child(div().min_w_0().whitespace_nowrap().overflow_hidden().text_ellipsis_start().child(s)))),
            )
            .child(div().h(px(18.)).max_w_full().truncate().text_size(px(12.)).children(says.map(|(words, ink)| div().truncate().text_color(ink).child(words))));
        v_flex()
            .w(px(CARD_W))
            .flex_shrink_0()
            .rounded(px(CARD_R))
            .border_1()
            .border_color(theme.border)
            .bg(card)
            .child(head)
            .child(div().h(px(1.)).flex_shrink_0().mx(px(16.)).bg(theme.border))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .my(px(6.))
                    .child(div().id(if from { "obsidian-vaults" } else { "obsidian-vaults-to" }).size_full().overflow_y_scroll().track_scroll(scroll).child(v_flex().children(rows)))
                    .child(super::edge_fade(scroll, ground, true, px(0.)))
                    .child(super::edge_fade(scroll, ground, false, px(0.))),
            )
            .into_any_element()
    }

    fn obsidian_foot(theme: &gpui_component::Theme) -> Div {
        h_flex().h(px(FOOT_H)).flex_shrink_0().px(px(SIDE)).gap(px(8.)).items_center().text_size(px(12.)).text_color(theme.muted_foreground)
    }

    fn render_obsidian_foot(&self, o: &FromObsidian, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let running = o.run.is_some();
        let ready = !running && matches!(o.found, Some(Some(_))) && matches!(o.place, Some(Place::In(..)));
        let said = match &o.error {
            Some(error) => div().truncate().text_color(theme.danger).child(error.clone()).into_any_element(),
            None => kbd_hint(t(if running { "Esc to cancel" } else { phrase("↩ to convert, Esc to cancel") }), &theme).into_any_element(),
        };
        Self::obsidian_foot(&theme)
            .child(div().flex_1().min_w_0().child(said))
            .child(choice_pill("obsidian-cancel", "icons/close.svg", t("Cancel"), Press::Quiet, false, &theme).on_click(cx.listener(|this, _, window, _| this.cancel_from_obsidian(window))))
            .child(choice_pill("obsidian-go", "icons/check.svg", t("Convert"), Press::Primary, !ready, &theme).when(ready, |d| d.on_click(cx.listener(|this, _, _, cx| this.convert_obsidian(cx)))))
            .into_any_element()
    }

    fn render_obsidian_done(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        Self::obsidian_foot(&theme).justify_end().child(choice_pill("obsidian-done", "icons/check.svg", t("Done"), Press::Primary, false, &theme).on_click(cx.listener(|this, _, window, _| this.cancel_from_obsidian(window)))).into_any_element()
    }

    /// What there is to tell of it: the files that could not be copied, each
    /// with why, the links that led to a file that is gone, and those that
    /// were mended, each with its note and its line. Everything is in the new
    /// container, which shows in the main window.
    fn render_obsidian_left(&self, report: &Report, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let card = theme.muted.opacity(if theme.mode.is_dark() { 0.45 } else { 0.4 });
        let section = |says: String, rows: Vec<(String, String)>| {
            // A list is read, and past this it is not.
            let more = (rows.len() > MOST_ROWS).then(|| div().py(px(6.)).text_color(theme.muted_foreground).child("…"));
            let shown = rows.into_iter().take(MOST_ROWS).enumerate().map(|(i, (name, why))| h_flex().h(px(34.)).gap(px(16.)).items_center().when(i > 0, |d| d.border_t_1().border_color(theme.border.opacity(0.7))).child(div().flex_1().min_w_0().truncate().child(name)).child(div().max_w(relative(0.55)).flex_shrink_0().truncate().text_size(px(12.)).text_color(theme.muted_foreground).child(why)));
            v_flex().gap(px(6.)).child(div().px(px(14.)).text_size(px(12.)).font_weight(FontWeight::SEMIBOLD).text_color(theme.muted_foreground).child(says)).child(v_flex().px(px(14.)).rounded(px(12.)).border_1().border_color(theme.border).bg(card).children(shown).children(more))
        };
        let failed: Vec<(String, String)> = report.failed.iter().map(|(path, why)| (vault_name(path), if why == obsidian::IN_ICLOUD { t("It is in iCloud and not on this computer yet").to_string() } else { why.clone() })).collect();
        let place = |m: &Mend| [vault::title(&m.note), tf("Line {n}", &[("n", &m.line)])].join(t(", "));
        let (gone, mended): (Vec<&Mend>, Vec<&Mend>) = report.mended.iter().partition(|m| m.how == How::Gone);
        let gone: Vec<(String, String)> = gone.into_iter().map(|m| (m.name.clone(), place(m))).collect();
        let mended: Vec<(String, String)> = mended
            .into_iter()
            .map(|m| {
                let from = match &m.how {
                    How::Trash => Some(t("from Obsidian’s trash").to_string()),
                    How::Vault(name) => Some(tf("from {vault}", &[("vault", name)])),
                    _ => None,
                };
                (m.name.clone(), [Some(place(m)), from].into_iter().flatten().collect::<Vec<_>>().join(t(", ")))
            })
            .collect();
        let sections = [
            (!failed.is_empty()).then(|| section(count(failed.len(), "{n} file could not be copied.", "{n} files could not be copied."), failed)),
            (!gone.is_empty()).then(|| section(count(gone.len(), "{n} link led to a missing file and is plain text now.", "{n} links led to missing files and are plain text now."), gone)),
            (!mended.is_empty()).then(|| section(count(mended.len(), "{n} broken link is repaired.", "{n} broken links are repaired."), mended)),
        ];
        let what = tally(report.vaults.len(), report.notes, report.files);
        let scroll = self.obsidian.as_ref().map(|o| o.lists[2].clone()).unwrap_or_default();
        v_flex()
            .flex_1()
            .min_h_0()
            .child(div().px(px(SIDE + 14.)).pb(px(16.)).text_size(px(20.)).line_height(px(28.)).child(self.look.styled(tf("Converted from Obsidian: {what}.", &[("what", &what)]), theme.foreground)))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(div().id("obsidian-left").size_full().overflow_y_scroll().track_scroll(&scroll).px(px(SIDE)).child(v_flex().gap(px(18.)).pb(px(8.)).children(sections.into_iter().flatten())))
                    .child(super::edge_fade(&scroll, theme.background, true, px(0.)))
                    .child(super::edge_fade(&scroll, theme.background, false, px(0.)))
                    .vertical_scrollbar(&scroll),
            )
            .into_any_element()
    }
}
