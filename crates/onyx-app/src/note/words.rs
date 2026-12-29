//! What a note is set in and written with, the same whichever editor is
//! behind it: the faces and sizes, the aids, and a file
//! carried to a note.

use std::path::PathBuf;

use gpui::*;
use gpui_component::ActiveTheme as _;

/// The faces and size a note is set in, from the settings.
#[derive(Clone, PartialEq)]
pub struct Look {
    pub text_family: SharedString,
    pub mono_family: SharedString,
    /// Code's face among words, where it is not `mono_family`: a smaller,
    /// lighter cut of it (`fonts::cut_mono`), so code stands no larger or
    /// heavier than the words around it.
    pub inline_family: Option<SharedString>,
    pub text_px: f32,
    /// Code's size: a block, a span, a table, a note as written.
    pub mono_px: f32,
    /// The faces behind each, for the characters it lacks (`fonts::cjk_fallbacks`).
    pub text_fallbacks: Option<FontFallbacks>,
    pub mono_fallbacks: Option<FontFallbacks>,
    /// The face Chinese, Japanese and Korean are set in, wherever they
    /// stand, and the faces behind it (`fonts::split_cjk`).
    pub cjk_family: SharedString,
    pub cjk_fallbacks: Option<FontFallbacks>,
}

impl Default for Look {
    fn default() -> Self {
        Self { text_family: "Source Serif 4".into(), mono_family: "JetBrains Mono".into(), inline_family: None, text_px: 16., mono_px: 14., text_fallbacks: None, mono_fallbacks: None, cjk_family: "Noto Serif SC".into(), cjk_fallbacks: None }
    }
}

impl Look {
    /// The face a note's words are set in, with the faces behind it: for
    /// words outside a note that are set as its words are (a page's
    /// greeting), so their Chinese is in the note's CJK face and not the
    /// system's.
    pub fn words(&self) -> Font {
        Font { family: self.text_family.clone(), features: FontFeatures::default(), fallbacks: self.text_fallbacks.clone(), weight: FontWeight::NORMAL, style: FontStyle::Normal }
    }

    /// Words set as a note's are, in `ink`: the English face, and each
    /// stretch of Chinese, Japanese or Korean in the CJK face chosen
    /// (`fonts::split_cjk`), as the editor cuts a line. Named only as a
    /// fallback behind the English face, the CJK face was never found:
    /// the system looks a fallback up among its own faces, not the app's,
    /// so a page's greeting took the system's Chinese whatever was chosen,
    /// and on an iPad Hiragino's, with 仓库 from yet another face.
    pub fn styled(&self, text: impl Into<SharedString>, ink: Hsla) -> StyledText {
        self.styled_at(text, ink, FontWeight::NORMAL)
    }

    /// `styled` at a weight: a locked note's name, bold.
    pub fn styled_at(&self, text: impl Into<SharedString>, ink: Hsla, weight: FontWeight) -> StyledText {
        let text: SharedString = text.into();
        let run = TextRun { len: text.len(), font: Font { weight, ..self.words() }, color: ink, background_color: None, underline: None, strikethrough: None };
        let runs = crate::fonts::split_cjk(&text, vec![run], &self.cjk_family, &self.cjk_fallbacks);
        StyledText::new(text).with_runs(runs)
    }
}

/// What the settings ask of a note's writing: the language it is in,
/// whether its spelling and grammar are marked, and whether a sentence
/// gets its capital as it is typed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Aids {
    pub language: String,
    pub check: bool,
    pub capitals: bool,
}

impl Aids {
    pub fn of(cfg: &onyx_core::config::EditorConfig) -> Self {
        Self { language: file_core::check::choice(&cfg.check_language).into(), check: cfg.check_writing, capitals: cfg.auto_capitalize }
    }
}

/// A file of the vault's assets on its way from the sidebar: dropped on
/// the page, the note links to it there.
#[derive(Clone)]
pub struct AssetDrag(pub PathBuf, pub SharedString);

impl Render for AssetDrag {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        div()
            .px(px(10.))
            .h(px(28.))
            .flex()
            .items_center()
            .rounded(px(8.))
            .bg(theme.popover)
            .border_1()
            .border_color(theme.border)
            .shadow_md()
            .text_size(px(12.5))
            .text_color(theme.foreground)
            .child(self.1.clone())
    }
}
