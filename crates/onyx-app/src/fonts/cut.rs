//! Code among words on an iPhone and an iPad: a smaller, lighter cut of the
//! mono face. A computer's is the studio's (`file_view::fonts`); there this is
//! built for its test alone.

use super::*;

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
    /// A cut is the face drawn smaller and a step lighter, under its own family's name.
    #[test]
    fn a_cut_is_smaller_lighter_and_named_apart() {
        let font = crate::fonts::FACES.iter().find(|f| super::family_of(f).as_deref() == Some("JetBrains Mono")).expect("JetBrains Mono is carried");
        let cut = super::inline_cut(font, super::INLINE_SCALE, "JetBrains Mono Inline").expect("a TrueType face");
        let table = |f: &[u8], tag: &[u8; 4]| super::table_in(f, 0, tag).unwrap().to_vec();
        let units = |f: &[u8]| super::u16_at(&table(f, b"head"), 18).unwrap() as f32;
        let weight = |f: &[u8]| super::u16_at(&table(f, b"OS/2"), 4).unwrap();
        assert_eq!(units(&cut), (units(font) / super::INLINE_SCALE).round());
        assert_eq!(weight(&cut), weight(font) + 100);
        assert_eq!(super::family_of(&cut).as_deref(), Some("JetBrains Mono Inline"));
    }
}
