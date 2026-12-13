use ropey::Rope;
use rust_i18n::t;
use std::ops::Range;
use std::time::Instant;

use gpui::{
    Animation, AnimationExt as _, App, AppContext as _, Context, ElementId, Empty, Entity,
    FocusHandle, Focusable, InteractiveElement as _, IntoElement, KeyBinding, ParentElement as _,
    Pixels, Render, SharedString, StatefulInteractiveElement as _, Styled, Subscription,
    WeakEntity, Window, actions, div, prelude::FluentBuilder as _, px,
};

use crate::{
    ActiveTheme, ElementExt as _, Icon, IconName, Sizable,
    animation::ease_out_cubic,
    h_flex,
    input::{
        Enter, Escape, IndentInline, Input, InputBaseState, InputEvent, InputState, OutdentInline,
        Replace, Search,
    },
    tooltip::ManagedTooltipExt as _,
    v_flex,
};
use gpui_base::input::{SEARCH_ANIM, SearchOptions};

const CONTEXT: &'static str = "SearchPanel";

actions!(input, [Tab, ToggleMatchCase, ToggleWholeWord, ToggleRegex, FindNext, FindPrevious]);

/// Studio: the panel's own keys for its three toggles, as VS Code has them.
pub(crate) fn init(cx: &mut App) {
    cx.bind_keys([
        #[cfg(target_os = "macos")]
        KeyBinding::new("cmd-alt-c", ToggleMatchCase, Some(CONTEXT)),
        #[cfg(target_os = "macos")]
        KeyBinding::new("cmd-alt-w", ToggleWholeWord, Some(CONTEXT)),
        #[cfg(target_os = "macos")]
        KeyBinding::new("cmd-alt-r", ToggleRegex, Some(CONTEXT)),
        #[cfg(not(target_os = "macos"))]
        KeyBinding::new("alt-c", ToggleMatchCase, Some(CONTEXT)),
        #[cfg(not(target_os = "macos"))]
        KeyBinding::new("alt-w", ToggleWholeWord, Some(CONTEXT)),
        #[cfg(not(target_os = "macos"))]
        KeyBinding::new("alt-r", ToggleRegex, Some(CONTEXT)),
        // Sublime Text's Find Next and Find Previous, as ↩ and ⇧↩ are.
        #[cfg(target_os = "macos")]
        KeyBinding::new("cmd-g", FindNext, Some(CONTEXT)),
        #[cfg(target_os = "macos")]
        KeyBinding::new("cmd-shift-g", FindPrevious, Some(CONTEXT)),
        #[cfg(not(target_os = "macos"))]
        KeyBinding::new("f3", FindNext, Some(CONTEXT)),
        #[cfg(not(target_os = "macos"))]
        KeyBinding::new("shift-f3", FindPrevious, Some(CONTEXT)),
    ]);
}

#[cfg(test)]
use gpui_base::input::SearchMatcher;

#[derive(Clone, Copy)]
#[cfg(test)]
enum MoveDirection {
    Up,
    Down,
}

#[cfg(test)]
fn next_scroll_direction(
    previous_match_ix: usize,
    current_match_ix: usize,
) -> Option<MoveDirection> {
    if current_match_ix <= previous_match_ix {
        None
    } else {
        Some(MoveDirection::Down)
    }
}

#[cfg(test)]
fn prev_scroll_direction(
    previous_match_ix: usize,
    current_match_ix: usize,
) -> Option<MoveDirection> {
    if current_match_ix >= previous_match_ix {
        None
    } else {
        Some(MoveDirection::Up)
    }
}

/// One row of the panel, and a button in it, the window's find bar's
/// (Onyx's `Shell::render_find_bar`): a finger's on an iPad.
const ROW_H: f32 = if cfg!(target_os = "ios") { 42. } else { 34. };
const TOOL: f32 = if cfg!(target_os = "ios") { 34. } else { 22. };
/// The glass before the field, and the gap between what is in a row.
const GLASS: f32 = 14.;
const GAP: f32 = if cfg!(target_os = "ios") { 4. } else { 8. };
/// The card's room over it, under it and at its sides.
const TOP: f32 = 4.;
const FOOT: f32 = 8.;
const SIDE: f32 = 24.;
/// And at its sides in an editor narrower than this.
const CLOSE: f32 = 340.;
const SIDE_CLOSE: f32 = 10.;
/// Narrower than this, the toggles and the count go to a row of their
/// own under the field, which keeps the room for the words.
const ONE_ROW_W: f32 = 430.;
const META_H: f32 = TOOL + 6.;

/// What the panel says in the application's own words: the field's, that
/// nothing is found, and which match of how many it stands on.
pub enum FindWords {
    Field,
    None,
    Place(usize, usize),
}

type Say = fn(FindWords) -> SharedString;

static SAY: std::sync::OnceLock<Say> = std::sync::OnceLock::new();

/// Says how the panel's words are said, as the application's own find
/// bar says them.
pub fn set_find_words(say: Say) {
    let _ = SAY.set(say);
}

fn say(words: FindWords) -> SharedString {
    if let Some(say) = SAY.get() {
        return say(words);
    }
    match words {
        FindWords::Field => t!("Input.Find").to_string().into(),
        FindWords::None => "no matches".into(),
        FindWords::Place(at, of) => format!("{at} of {of}").into(),
    }
}

/// Studio: drawn as the window's find bar is drawn, a card with a glass,
/// the field, the match's place, the steps and the close, and before them
/// the case, whole word and regular expression toggles and the one that
/// opens the replace row, which is the same row again under a hairline.
/// It comes and goes in motion, and so does the replace row. Upstream had
/// a bar of the toolkit's buttons.
pub(super) struct SearchPanel<M: crate::input::overlay::OverlayMode> {
    editor: WeakEntity<InputBaseState<M>>,
    search_input: Entity<InputState>,
    replace_input: Entity<InputState>,
    session: gpui_base::input::SearchSession,
    /// The card's own size as last drawn: its width for the layout of
    /// its rows, its height for the motion that opens and closes it.
    width: Pixels,
    height: Pixels,
    /// The editor's width as last drawn, the card's and the room at its
    /// sides.
    room: Pixels,
    /// The replace row's last turn: on or off, when, and a serial for
    /// its motion.
    replace_turn: Option<(bool, Instant, u64)>,

    _subscriptions: Vec<Subscription>,
}

impl<M: crate::input::overlay::OverlayMode> SearchPanel<M> {
    pub(super) fn sync_session(&mut self, session: &gpui_base::input::SearchSession) {
        self.session = session.clone();
    }

    pub(crate) fn new(
        editor: Entity<InputBaseState<M>>,
        window: &mut Window,
        cx: &mut App,
    ) -> Entity<Self> {
        let search_input = cx.new(|cx| InputState::new(window, cx).placeholder(say(FindWords::Field)));
        let replace_input = cx.new(|cx| InputState::new(window, cx).placeholder(t!("Input.Replace").to_string()));

        cx.new(|cx| {
            let _subscriptions =
                vec![
                    cx.subscribe(&search_input, |this: &mut Self, _, ev: &InputEvent, cx| {
                        // Handle search input changes
                        match ev {
                            InputEvent::Change => {
                                this.update_search_query(None, cx);
                            }
                            _ => {}
                        }
                    }),
                ];

            Self {
                editor: editor.downgrade(),
                search_input,
                replace_input,
                session: gpui_base::input::SearchSession::default(),
                width: Pixels::ZERO,
                height: Pixels::ZERO,
                room: Pixels::ZERO,
                replace_turn: None,
                _subscriptions,
            }
        })
    }

    pub(super) fn show_with_focus(
        &mut self,
        selected_text: &Rope,
        replace_mode: bool,
        visible_range_offset: Option<Range<usize>>,
        focus: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.session.open = true;
        self.session.replace_mode = replace_mode;
        if focus {
            let field = if replace_mode { &self.replace_input } else { &self.search_input };
            field.read(cx).focus_handle(cx).focus(window, cx);
        }

        self.search_input.update(cx, |this, cx| {
            if selected_text.len() > 0 {
                this.set_value(selected_text.to_string(), window, cx);
            }
            this.select_all(window, cx);
        });

        // The `set_value` does not emit `InputEvent::Change`, so update the query
        // here to match the value of the search input.
        self.update_search_query(visible_range_offset, cx);
    }

    /// Update the matcher by the value of the search input.
    ///
    /// The `visible_range_offset` is to select the nearest match of the visible range,
    /// it is passed in, because the editor may be borrowed by the caller.
    fn update_search_query(
        &mut self,
        visible_range_offset: Option<Range<usize>>,
        cx: &mut Context<Self>,
    ) {
        let query = self.search_input.read(cx).value();
        let options = self.session.options();
        let editor = self.editor.clone();
        let _ = editor.update(cx, |state, cx| {
            state.set_search_options(query.clone(), options, cx);
        });
        if let Ok(session) = editor.read_with(cx, |state, _| state.search_session().clone()) {
            self.session = session;
        }
        if let Some(visible_range_offset) = visible_range_offset {
            self.session
                .matcher
                .update_cursor_by_offset(visible_range_offset.start);
        }
        cx.notify();
    }

    fn set_options(&mut self, options: SearchOptions, cx: &mut Context<Self>) {
        self.session.case_insensitive = options.case_insensitive;
        self.session.whole_word = options.whole_word;
        self.session.regex = options.regex;
        self.update_search_query(None, cx);
    }

    fn toggle_case(&mut self, cx: &mut Context<Self>) {
        let mut options = self.session.options();
        options.case_insensitive = !options.case_insensitive;
        self.set_options(options, cx);
    }

    fn toggle_word(&mut self, cx: &mut Context<Self>) {
        let mut options = self.session.options();
        options.whole_word = !options.whole_word;
        self.set_options(options, cx);
    }

    fn toggle_regex(&mut self, cx: &mut Context<Self>) {
        let mut options = self.session.options();
        options.regex = !options.regex;
        self.set_options(options, cx);
    }

    fn replaceable(&self, cx: &App) -> bool {
        self.editor
            .read_with(cx, |editor, _| editor.is_replaceable())
            .unwrap_or(false)
    }

    pub(super) fn hide(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.hide_with_focus(true, window, cx);
    }

    pub(super) fn hide_with_focus(
        &mut self,
        focus_editor: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let was_open = self.session.open;
        self.session.open = false;
        let _ = self.editor.update(cx, |state, cx| state.close_search(cx));
        if let Ok(session) = self.editor.read_with(cx, |state, _| state.search_session().clone()) {
            self.session = session;
        }
        if focus_editor {
            if let Some(editor) = self.editor.upgrade() {
                editor.read(cx).focus_handle(cx).focus(window, cx);
            }
        }
        if was_open {
            // Drawn while it goes: the editor once more when it has.
            let editor = self.editor.clone();
            cx.spawn(async move |_, cx| {
                cx.background_executor().timer(SEARCH_ANIM + std::time::Duration::from_millis(20)).await;
                let _ = editor.update(cx, |_, cx| cx.notify());
            })
            .detach();
        }
        cx.notify();
    }

    fn on_action_enter(&mut self, action: &Enter, window: &mut Window, cx: &mut Context<Self>) {
        // In the replace field ↩ replaces the match and ⌘↩ every one.
        if self.session.replace_mode && self.replace_input.read(cx).focus_handle(cx).is_focused(window) {
            if action.secondary {
                self.replace_all(window, cx);
            } else {
                self.replace_next(window, cx);
            }
        } else if action.shift {
            self.prev(window, cx);
        } else {
            self.next(window, cx);
        }
    }

    fn on_action_escape(&mut self, _: &Escape, window: &mut Window, cx: &mut Context<Self>) {
        self.hide(window, cx);
    }

    /// ⌘F in the panel puts it away, as ⌘F in the window's find bar does.
    fn on_action_search(&mut self, _: &Search, window: &mut Window, cx: &mut Context<Self>) {
        self.hide(window, cx);
    }

    fn on_action_tab(&mut self, _: &IndentInline, window: &mut Window, cx: &mut Context<Self>) {
        self.cycle_focus(window, cx);
    }

    fn on_action_tab_prev(
        &mut self,
        _: &OutdentInline,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.cycle_focus(window, cx);
    }

    /// Cycle focus between the search and the replace input, to keep the Tab key
    /// staying in the panel.
    ///
    /// There are only 2 inputs, so the forward and the backward are the same.
    fn cycle_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.session.replace_mode || !self.replaceable(cx) {
            return;
        }

        let search_focus_handle = self.search_input.read(cx).focus_handle(cx);
        let focus_handle = if search_focus_handle.is_focused(window) {
            self.replace_input.read(cx).focus_handle(cx)
        } else {
            search_focus_handle
        };
        focus_handle.focus(window, cx);
    }

    fn on_action_replace(&mut self, _: &Replace, window: &mut Window, cx: &mut Context<Self>) {
        self.toggle_replace_mode(window, cx);
    }

    /// Toggle the replace field, and move focus to the field that is going to be used.
    fn toggle_replace_mode(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.replaceable(cx) {
            return;
        }

        self.session.replace_mode = !self.session.replace_mode;
        let replace_mode = self.session.replace_mode;
        let serial = self.replace_turn.map(|(_, _, n)| n + 1).unwrap_or(1);
        self.replace_turn = Some((replace_mode, Instant::now(), serial));
        let _ = self.editor.update(cx, |state, cx| {
            state.set_search_replace_mode(replace_mode, cx);
        });
        let focus_handle = if self.session.replace_mode {
            self.replace_input.read(cx).focus_handle(cx)
        } else {
            self.search_input.read(cx).focus_handle(cx)
        };
        focus_handle.focus(window, cx);
        if !replace_mode {
            // The row is drawn while it goes: once more when it has.
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(SEARCH_ANIM + std::time::Duration::from_millis(20)).await;
                let _ = this.update(cx, |_, cx| cx.notify());
            })
            .detach();
        }
        cx.notify();
    }

    fn prev(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let _ = self.editor.update(cx, |state, cx| {
            _ = state.previous_search_match(cx);
        });
    }

    fn next(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let _ = self.editor.update(cx, |state, cx| {
            _ = state.next_search_match(cx);
        });
    }

    fn replace_next(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.replaceable(cx) {
            self.session.replace_mode = false;
            cx.notify();
            return;
        }

        let replacement = self.replace_input.read(cx).value();
        let _ = self.editor.update(cx, |state, cx| {
            _ = state.replace_current_search_match(&replacement, window, cx);
        });
    }

    fn replace_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.replaceable(cx) {
            self.session.replace_mode = false;
            cx.notify();
            return;
        }

        let replacement = self.replace_input.read(cx).value();
        let _ = self.editor.update(cx, |state, cx| {
            _ = state.replace_all_search_matches(&replacement, window, cx);
        });
    }

    /// A small button of the panel: an icon, its label on hover, lit in
    /// the accent while `on`, quiet while it can do nothing.
    fn tool(
        &self,
        id: &'static str,
        icon: Icon,
        tip: SharedString,
        on: bool,
        enabled: bool,
        size: f32,
        cx: &mut Context<Self>,
        act: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> gpui::AnyElement {
        let theme = cx.theme();
        let lit = theme.primary;
        let ink = if !enabled {
            theme.muted_foreground.opacity(0.45)
        } else if on {
            lit
        } else {
            theme.muted_foreground
        };
        let hover = if on { lit.opacity(0.2) } else { theme.foreground.opacity(0.07) };
        div()
            .id(id)
            .size(px(size))
            .flex_shrink_0()
            .rounded(px(5.))
            .flex()
            .items_center()
            .justify_center()
            .when(on, |d| d.bg(lit.opacity(0.13)))
            .when(enabled, |d| {
                d.cursor_pointer()
                    .hover(move |s| s.bg(hover))
                    .on_click(cx.listener(move |this, _, window, cx| act(this, window, cx)))
            })
            .managed_tooltip(move |window, cx| crate::tooltip::label(tip.clone(), window, cx))
            .child(icon.with_size(px(14.)).text_color(ink))
            .into_any_element()
    }
}

/// A button's label: its words in the window's language, then its keys.
/// (Studio addition.)
fn tip(words: impl std::fmt::Display, keys: &str) -> SharedString {
    format!("{words} ({keys})").into()
}

impl<M: crate::input::overlay::OverlayMode> Focusable for SearchPanel<M> {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.search_input.read(cx).focus_handle(cx)
    }
}

impl<M: crate::input::overlay::OverlayMode> Render for SearchPanel<M> {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let open = self.session.open;
        if !open && !self.session.closing() {
            return Empty.into_any_element();
        }
        // (Studio addition.) The close and the replace row's turn are drawn
        // off their own clocks, so the frames are asked for here.
        if self.session.closing() || self.replace_turn.is_some_and(|(_, at, _)| at.elapsed() < SEARCH_ANIM) {
            window.request_animation_frame();
        }

        let theme = cx.theme().clone();
        let matcher = &self.session.matcher;
        let has_matches = !matcher.is_empty();
        let allow_replace = self.replaceable(cx);
        if !allow_replace {
            self.session.replace_mode = false;
        }
        let replace_mode = self.session.replace_mode;
        let options = self.session.options();
        let empty = self.search_input.read(cx).value().is_empty();
        let narrow = self.width > Pixels::ZERO && self.width < px(ONE_ROW_W);
        let (n, at) = (matcher.len(), matcher.current_match_index() + 1);
        let (count, bad): (SharedString, bool) = if empty {
            ("".into(), false)
        } else if matcher.is_invalid() {
            ("invalid".into(), true)
        } else if n == 0 {
            (say(FindWords::None), true)
        } else {
            (say(FindWords::Place(at, n)), false)
        };

        // The replace row: drawn while it is on, and while it goes.
        let (row_on, row_at, _) =
            self.replace_turn.unwrap_or((replace_mode, Instant::now() - SEARCH_ANIM, 0));
        let row_shown = allow_replace && (replace_mode || (!row_on && row_at.elapsed() < SEARCH_ANIM));
        let turned_at_open = self.replace_turn.is_none();

        // Before each field, in one column: the glass, and the replace
        // row's mark.
        let mark = |icon: Icon| icon.with_size(px(GLASS)).flex_shrink_0().text_color(theme.muted_foreground);
        let plain = |input: &Entity<InputState>| div().flex_1().min_w_0().text_size(px(if cfg!(target_os = "ios") { 16. } else { 13. })).child(Input::new(input).appearance(false).bordered(false));
        let turn = allow_replace.then(|| self.tool("search-replace-toggle", Icon::new(IconName::Replace), tip(t!("Input.Replace"), "⌥⌘F"), replace_mode, true, TOOL, cx, |this, window, cx| this.toggle_replace_mode(window, cx)));
        let mut toggles = Some(
            h_flex()
                .flex_shrink_0()
                .gap(px(2.))
                .child(self.tool("search-case", Icon::new(IconName::CaseSensitive), tip(t!("Input.Match Case"), "⌥⌘C"), !options.case_insensitive, true, TOOL, cx, |this, _, cx| this.toggle_case(cx)))
                .child(self.tool("search-word", Icon::default().path("icons/whole-word.svg"), tip(t!("Input.Whole Word"), "⌥⌘W"), options.whole_word, true, TOOL, cx, |this, _, cx| this.toggle_word(cx)))
                .child(self.tool("search-regex", Icon::default().path("icons/regex.svg"), tip(t!("Input.Regular Expression"), "⌥⌘R"), options.regex, true, TOOL, cx, |this, _, cx| this.toggle_regex(cx)))
                .children(turn),
        );
        let count = (!count.is_empty()).then(|| div().flex_shrink_0().text_size(px(11.5)).text_color(if bad { theme.danger } else { theme.muted_foreground }).child(count));
        let prev = self.tool("search-prev", Icon::new(IconName::ChevronUp), tip(t!("Input.Previous"), "⇧↩"), false, true, TOOL, cx, |this, window, cx| this.prev(window, cx));
        let next = self.tool("search-next", Icon::new(IconName::ChevronDown), tip(t!("Input.Next"), "↩"), false, true, TOOL, cx, |this, window, cx| this.next(window, cx));
        let close = self.tool("search-close", Icon::new(IconName::Close), tip(t!("Input.Close"), "esc"), false, true, TOOL, cx, |this, window, cx| this.hide(window, cx));
        // The row every find bar has; in a narrow pane what this one has
        // more goes under it.
        let mut find_row = h_flex().h(px(ROW_H)).gap(px(GAP)).items_center().child(mark(Icon::new(IconName::Search))).child(plain(&self.search_input));
        let mut meta_row = None;
        if narrow {
            meta_row = Some(h_flex().h(px(META_H)).pb(px(META_H - TOOL)).items_center().pl(px(GLASS + GAP - 4.)).child(toggles.take().unwrap_or_else(h_flex)).child(div().flex_1()).children(count));
        } else {
            find_row = find_row.children(toggles.take()).children(count);
        }
        let find_row = find_row.child(prev).child(next).child(close);

        let replace_row = row_shown.then(|| {
            let row = h_flex()
                .h(px(ROW_H))
                .gap(px(GAP))
                .items_center()
                .border_t_1()
                .border_color(theme.border)
                .child(mark(Icon::new(IconName::Replace)))
                .child(plain(&self.replace_input))
                .child(self.tool("search-replace-one", Icon::new(IconName::Replace), tip(t!("Input.Replace"), "↩"), false, has_matches, TOOL, cx, |this, window, cx| this.replace_next(window, cx)))
                .child(self.tool("search-replace-all", Icon::default().path("icons/replace-all.svg"), tip(t!("Input.Replace All"), "⌘↩"), false, has_matches, TOOL, cx, |this, window, cx| this.replace_all(window, cx)));
            // (Studio addition.) Off the turn's clock on a box with no id:
            // one keyed on the turn gave the field in it a new id as the
            // row began to go, and its state was lost.
            let run = row_at.elapsed().as_secs_f32() / SEARCH_ANIM.as_secs_f32();
            let wrap = div().overflow_hidden().child(row);
            if turned_at_open || (row_on && run >= 1.) {
                wrap
            } else {
                let t = ease_out_cubic(run.min(1.));
                let k = if row_on { t } else { 1. - t };
                wrap.max_h(px(ROW_H * k)).opacity(k)
            }
        });

        let card = v_flex()
            .id("search-panel")
            .occlude()
            .track_focus(&self.focus_handle(cx))
            .key_context(CONTEXT)
            .on_action(cx.listener(Self::on_action_enter))
            .on_action(cx.listener(Self::on_action_escape))
            .on_action(cx.listener(|this, _: &FindNext, window, cx| this.next(window, cx)))
            .on_action(cx.listener(|this, _: &FindPrevious, window, cx| this.prev(window, cx)))
            .on_action(cx.listener(Self::on_action_search))
            .on_action(cx.listener(Self::on_action_tab))
            .on_action(cx.listener(Self::on_action_tab_prev))
            .on_action(cx.listener(Self::on_action_replace))
            .on_action(cx.listener(|this, _: &ToggleMatchCase, _, cx| this.toggle_case(cx)))
            .on_action(cx.listener(|this, _: &ToggleWholeWord, _, cx| this.toggle_word(cx)))
            .on_action(cx.listener(|this, _: &ToggleRegex, _, cx| this.toggle_regex(cx)))
            .font_family(theme.font_family.clone())
            .px(px(10.))
            .rounded(px(if cfg!(target_os = "ios") { 12.5 } else { 10. }))
            .border_1()
            .border_color(theme.border)
            .bg(theme.popover)
            .shadow_sm()
            // Its own height whatever the room the motion gives it, so the
            // height measured is the card's.
            .flex_shrink_0()
            .on_prepaint({
                let view = cx.entity();
                move |bounds, _, cx| {
                    view.update(cx, |r, _| {
                        r.width = bounds.size.width;
                        r.height = bounds.size.height;
                    })
                }
            })
            .child(find_row)
            .children(meta_row)
            .children(replace_row);

        // The panel opens and closes over a moment, the text under it
        // moving with it. The motion is over the card's height as
        // measured, and its room around it: a height guessed over the
        // card's left the close standing still before it moved.
        let rows = 1. + if replace_mode { 1. } else { 0. };
        let guess = 2. + ROW_H * rows + if narrow { META_H } else { 0. };
        let most = TOP + FOOT + if self.height > Pixels::ZERO { f32::from(self.height) } else { guess };
        // (Studio addition.) One id from the panel's opening to the end of
        // its close: keyed on the way it went, its id changed as it began
        // to close, every element in it had a new one, and the chevron's
        // turn played again as it went. The close is drawn off its own
        // clock (`closed_at`).
        let opened = self.session.opened;
        let side = if self.room > Pixels::ZERO && self.room < px(CLOSE) { SIDE_CLOSE } else { SIDE };
        let view = cx.entity();
        let going = (!open).then(|| self.session.closed_at.map_or(1., |at| ease_out_cubic((at.elapsed().as_secs_f32() / SEARCH_ANIM.as_secs_f32()).min(1.))));
        // The room around the card is inside what is cut: on the box
        // that closes, padding is the least it shrinks to, and the close
        // stood still at it before the panel went.
        div()
            .w_full()
            .flex_shrink_0()
            .overflow_hidden()
            .on_prepaint(move |bounds, _, cx| {
                view.update(cx, |r, cx| {
                    if r.room != bounds.size.width {
                        r.room = bounds.size.width;
                        cx.notify();
                    }
                })
            })
            .child(div().w_full().flex_shrink_0().px(px(side)).pt(px(TOP)).pb(px(FOOT)).child(card))
            .with_animation(
                ElementId::Name(format!("search-panel-{opened}").into()),
                Animation::new(SEARCH_ANIM).with_easing(ease_out_cubic),
                move |d, t| {
                    let k = match going {
                        Some(gone) => 1. - gone,
                        None if t >= 1. => return d,
                        None => t,
                    };
                    d.max_h(px(most * k)).opacity(k)
                },
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ropey::Rope;

    #[test]
    fn test_search() {
        let mut matcher = SearchMatcher::new();
        matcher.update(&Rope::from("Hello 世界 this is a Is test string."));
        matcher.update_query("Is", true);

        assert_eq!(matcher.len(), 3);
        let mut matches = matcher.clone();
        assert_eq!(matches.current_match_index(), 0);
        assert_eq!(matches.next(), Some(18..20));
        assert_eq!(matches.next(), Some(23..25));
        assert_eq!(matches.current_match_index(), 2);
        assert_eq!(matches.next(), Some(15..17));
        assert_eq!(matches.current_match_index(), 0);
        assert_eq!(matches.next_back(), Some(23..25));
        assert_eq!(matches.current_match_index(), 2);
        assert_eq!(matches.next_back(), Some(18..20));
        assert_eq!(matches.current_match_index(), 1);
        assert_eq!(matches.next_back(), Some(15..17));
        assert_eq!(matches.current_match_index(), 0);
        assert_eq!(matches.next_back(), Some(23..25));

        matcher.update_query("IS", false);
        assert_eq!(matcher.len(), 0);
        assert_eq!(matcher.next(), None);
        assert_eq!(matcher.next_back(), None);
    }

    #[test]
    fn test_search_label() {
        let mut matcher = SearchMatcher::new();
        matcher.update(&Rope::from("Hello 世界 this is a Is test string."));
        matcher.update_query("Is", true);
        assert_eq!(matcher.label(), "1/3");
        matcher.next();
        assert_eq!(matcher.label(), "2/3");
        matcher.next();
        assert_eq!(matcher.label(), "3/3");
        matcher.next();
        assert_eq!(matcher.label(), "1/3");

        matcher.update_query("IS", false);
        assert_eq!(matcher.label(), "0/0");
    }

    #[test]
    fn test_select_range_start() {
        let mut matcher = SearchMatcher::new();
        matcher.update(&Rope::from(".....aaaaa.....aaaaa.....aaaaa"));
        matcher.update_query("aaaaa", false);
        matcher.update_cursor_by_offset(0);
        assert_eq!(matcher.current_match_index(), 0);

        matcher.update_cursor_by_offset(5);
        assert_eq!(matcher.current_match_index(), 0);

        matcher.update_cursor_by_offset(12);
        assert_eq!(matcher.current_match_index(), 1);

        matcher.update_cursor_by_offset(16);
        assert_eq!(matcher.current_match_index(), 1);

        matcher.update_cursor_by_offset(30);
        assert_eq!(matcher.current_match_index(), 2);

        matcher.update_cursor_by_offset(31);
        assert_eq!(matcher.current_match_index(), 2);
    }

    #[test]
    fn test_next_scroll_direction_returns_down_without_wrap() {
        assert!(matches!(
            next_scroll_direction(0, 1),
            Some(MoveDirection::Down)
        ));
    }

    #[test]
    fn test_next_scroll_direction_returns_none_on_wrap() {
        assert!(next_scroll_direction(2, 0).is_none());
    }

    #[test]
    fn test_next_scroll_direction_returns_none_for_single_match() {
        assert!(next_scroll_direction(0, 0).is_none());
    }

    #[test]
    fn test_prev_scroll_direction_returns_up_without_wrap() {
        assert!(matches!(
            prev_scroll_direction(2, 1),
            Some(MoveDirection::Up)
        ));
    }

    #[test]
    fn test_prev_scroll_direction_returns_none_on_wrap() {
        assert!(prev_scroll_direction(0, 2).is_none());
    }

    #[test]
    fn test_prev_scroll_direction_returns_none_for_single_match() {
        assert!(prev_scroll_direction(0, 0).is_none());
    }
}
