//! The top of a note set small, as the note itself is: its headings, lists,
//! tasks, quotes, tables and code, the code in its language's colors
//! (`onyx_core::sheet`). A sheet and a card of the vault's page are set by it.

use std::hash::{DefaultHasher, Hash as _, Hasher as _};

use gpui_component::highlighter::SyntaxHighlighter;
use onyx_core::sheet::{Block, Kind, Mark, Span};

use super::*;

/// The code colored so far, by its language, its words and the appearance:
/// each worked out once, off the window's thread, since a grammar is slow to
/// make ready.
#[derive(Default)]
struct Codes(HashMap<u64, Option<Arc<Colors>>>);

type Colors = Vec<(Range<usize>, Hsla)>;

impl Global for Codes {}

/// Past this many they are let go of, and those in sight colored again.
const CODES: usize = 240;

/// A code's colors, none until they are there: it stands in one ink till then.
fn colors(lang: &str, code: &str, cx: &mut App) -> Option<Arc<Colors>> {
    if lang.is_empty() || code.is_empty() {
        return None;
    }
    let inks = cx.theme().highlight_theme.clone();
    let mut h = DefaultHasher::new();
    (lang, code, Arc::as_ptr(&inks) as usize).hash(&mut h);
    let key = h.finish();
    let codes = cx.default_global::<Codes>();
    if let Some(had) = codes.0.get(&key) {
        return had.clone();
    }
    if codes.0.len() >= CODES {
        codes.0.clear();
    }
    codes.0.insert(key, None);
    let (lang, code) = (lang.to_lowercase(), code.to_string());
    let work = cx.background_spawn(async move {
        // The grammars are others' work: one that fails leaves the code plain.
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let mut read = SyntaxHighlighter::new(&lang);
            read.update(None, &ropey::Rope::from_str(&code), None);
            read.styles(&(0..code.len()), inks.as_ref()).into_iter().filter_map(|(range, look)| Some((range, look.color?))).filter(|(r, _)| r.start < r.end && code.is_char_boundary(r.start) && code.is_char_boundary(r.end)).collect::<Colors>()
        }))
        .unwrap_or_default()
    });
    cx.spawn(async move |cx| {
        let done = work.await;
        if !done.is_empty() {
            cx.update(|cx| {
                cx.default_global::<Codes>().0.insert(key, Some(Arc::new(done)));
                cx.refresh_windows();
            });
        }
    })
    .detach();
    None
}

/// What a sheet is set in: its faces, and the size and line of its words.
pub(super) struct Hand<'a> {
    pub look: &'a Look,
    pub theme: &'a Theme,
    pub words: Line,
}

impl Hand<'_> {
    fn ink(&self) -> Hsla {
        self.theme.foreground.opacity(if self.theme.mode.is_dark() { 0.78 } else { 0.76 })
    }

    fn mono(&self) -> Font {
        Font { family: self.look.mono_family.clone(), features: FontFeatures::default(), fallbacks: self.look.mono_fallbacks.clone(), weight: FontWeight::NORMAL, style: FontStyle::Normal }
    }

    /// Spans as one run of words, each in its own look.
    fn set(&self, spans: &[Span], ink: Hsla, weight: FontWeight, struck: bool) -> StyledText {
        let theme = self.theme;
        let text: String = spans.iter().map(|s| s.text.as_str()).collect();
        let runs = spans
            .iter()
            .map(|s| {
                let face = if s.code { self.mono() } else { self.look.words() };
                let ink = if s.link { theme.link } else { ink };
                let wash = if s.code { Some(theme.muted) } else { s.marked.then(|| theme.warning.opacity(0.28)) };
                TextRun {
                    len: s.text.len(),
                    font: Font { weight: if s.bold { FontWeight::BOLD } else { weight }, style: if s.italic { FontStyle::Italic } else { FontStyle::Normal }, ..face },
                    color: ink,
                    background_color: wash,
                    underline: None,
                    strikethrough: (s.struck || struck).then(|| StrikethroughStyle { thickness: px(1.), color: Some(ink) }),
                }
            })
            .collect();
        let runs = crate::fonts::split_cjk(&text, runs, &self.look.cjk_family, &self.look.cjk_fallbacks);
        StyledText::new(text).with_runs(runs)
    }

    fn line(&self, spans: &[Span], k: f32, ink: Hsla, weight: FontWeight, struck: bool) -> Div {
        div().min_w_0().text_size(px(self.words.0 * k)).line_height(px((self.words.1 * k).round())).child(self.set(spans, ink, weight, struck))
    }

    /// The blocks one under the other, with the room a note has between them.
    pub fn blocks(&self, blocks: &[Block], cx: &mut App) -> Vec<AnyElement> {
        let mut out = Vec::with_capacity(blocks.len());
        let mut was: Option<&Block> = None;
        for block in blocks {
            let item = |b: &Block| matches!(b, Block::Words(Kind::Item(..), _));
            let over = match block {
                Block::Words(Kind::Heading(_), _) if was.is_some() => 0.62,
                b if item(b) && was.is_some_and(item) => 0.12,
                _ if was.is_some_and(|b| matches!(b, Block::Words(Kind::Heading(_), _))) => 0.2,
                _ => 0.42,
            };
            was = Some(block);
            let drawn = self.block(block, cx);
            out.push(div().flex_shrink_0().w_full().mt(px((over * self.words.1).round())).child(drawn).into_any_element());
        }
        out
    }

    fn block(&self, block: &Block, cx: &mut App) -> AnyElement {
        let (theme, Line(size, line)) = (self.theme, self.words);
        let (ink, quiet) = (self.ink(), theme.muted_foreground);
        match block {
            Block::Words(Kind::Heading(level), spans) => {
                let k = [1.24, 1.16, 1.08][(*level as usize).clamp(1, 3) - 1];
                self.line(spans, k, theme.foreground, FontWeight::BOLD, false).into_any_element()
            }
            Block::Words(Kind::Item(deep, mark), spans) => {
                let done = *mark == Some(Mark::Task(true));
                let slot = (size * 1.35).round();
                let mark = match mark {
                    None => None,
                    Some(Mark::Dot) => Some(div().size(px((size / 3.2).round())).rounded_full().bg(quiet).into_any_element()),
                    Some(Mark::Number(n)) => Some(div().text_size(px(size)).line_height(px(line)).text_color(quiet).child(format!("{n}.")).into_any_element()),
                    Some(Mark::Task(done)) => {
                        let side = (size * 0.92).round();
                        Some(
                            div()
                                .size(px(side))
                                .rounded(px(3.))
                                .flex()
                                .items_center()
                                .justify_center()
                                .map(|d| if *done { d.bg(theme.primary).child(Icon::default().path("icons/check.svg").with_size(px(side - 2.)).text_color(theme.primary_foreground)) } else { d.border_1().border_color(quiet.opacity(0.7)) })
                                .into_any_element(),
                        )
                    }
                };
                h_flex()
                    .items_start()
                    .pl(px(*deep as f32 * slot))
                    .child(h_flex().w(px(slot)).h(px(line)).flex_shrink_0().children(mark))
                    .child(self.line(spans, 1., if done { quiet } else { ink }, FontWeight::NORMAL, done).flex_1())
                    .into_any_element()
            }
            Block::Words(Kind::Quote, spans) => h_flex().items_stretch().gap(px((size * 0.65).round())).child(div().w(px(2.)).flex_shrink_0().rounded(px(1.)).bg(theme.primary)).child(self.line(spans, 1., quiet, FontWeight::NORMAL, false).flex_1()).into_any_element(),
            Block::Words(Kind::Plain, spans) => self.line(spans, 1., ink, FontWeight::NORMAL, false).into_any_element(),
            Block::Rule => div().my(px(2.)).h(px(1.)).w_full().bg(rule(theme)).into_any_element(),
            Block::Picture(_) => div().into_any_element(),
            Block::Code(lang, code) => {
                let colors = colors(lang, code, cx);
                let small = (size * 0.875 * 2.).round() / 2.;
                let mut at = 0;
                let lines = code.split('\n').map(|text| {
                    let from = at;
                    at += text.len() + 1;
                    self.code_line(text, from, colors.as_deref(), ink)
                });
                let lines: Vec<AnyElement> = lines.map(|words| div().h(px((small * 1.55).round())).whitespace_nowrap().child(words).into_any_element()).collect();
                // A line longer than the plate goes on past its edge, as a page of code does in a narrow window.
                div().w_full().overflow_hidden().rounded(px(5.)).bg(theme.muted).px(px((size * 0.65).round())).py(px((size * 0.5).round())).text_size(px(small)).line_height(px((small * 1.55).round())).children(lines).into_any_element()
            }
            Block::Table(rows) => {
                let edge = rule(theme);
                let across = rows.iter().map(Vec::len).max().unwrap_or(1);
                let small = (size * 0.92 * 2.).round() / 2.;
                let rows = rows.iter().enumerate().map(|(n, row)| {
                    let cells = (0..across).map(|c| {
                        let words = row.get(c).map(|spans| self.set(spans, if n == 0 { theme.foreground } else { ink }, if n == 0 { FontWeight::BOLD } else { FontWeight::NORMAL }, false));
                        div().flex_1().min_w_0().h_full().px(px((size * 0.5).round())).when(c > 0, |d| d.border_l_1().border_color(edge)).child(div().w_full().truncate().children(words))
                    });
                    h_flex().h(px(line + 1.)).items_stretch().when(n == 0, |d| d.bg(theme.muted).rounded_t(px(4.))).when(n > 0, |d| d.border_t_1().border_color(edge)).children(cells)
                });
                v_flex().w_full().overflow_hidden().rounded(px(5.)).border_1().border_color(edge).text_size(px(small)).line_height(px(line)).children(rows).into_any_element()
            }
        }
    }

    /// A line of code in the colors of the whole it stands in, from a byte of it.
    fn code_line(&self, text: &str, from: usize, colors: Option<&Colors>, ink: Hsla) -> StyledText {
        let face = self.mono();
        let run = |len: usize, color: Hsla| TextRun { len, font: face.clone(), color, background_color: None, underline: None, strikethrough: None };
        let (mut runs, mut at) = (Vec::new(), 0);
        for (range, color) in colors.into_iter().flatten() {
            let (a, b) = (range.start.max(from + at) - from, range.end.min(from + text.len()).saturating_sub(from));
            if a >= b {
                continue;
            }
            if a > at {
                runs.push(run(a - at, ink));
            }
            runs.push(run(b - a, *color));
            at = b;
        }
        if at < text.len() {
            runs.push(run(text.len() - at, ink));
        }
        let runs = crate::fonts::split_cjk(text, runs, &self.look.cjk_family, &self.look.cjk_fallbacks);
        StyledText::new(text.to_string()).with_runs(runs)
    }
}
