//! The faces the window carries, and which face each place uses.
//!
//! The chrome is the system's face and is never set here. A note is set
//! in three faces of the person's choice, as emaki sets a conversation:
//! its English, which is every script but Chinese, Japanese and Korean
//! (`SERIFS`, `SANS`), its CJK (`CJK`), and its code (`MONOS`), the same
//! faces emaki offers under the same keys, each a font of the machine's
//! instead when the person chooses one (Custom). The two never share a
//! character: a run of text is cut where its writing changes and each
//! stretch set in its own face (`split_cjk`), so an English face with
//! Chinese in it sets none of that Chinese, and a face wanted for both is
//! chosen for both. The app's name (the
//! sidebar's wordmark, About's title card) in Optima where the system
//! has it, else Belleza, a free face with the same flared strokes,
//! carried for Windows and Linux. Each carried face is a static file a
//! weight under the SIL Open Font License, with that license beside the
//! files in `assets/fonts/`: handed a variable font, gpui holds one face
//! of it and draws every bold as regular.

use std::borrow::Cow;

use gpui::{App, SharedString};

/// A face a person may choose: its key in the settings, the name drawn
/// on its tile (a proper name, the same in every language), and the
/// family name the text system knows.
pub struct Face {
    pub key: &'static str,
    pub name: &'static str,
    pub family: &'static str,
}

/// The faces a note's words may be set in, four serifs and four sans
/// serifs, in the order every studio product offers them (Emaki's): the
/// Source pair first in each row, so the two rows begin alike. A new
/// install's is the first tile of all, Source Serif (`NEW_TEXT`), as
/// the first tile is in the CJK row and in code's.
pub const SERIFS: &[Face] = &[
    Face { key: "source-serif", name: "Source Serif", family: "Source Serif 4" },
    Face { key: "literata", name: "Literata", family: "Literata" },
    Face { key: "newsreader", name: "Newsreader", family: "Newsreader" },
    Face { key: "lora", name: "Lora", family: "Lora" },
];

pub const SANS: &[Face] = &[
    Face { key: "source-sans", name: "Source Sans", family: "Source Sans 3" },
    Face { key: "inter", name: "Inter", family: "Inter" },
    Face { key: "plex-sans", name: "IBM Plex Sans", family: "IBM Plex Sans" },
    Face { key: "geist", name: "Geist", family: "Geist" },
];

/// The face a new install's words are set in, and what an unknown key or
/// a custom face put away falls back to: the first tile, as
/// `EditorConfig`'s own default has it.
pub const NEW_TEXT: &str = SERIFS[0].key;

/// The faces code is set in, in the studio's order, JetBrains Mono first
/// and a new install's. The third (`SYSTEM_MONO`) is the system's where
/// it has one worth having: Monaco on a Mac, which is Apple's and is
/// used from the system there, never carried. Elsewhere it is IBM Plex
/// Mono, built in.
pub const MONOS: &[Face] = &[
    Face { key: "jetbrains", name: "JetBrains Mono", family: "JetBrains Mono" },
    Face { key: "geist-mono", name: "Geist Mono", family: "Geist Mono" },
    if cfg!(target_os = "macos") { Face { key: "monaco", name: "Monaco", family: "Monaco" } } else { Face { key: "plex-mono", name: "IBM Plex Mono", family: "IBM Plex Mono" } },
    Face { key: "maple", name: "Maple Mono", family: "Maple Mono" },
];

/// Where the system's place is in `MONOS`.
pub const SYSTEM_MONO: usize = 2;

/// The faces Chinese, Japanese and Korean may be set in, carried: Noto
/// Serif SC and Noto Sans SC (Adobe and Google's Source Han faces, the
/// simplified Chinese subset), and LXGW WenKai, a kai hand. `auto` is
/// none of them by name: Noto Serif SC behind a serif face and Noto
/// Sans SC behind a sans serif or a monospace one.
/// A CJK face's name in its own writing, its tile's sample.
pub fn cjk_native(key: &str) -> Option<&'static str> {
    match key {
        "noto-serif-sc" => Some("思源宋体"),
        "noto-sans-sc" => Some("思源黑体"),
        "wenkai" => Some("霞鹜文楷"),
        _ => None,
    }
}

/// The key that stands for the person's own face in each of the three.
pub const CUSTOM: &str = "custom";

pub const CJK: &[Face] = &[
    Face { key: "auto", name: "Auto", family: "" },
    Face { key: "noto-serif-sc", name: "Noto Serif SC", family: "Noto Serif SC" },
    Face { key: "noto-sans-sc", name: "Noto Sans SC", family: "Noto Sans SC" },
    Face { key: "wenkai", name: "LXGW WenKai", family: "LXGW WenKai" },
];

/// The faces carried in the app: those a new install sets a note in
/// (Source Serif, its Chinese behind it in Noto Serif SC, and JetBrains
/// Mono), the wordmark's Belleza, and IBM Plex Sans, which is gpui's own
/// last face (`.ZedSans`): on an iPhone and an iPad gpui reads none of the
/// system's faces by their names (Optima, Helvetica), and with no face of
/// its fallbacks there it panics at the first word it sets. Every other face on Settings, Font
/// is fetched when its tile is pressed (`onyx_core::faces`) and read from
/// its file from then on (`add_fetched`).
const FACES: &[&[u8]] = &[
    include_bytes!("../assets/fonts/NotoSerifSC-Regular.otf"),
    include_bytes!("../assets/fonts/NotoSerifSC-Bold.otf"),
    include_bytes!("../assets/fonts/Belleza-Regular.ttf"),
    include_bytes!("../assets/fonts/IBMPlexSans-Bold.ttf"),
    include_bytes!("../assets/fonts/IBMPlexSans-Italic.ttf"),
    include_bytes!("../assets/fonts/IBMPlexSans-Regular.ttf"),
    include_bytes!("../assets/fonts/IBMPlexSans-SemiBold.ttf"),
    include_bytes!("../assets/fonts/JetBrainsMono-Medium.ttf"),
    include_bytes!("../assets/fonts/JetBrainsMono-Regular.ttf"),
    include_bytes!("../assets/fonts/JetBrainsMono-SemiBold.ttf"),
    include_bytes!("../assets/fonts/SourceSerif4-Bold.ttf"),
    include_bytes!("../assets/fonts/SourceSerif4-Italic.ttf"),
    include_bytes!("../assets/fonts/SourceSerif4-Regular.ttf"),
    include_bytes!("../assets/fonts/SourceSerif4-SemiBold.ttf"),
];

/// The fetched faces read in, by key: any thread may ask (`ready`).
static FETCHED: std::sync::RwLock<Vec<&'static str>> = std::sync::RwLock::new(Vec::new());

fn fetched(key: &str) -> bool {
    FETCHED.read().unwrap_or_else(|e| e.into_inner()).contains(&key)
}

/// Whether a face can be set: one carried or the system's, or a fetched
/// one whose files are read in. A face chosen and not yet fetched sets
/// its row's first face meanwhile (`text_family`, `mono_family`,
/// `cjk_family`), so its tile is lit and the note set as a new install's.
pub fn ready(key: &str) -> bool {
    onyx_core::faces::pack(key).is_none_or(|p| fetched(p.key))
}

/// A fetched face's files read in: each mapped for as long as the app
/// runs, as the carried ones are in the binary, and handed to the text
/// system and to the PDF's. Does nothing for a face already read in.
pub fn add_fetched(key: &str, cx: &mut App) {
    let Some(pack) = onyx_core::faces::pack(key) else { return };
    if fetched(pack.key) {
        return;
    }
    let faces: Vec<&'static [u8]> = onyx_core::faces::files(pack.key).iter().filter_map(|path| map(path)).collect();
    if faces.is_empty() {
        return;
    }
    #[cfg(not(target_os = "ios"))]
    onyx_core::pdf::carry(&faces);
    if let Err(e) = cx.text_system().add_fonts(faces.into_iter().map(Cow::Borrowed).collect()) {
        eprintln!("onyx: {key} did not load: {e}");
        return;
    }
    FETCHED.write().unwrap_or_else(|e| e.into_inner()).push(pack.key);
}

/// A face's file mapped and never let go: the text system reads it in
/// place, as it reads a carried face, and the system pages in what is
/// drawn. Nothing writes over a fetched face's file (`faces::fetch`).
fn map(path: &std::path::Path) -> Option<&'static [u8]> {
    let file = std::fs::File::open(path).ok()?;
    // SAFETY: the file is Onyx's own and is never written or truncated
    // once it is in its folder; a pack fetched again is a new folder.
    let mapped = unsafe { memmap2::Mmap::map(&file) }.ok()?;
    Some(&Box::leak(Box::new(mapped))[..])
}

/// The family a Chinese face is known by, for a tile: `auto` shows the
/// one a serif or a sans serif note would get.
pub fn cjk_family(key: &str, serif: bool) -> SharedString {
    match CJK.iter().find(|f| f.key == key) {
        Some(f) if !f.family.is_empty() && ready(f.key) => f.family.into(),
        _ if serif => CJK[1].family.into(),
        // Behind a sans serif, Noto Sans SC once fetched, the system's
        // sans serif Chinese till then; on an iPhone and an iPad the
        // carried serif, since gpui there cannot set a face of the
        // system's asked for by name (`FACES`).
        _ if ready(CJK[2].key) => CJK[2].family.into(),
        _ if cfg!(target_os = "ios") => CJK[1].family.into(),
        _ => system_fallbacks(false)[0].into(),
    }
}

/// Whether a family is one of the serifs, carried or the person's own
/// by the look of its name.
pub fn is_serif(family: &str) -> bool {
    SERIFS.iter().any(|f| f.family == family) || family.to_ascii_lowercase().contains("serif") && !family.to_ascii_lowercase().contains("sans")
}

/// The faces Chinese, Japanese and Korean fall back on behind a Latin
/// face, which carries none of their characters: the person's own
/// installed one first when named, then the carried face chosen (or,
/// under `auto`, a serif's behind a serif and a sans serif's behind a
/// sans serif or a monospace face), then the system's faces of that
/// kind for Japanese, Korean and whatever else the carried face lacks,
/// and the system's emoji last. A note set in Source Serif has its
/// Chinese in a serif too and not in the system's sans.
pub fn cjk_fallbacks(family: &str, cjk_key: &str, cjk_custom: &str) -> gpui::FontFallbacks {
    let serif = is_serif(family);
    let mut faces: Vec<String> = Vec::new();
    if !cjk_custom.trim().is_empty() {
        faces.push(cjk_custom.trim().to_string());
    }
    faces.push(cjk_family(cjk_key, serif).to_string());
    faces.extend(system_fallbacks(serif).iter().map(|f| f.to_string()));
    gpui::FontFallbacks::from_fonts(faces)
}

/// The system's faces for what the carried ones lack, and its emoji last.
fn system_fallbacks(serif: bool) -> &'static [&'static str] {
    if cfg!(any(target_os = "macos", target_os = "ios")) {
        if serif { &["Songti SC", "Songti TC", "Hiragino Mincho ProN", "Apple SD Gothic Neo", "Apple Color Emoji"] } else { &["PingFang SC", "PingFang TC", "Hiragino Sans", "Apple SD Gothic Neo", "Apple Color Emoji"] }
    } else if cfg!(target_os = "windows") {
        if serif { &["SimSun", "PMingLiU", "Yu Mincho", "Batang", "Segoe UI Emoji"] } else { &["Microsoft YaHei", "Microsoft JhengHei", "Yu Gothic", "Malgun Gothic", "Segoe UI Emoji"] }
    } else if serif {
        &["Noto Serif CJK SC", "Noto Serif CJK TC", "Noto Serif CJK JP", "Noto Serif CJK KR", "Noto Color Emoji"]
    } else {
        &["Noto Sans CJK SC", "Noto Sans CJK TC", "Noto Sans CJK JP", "Noto Sans CJK KR", "Noto Color Emoji"]
    }
}

#[cfg(not(target_os = "ios"))]
/// How a note is set as a PDF, from the settings: the export sheet's
/// faces where it names one, else the note's, each with its Chinese face
/// behind it as the editor has it, and the accent's light shades.
pub fn pdf_look(cfg: &onyx_core::config::Config) -> onyx_core::pdf::Look {
    let (e, o) = (&cfg.editor, &cfg.pdf);
    let words = if o.face.is_empty() { text_family(&e.text_face, &e.text_custom) } else { text_family(&o.face, "") };
    let code = if o.mono.is_empty() { mono_family(&e.mono_face, &e.mono_custom) } else { mono_family(&o.mono, "") };
    let serif = is_serif(&words);
    let behind = |serif: bool| {
        let own = (!e.cjk_custom.trim().is_empty()).then(|| e.cjk_custom.trim().to_string());
        own.into_iter().chain([cjk_family(&e.cjk_face, serif).to_string()]).collect::<Vec<_>>()
    };
    let accent = crate::look::accent(&cfg.app.accent);
    onyx_core::pdf::Look {
        words: std::iter::once(words.to_string()).chain(behind(serif)).collect(),
        code: std::iter::once(code.to_string()).chain(behind(false)).collect(),
        fallbacks: system_fallbacks(serif).iter().map(|f| f.to_string()).collect(),
        accent: accent.light[0].to_string(),
        link: accent.link[0].to_string(),
    }
}

/// Load the carried faces, and the fetched ones that are here. Called
/// once at start.
pub fn install(cx: &mut App) {
    #[cfg(not(target_os = "ios"))]
    onyx_core::pdf::carry(FACES);
    let faces = FACES.iter().map(|b| Cow::Borrowed(*b)).collect();
    if let Err(e) = cx.text_system().add_fonts(faces) {
        eprintln!("onyx: the carried faces did not load: {e}");
    }
    for key in onyx_core::faces::here() {
        add_fetched(key, cx);
    }
}

/// The family a note's English is set in: the person's own under
/// `custom`, else the face by the settings' key; an unknown key, or
/// Custom with no face, is the first (`NEW_TEXT`).
pub fn text_family(key: &str, custom: &str) -> SharedString {
    if key == CUSTOM && !custom.trim().is_empty() {
        return custom.trim().to_string().into();
    }
    let faces = || SERIFS.iter().chain(SANS);
    faces().find(|f| f.key == key && ready(f.key)).map_or(SERIFS[0].family, |f| f.family).into()
}

/// The family code is set in, the same way; an unknown key is JetBrains Mono.
pub fn mono_family(key: &str, custom: &str) -> SharedString {
    if key == CUSTOM && !custom.trim().is_empty() {
        return custom.trim().to_string().into();
    }
    MONOS.iter().find(|f| f.key == key && ready(f.key)).unwrap_or(&MONOS[0]).family.into()
}

/// The family a note's Chinese, Japanese and Korean are set in: the
/// person's own under `custom`, else the carried face by its key, `auto`
/// a serif's behind a serif English face and a sans serif's otherwise.
pub fn cjk_text_family(key: &str, custom: &str, english: &str) -> SharedString {
    if key == CUSTOM && !custom.trim().is_empty() {
        return custom.trim().to_string().into();
    }
    cjk_family(key, is_serif(english))
}

/// What the CJK face lacks: the system's faces of its kind for Japanese,
/// Korean and the rest, and the system's emoji last.
pub fn cjk_behind(english: &str) -> gpui::FontFallbacks {
    gpui::FontFallbacks::from_fonts(system_fallbacks(is_serif(english)).iter().map(|f| f.to_string()).collect())
}

/// Whether a character is Chinese, Japanese or Korean writing, set in
/// the CJK face: Han in every block, kana, Hangul, Bopomofo, and the
/// punctuation, symbols and full-width forms made for them. Quotes and
/// dashes the scripts share stay in the English face.
pub fn is_cjk(c: char) -> bool {
    matches!(c as u32,
        0x1100..=0x11FF | 0x2E80..=0x2FDF | 0x2FF0..=0x303F | 0x3040..=0x33FF | 0x3400..=0x4DBF | 0x4E00..=0x9FFF
        | 0xA960..=0xA97F | 0xAC00..=0xD7FF | 0xF900..=0xFAFF | 0xFE30..=0xFE4F | 0xFF00..=0xFFEF | 0x20000..=0x3FFFF)
}

/// Runs cut where the writing changes between CJK and the rest, a CJK
/// stretch set in `cjk` at its run's weight and slant, the rest as it
/// was: the English face never sets a CJK character, whatever it holds.
/// `runs` cover `text` byte for byte, as gpui's do.
pub fn split_cjk(text: &str, runs: Vec<gpui::TextRun>, cjk: &SharedString, behind: &Option<gpui::FontFallbacks>) -> Vec<gpui::TextRun> {
    if !text.chars().any(is_cjk) {
        return runs;
    }
    let mut out = Vec::with_capacity(runs.len() + 4);
    let mut at = 0;
    for run in runs {
        let end = (at + run.len).min(text.len());
        let Some(piece) = text.get(at..end) else {
            out.push(run);
            at = end;
            continue;
        };
        let mut from = 0;
        let mut kind: Option<bool> = None;
        for (i, c) in piece.char_indices() {
            let here = is_cjk(c);
            if kind.is_some_and(|k| k != here) {
                out.push(stretch(&run, i - from, kind == Some(true), cjk, behind));
                from = i;
            }
            kind = Some(here);
        }
        if piece.len() > from {
            out.push(stretch(&run, piece.len() - from, kind == Some(true), cjk, behind));
        }
        at = end;
    }
    out
}

thread_local! {
    /// The CJK face a note is set in and the faces behind it, for the
    /// toolkit's fields that show a note's words (its title), which cut
    /// their runs through `split_for_fields`; set with the editors' look.
    static FIELDS_CJK: std::cell::RefCell<(SharedString, Option<gpui::FontFallbacks>)> = std::cell::RefCell::new((SharedString::default(), None));
}

/// The CJK face the fields take from now on.
pub fn set_fields_cjk(family: SharedString, behind: Option<gpui::FontFallbacks>) {
    FIELDS_CJK.with(|f| *f.borrow_mut() = (family, behind));
}

/// A field's line cut as the editor cuts a note's (`split_cjk`), for
/// `InputBaseState::set_split_runs`.
pub fn split_for_fields(text: &str, runs: Vec<gpui::TextRun>) -> Vec<gpui::TextRun> {
    FIELDS_CJK.with(|f| {
        let (family, behind) = &*f.borrow();
        if family.is_empty() { runs } else { split_cjk(text, runs, family, behind) }
    })
}

fn stretch(run: &gpui::TextRun, len: usize, cjk: bool, family: &SharedString, behind: &Option<gpui::FontFallbacks>) -> gpui::TextRun {
    let mut run = run.clone();
    run.len = len;
    if cjk {
        run.font.family = family.clone();
        run.font.fallbacks = behind.clone();
        run.font.features = gpui::FontFeatures::default();
    }
    run
}

/// The app's name's face. Optima has only regular and bold, so the
/// wordmark draws its regular twice half a pixel apart for a weight
/// between (`widgets::wordmark`). Asked of the text system once: listing
/// every installed face takes about a tenth of a second on a Mac with
/// many fonts, and asked at every frame it made every interaction wait
/// that long. On an iPhone and an iPad the system has Optima but gpui
/// cannot set it (`FACES`), and the name came out in gpui's last face.
pub fn wordmark_family(cx: &App) -> SharedString {
    static FAMILY: std::sync::OnceLock<SharedString> = std::sync::OnceLock::new();
    FAMILY
        .get_or_init(|| {
            let names = cx.text_system().all_font_names();
            if cfg!(not(target_os = "ios")) && names.iter().any(|n| n == "Optima") { "Optima".into() } else { "Belleza".into() }
        })
        .clone()
}

// -- the system's faces ------------------------------------------------------

/// The system's font families for the Custom tiles' list (Settings,
/// Fonts): all, those with Chinese, Japanese or Korean, the monospaced,
/// each sorted, and what a CJK family is called in its own writing.
#[derive(Default)]
pub struct Families {
    pub all: Vec<String>,
    pub cjk: Vec<String>,
    pub mono: Vec<String>,
    pub native: std::collections::HashMap<String, String>,
}

/// Which of the three a Custom tile chooses for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Slot {
    English,
    Cjk,
    Mono,
}

impl Families {
    pub fn of(&self, slot: Slot) -> &[String] {
        match slot {
            Slot::English => &self.all,
            Slot::Cjk => &self.cjk,
            Slot::Mono => &self.mono,
        }
    }

    /// A family as the list shows it: its own name and the English one
    /// where it has both, "霞鹜文楷 - LXGW WenKai".
    pub fn shown(&self, family: &str) -> String {
        both_names(self.native.get(family).map(String::as_str), family)
    }

    /// The families whose names, either of them, hold every word typed.
    pub fn matching(&self, slot: Slot, query: &str) -> Vec<String> {
        let words: Vec<String> = query.split_whitespace().map(|w| w.to_lowercase()).collect();
        self.of(slot).iter().filter(|f| {
            let names = format!("{} {}", f.to_lowercase(), self.native.get(*f).map(|n| n.to_lowercase()).unwrap_or_default());
            words.iter().all(|w| names.contains(w))
        }).cloned().collect()
    }
}

pub fn both_names(native: Option<&str>, name: &str) -> String {
    match native {
        Some(n) if n != name => format!("{n} - {name}"),
        _ => name.to_string(),
    }
}

/// Whether a family is one Onyx carries, which its tiles offer already.
fn ours(family: &str) -> bool {
    SERIFS.iter().chain(SANS).chain(MONOS).chain(CJK).any(|f| f.family == family) || family == "Belleza"
}

/// The system's families, read off the main thread: each family's first
/// face asked whether it is monospaced, whether it has 汉, あ or 한, and
/// where it has, what it is called in that writing. A face that cannot be
/// read is left out, not the list.
#[cfg(target_os = "macos")]
pub fn system_families() -> Families {
    use core_text::font_descriptor::SymbolicTraitAccessors as _;
    use core_text::font_descriptor::TraitAccessors as _;
    let Some(faces) = std::panic::catch_unwind(|| core_text::font_collection::create_for_all_families().get_descriptors()).ok().flatten() else { return Families::default() };
    let mut out = Families::default();
    let mut seen = std::collections::HashSet::new();
    for face in faces.iter() {
        let read = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let family = face.family_name();
            if family.starts_with('.') || ours(&family) || seen.contains(&family) {
                return None;
            }
            let mono = face.traits().symbolic_traits().is_monospace();
            let font = core_text::font::new_from_descriptor(&face, 12.);
            let cjk = ['汉', 'あ', '한'].iter().any(|c| {
                let mut unit = [0u16; 2];
                let unit = c.encode_utf16(&mut unit);
                let mut glyphs = [0u16; 2];
                unsafe { font.get_glyphs_for_characters(unit.as_ptr(), glyphs.as_mut_ptr(), unit.len() as isize) }
            });
            let native = if cjk { font.get_font_table(u32::from_be_bytes(*b"name")).and_then(|d| native_of(d.bytes())) } else { None };
            Some((family, mono, cjk, native))
        }));
        let Ok(Some((family, mono, cjk, native))) = read else { continue };
        seen.insert(family.clone());
        if mono {
            out.mono.push(family.clone());
        }
        if cjk {
            out.cjk.push(family.clone());
        }
        if let Some(n) = native {
            out.native.insert(family.clone(), n);
        }
        out.all.push(family);
    }
    for list in [&mut out.all, &mut out.cjk, &mut out.mono] {
        list.sort_by_cached_key(|f| f.to_lowercase());
    }
    out
}

/// Elsewhere every family the text system knows, in each list.
#[cfg(not(target_os = "macos"))]
pub fn system_families_of(names: Vec<String>) -> Families {
    let mut all: Vec<String> = names.into_iter().filter(|f| !f.starts_with('.') && !ours(f)).collect();
    all.sort_by_cached_key(|f| f.to_lowercase());
    all.dedup();
    Families { cjk: all.clone(), mono: all.clone(), all, native: Default::default() }
}

fn u16_at(data: &[u8], at: usize) -> Option<u16> {
    data.get(at..at + 2).map(|b| u16::from_be_bytes([b[0], b[1]]))
}

/// A name of a `name` table by its id, in the first of `langs` it has.
fn name_of(name: &[u8], id: u16, langs: &[u16]) -> Option<String> {
    let (count, strings) = (u16_at(name, 2)? as usize, u16_at(name, 4)? as usize);
    let mut found: Vec<(usize, String)> = Vec::new();
    for ix in 0..count {
        let rec = 6 + ix * 12;
        let (platform, lang, nid) = (u16_at(name, rec)?, u16_at(name, rec + 4)?, u16_at(name, rec + 6)?);
        if nid != id || platform == 1 {
            continue;
        }
        let (len, at) = (u16_at(name, rec + 8)? as usize, strings + u16_at(name, rec + 10)? as usize);
        let Some(raw) = name.get(at..at + len) else { continue };
        let text = String::from_utf16_lossy(&raw.chunks_exact(2).map(|b| u16::from_be_bytes([b[0], b[1]])).collect::<Vec<_>>());
        found.push((langs.iter().position(|l| *l == lang).unwrap_or(langs.len()), text));
    }
    found.into_iter().min_by_key(|(rank, _)| *rank).map(|(_, text)| text)
}

/// What a family is called in Chinese, Japanese or Korean where its file
/// says, the window's language first: none where that is the English.
#[cfg(target_os = "macos")]
fn native_of(name: &[u8]) -> Option<String> {
    const HANS: &[u16] = &[0x804, 0x1004];
    const HANT: &[u16] = &[0x404, 0xC04, 0x1404];
    const JA: &[u16] = &[0x411];
    const KO: &[u16] = &[0x412];
    let order: Vec<u16> = match crate::i18n::lang() {
        "zh-Hant" => [HANT, HANS, JA, KO].concat(),
        "ja" => [JA, HANS, HANT, KO].concat(),
        "ko" => [KO, HANS, HANT, JA].concat(),
        _ => [HANS, HANT, JA, KO].concat(),
    };
    let english = name_of(name, 16, &[0x409]).or_else(|| name_of(name, 1, &[0x409]))?;
    let native = name_of(name, 16, &order).filter(|n| *n != english).or_else(|| name_of(name, 1, &order))?;
    let cjk = native.chars().any(is_cjk);
    (cjk && native != english).then_some(native)
}

// -- code among words: a smaller, lighter cut of the mono face ------------

/// How large code set among words is beside them: the words' size is an anchor, and the code stands a little under it. A monospace face is drawn large on its body, and on its plate it looked larger still: at the words' own size it stood over them (Emaki).
pub const INLINE_SCALE: f32 = 0.9;

/// How much lighter code among words is than the words around it, in the weights' hundreds: a monospace letter is wider than a word's, and at the same weight it read as heavier.
const INLINE_LIGHTER: u16 = 100;

/// What the smaller cut of a monospace family is called after its name.
const INLINE_SUFFIX: &str = " Inline";

/// The cuts made so far, by their family's name.
static INLINE: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

/// The family code among words is set in for the mono family `family`: its smaller cut once made (`cut_mono`), else none, and the code is set in the family itself.
pub fn inline_family(family: &str) -> Option<SharedString> {
    let name = format!("{family}{INLINE_SUFFIX}");
    INLINE.lock().unwrap_or_else(|p| p.into_inner()).iter().any(|n| *n == name).then(|| name.into())
}

fn u32_at(data: &[u8], at: usize) -> Option<u32> {
    data.get(at..at + 4).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
}

/// The tables of the face whose directory starts at `dir`, by tag.
fn tables_at(font: &[u8], dir: usize) -> Option<Vec<([u8; 4], Vec<u8>)>> {
    let count = u16_at(font, dir + 4)? as usize;
    let mut tables = Vec::with_capacity(count);
    for ix in 0..count {
        let rec = dir + 12 + ix * 16;
        let tag: [u8; 4] = font.get(rec..rec + 4)?.try_into().ok()?;
        let (at, len) = (u32_at(font, rec + 8)? as usize, u32_at(font, rec + 12)? as usize);
        tables.push((tag, font.get(at..at.checked_add(len)?)?.to_vec()));
    }
    Some(tables)
}

/// A font file of one face made of `tables`, under the header `head` (a face's first twelve bytes), each table's sum and the file's set as a font file must have them.
fn font_of(head: &[u8], tables: &mut [([u8; 4], Vec<u8>)]) -> Option<Vec<u8>> {
    let sum = |data: &[u8]| {
        data.chunks(4).fold(0u32, |sum, chunk| {
            let mut word = [0u8; 4];
            word[..chunk.len()].copy_from_slice(chunk);
            sum.wrapping_add(u32::from_be_bytes(word))
        })
    };
    for (tag, data) in tables.iter_mut() {
        if tag == b"head" {
            // The file's own sum, set once the file is whole.
            data.get_mut(8..12)?.copy_from_slice(&[0; 4]);
        }
    }
    let mut out = head.get(..12)?.to_vec();
    let mut body = Vec::new();
    let mut head_at = None;
    for (tag, data) in tables.iter() {
        let at = 12 + tables.len() * 16 + body.len();
        if tag == b"head" {
            head_at = Some(at);
        }
        out.extend_from_slice(tag);
        out.extend_from_slice(&sum(data).to_be_bytes());
        out.extend_from_slice(&(at as u32).to_be_bytes());
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        body.extend_from_slice(data);
        body.resize(body.len().next_multiple_of(4), 0);
    }
    out.extend_from_slice(&body);
    let adjust = 0xB1B0_AFBAu32.wrapping_sub(sum(&out));
    let head_at = head_at?;
    out.get_mut(head_at + 8..head_at + 12)?.copy_from_slice(&adjust.to_be_bytes());
    Some(out)
}

/// `word` set into a face's name before its style's part (`Font-Bold`), or after it where it has none.
fn tight_before_style(text: &str, word: &str) -> String {
    match text.find('-') {
        Some(at) => format!("{}{word}{}", &text[..at], &text[at..]),
        None => format!("{text}{word}"),
    }
}

/// A `name` table with the names `edit` gives in place of theirs: it gets each record's id and text, and answers with a new text or None to keep it.
fn renamed(name: &[u8], edit: impl Fn(u16, &str) -> Option<String>) -> Option<Vec<u8>> {
    let (count, strings) = (u16_at(name, 2)? as usize, u16_at(name, 4)? as usize);
    let mut records = Vec::with_capacity(count);
    let mut storage: Vec<u8> = Vec::new();
    for ix in 0..count {
        let rec = 6 + ix * 12;
        let (platform, id) = (u16_at(name, rec)?, u16_at(name, rec + 6)?);
        let (len, at) = (u16_at(name, rec + 8)? as usize, strings + u16_at(name, rec + 10)? as usize);
        let raw = name.get(at..at + len)?;
        // Unicode and Windows names are UTF-16, a Mac's one byte a letter.
        let wide = platform != 1;
        let text: String = if wide { String::from_utf16_lossy(&raw.chunks_exact(2).map(|b| u16::from_be_bytes([b[0], b[1]])).collect::<Vec<_>>()) } else { raw.iter().map(|b| *b as char).collect() };
        let text = edit(id, &text).unwrap_or(text);
        let bytes: Vec<u8> = if wide { text.encode_utf16().flat_map(|u| u.to_be_bytes()).collect() } else { text.chars().map(|c| if (c as u32) < 256 { c as u8 } else { b'?' }).collect() };
        records.push((name.get(rec..rec + 8)?.to_vec(), bytes.len() as u16, storage.len() as u16));
        storage.extend_from_slice(&bytes);
    }
    // Format 0: the language tags of format 1 are not carried over.
    let mut out = Vec::new();
    out.extend_from_slice(&0u16.to_be_bytes());
    out.extend_from_slice(&(count as u16).to_be_bytes());
    out.extend_from_slice(&((6 + count * 12) as u16).to_be_bytes());
    for (head, len, at) in records {
        out.extend_from_slice(&head);
        out.extend_from_slice(&len.to_be_bytes());
        out.extend_from_slice(&at.to_be_bytes());
    }
    out.extend_from_slice(&storage);
    Some(out)
}

/// A font file again as a face of `family`, drawn `scale` times as large at any size and `INLINE_LIGHTER` lighter: what `size-adjust` does to a face in a style sheet, and a step down its weights. A paragraph is laid out at one size, so code among words can be smaller only by being another face.
///
/// The size is the file's own word: its glyphs are in units, and `unitsPerEm` in `head` says how many make the size asked for. More units to the em and everything in the file is that much smaller, advances and line metrics with the outlines. The weight is the one `OS/2` names, raised a step, so a family's light face is the cut's regular and its regular the cut's medium: asked for at the words' weight, the cut answers with the face a step under it. None for a file that is not a TrueType font read whole.
fn inline_cut(font: &[u8], scale: f32, family: &str) -> Option<Vec<u8>> {
    if !matches!(u32_at(font, 0)?, 0x0001_0000 | 0x7472_7565) {
        return None;
    }
    let mut tables = tables_at(font, 0)?;
    let tight = INLINE_SUFFIX.replace(' ', "");
    for (tag, data) in tables.iter_mut() {
        match &*tag {
            b"head" => {
                let units = (u16_at(data, 18)? as f32 / scale).round().clamp(16., 16384.) as u16;
                data.get_mut(18..20)?.copy_from_slice(&units.to_be_bytes());
            }
            b"OS/2" => {
                let weight = (u16_at(data, 4)? + INLINE_LIGHTER).min(1000);
                data.get_mut(4..6)?.copy_from_slice(&weight.to_be_bytes());
            }
            b"name" => {
                *data = renamed(data, |id, text| match id {
                    // The family, the typographic family, the WWS family.
                    1 | 16 | 21 => Some(family.to_string()),
                    // The full, PostScript and unique names, and a variable
                    // font's prefix: before the style's part where there is
                    // one, so no two faces of the window share one.
                    3 | 4 | 6 | 25 => Some(tight_before_style(text, &tight)),
                    _ => None,
                })?
            }
            _ => {}
        }
    }
    font_of(font.get(..12)?, &mut tables)
}

/// One table of the face whose directory starts at `dir`, where it lies in the file.
fn table_in<'a>(font: &'a [u8], dir: usize, tag: &[u8; 4]) -> Option<&'a [u8]> {
    let count = u16_at(font, dir + 4)? as usize;
    let rec = (0..count).map(|ix| dir + 12 + ix * 16).find(|&rec| font.get(rec..rec + 4) == Some(&tag[..]))?;
    let (at, len) = (u32_at(font, rec + 8)? as usize, u32_at(font, rec + 12)? as usize);
    font.get(at..at.checked_add(len)?)
}

/// The family a carried face's file says it is, read where the file lies: a face of Chinese is 8 to 26 MB, and the family is asked of every face carried.
fn family_of(font: &[u8]) -> Option<String> {
    let name = table_in(font, 0, b"name")?;
    name_of(name, 16, &[0x409]).or_else(|| name_of(name, 1, &[0x409]))
}

/// The smaller cut of the monospace family in use (`inline_cut`), for code among words, made once and only for the family the note sets code in: every face of a carried family, or the system's face of it from its file. A face whose file is not a TrueType font read whole (a collection, a CFF face) has none, and code among words is set in the face itself at the words' size.
pub fn cut_mono(family: &str, cx: &mut App) {
    let name = format!("{family}{INLINE_SUFFIX}");
    if family.is_empty() || inline_family(family).is_some() {
        return;
    }
    let carried: Vec<Cow<'static, [u8]>> = FACES.iter().filter(|font| family_of(font).as_deref() == Some(family)).filter_map(|font| inline_cut(font, INLINE_SCALE, &name)).map(Cow::Owned).collect();
    let cuts = if carried.is_empty() {
        let Some(cut) = system_font_file(family).and_then(|bytes| inline_cut(&bytes, INLINE_SCALE, &name)) else { return };
        vec![Cow::Owned(cut)]
    } else {
        carried
    };
    if cx.text_system().add_fonts(cuts).is_ok() && cx.text_system().all_font_names().contains(&name) {
        INLINE.lock().unwrap_or_else(|p| p.into_inner()).push(name);
    }
}

/// The file a face of the system's regular cut is in.
#[cfg(target_os = "macos")]
fn system_font_file(family: &str) -> Option<Vec<u8>> {
    use core_text::font_descriptor::TraitAccessors as _;
    let found = std::panic::catch_unwind(|| {
        let faces = core_text::font_collection::create_for_family(family)?.get_descriptors()?;
        let paths: Vec<std::path::PathBuf> = faces.iter().filter_map(|d| d.font_path()).collect();
        // The upright one at the regular weight, where the family says.
        faces.iter().find(|d| d.traits().symbolic_traits() & (core_text::font_descriptor::kCTFontBoldTrait | core_text::font_descriptor::kCTFontItalicTrait) == 0).and_then(|d| d.font_path()).or_else(|| paths.first().cloned())
    });
    std::fs::read(found.ok().flatten()?).ok()
}

#[cfg(not(target_os = "macos"))]
fn system_font_file(_: &str) -> Option<Vec<u8>> {
    None
}

#[cfg(test)]
mod tests {
    // Named, not `super::*`: gpui's glob is not here, but keep it plain.
    use super::{is_cjk, split_cjk};
    use gpui::{black, Font, SharedString, TextRun};

    fn run(len: usize, family: &str) -> TextRun {
        TextRun { len, font: Font { family: family.to_string().into(), ..gpui::font("x") }, color: black(), background_color: None, underline: None, strikethrough: None }
    }

    /// A cut is the face drawn smaller and a step lighter, under its own family's name.
    #[test]
    fn a_cut_is_smaller_lighter_and_named_apart() {
        let font = super::FACES.iter().find(|f| super::family_of(f).as_deref() == Some("JetBrains Mono")).expect("JetBrains Mono is carried");
        let cut = super::inline_cut(font, super::INLINE_SCALE, "JetBrains Mono Inline").expect("a TrueType face");
        let table = |f: &[u8], tag: &[u8; 4]| super::table_in(f, 0, tag).unwrap().to_vec();
        let units = |f: &[u8]| super::u16_at(&table(f, b"head"), 18).unwrap() as f32;
        let weight = |f: &[u8]| super::u16_at(&table(f, b"OS/2"), 4).unwrap();
        assert_eq!(units(&cut), (units(font) / super::INLINE_SCALE).round());
        assert_eq!(weight(&cut), weight(font) + 100);
        assert_eq!(super::family_of(&cut).as_deref(), Some("JetBrains Mono Inline"));
    }

    #[test]
    fn english_and_cjk_take_their_own_faces() {
        assert!(is_cjk('汉') && is_cjk('あ') && is_cjk('한') && is_cjk('，') && is_cjk('。'));
        assert!(!is_cjk('a') && !is_cjk('“') && !is_cjk('—') && !is_cjk(' '));
        let text = "Hello 世界, ok";
        let cjk: SharedString = "LXGW WenKai".into();
        let out = split_cjk(text, vec![run(text.len(), "Inter")], &cjk, &None);
        let pieces: Vec<(usize, String)> = out.iter().map(|r| (r.len, r.font.family.to_string())).collect();
        assert_eq!(pieces, vec![(6, "Inter".into()), (6, "LXGW WenKai".into()), (4, "Inter".into())]);
        assert_eq!(out.iter().map(|r| r.len).sum::<usize>(), text.len());
        // Bold stays bold across the cut.
        let mut bold = run(text.len(), "Inter");
        bold.font.weight = gpui::FontWeight::BOLD;
        assert!(split_cjk(text, vec![bold], &cjk, &None).iter().all(|r| r.font.weight == gpui::FontWeight::BOLD));
    }
}
