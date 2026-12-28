//! A note's first words, for its card on the vault's page of an iPhone and an
//! iPad: what is read of it, with none of its marks.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::vault;
use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};

/// How much of a note is read for them, in bytes, and how many letters are
/// enough for a card.
const READ: usize = 6000;
const ENOUGH: usize = 200;
/// How many are enough for a sheet, whose lines are the note's own.
const SHEET: usize = 420;

/// The words `text` begins with, on one line: its header, its pictures, its
/// code and its HTML passed over, and a first heading that is only the note's
/// `name` again.
pub fn words(text: &str, name: &str) -> String {
    taken(text, name, ENOUGH, false, part)
}

/// The same with each paragraph, item and row of a table on a line of its own,
/// and its code, as a sheet of paper has them.
pub fn lines(text: &str, name: &str) -> String {
    taken(text, name, SHEET, true, |out| {
        out.truncate(out.trim_end().len());
        if !out.is_empty() {
            out.push('\n');
        }
    })
}

/// What a note says, up to `enough` letters, with `ends` at the end of each of
/// its lines, and its `code` where that is asked for.
fn taken(text: &str, name: &str, enough: usize, code: bool, ends: fn(&mut String)) -> String {
    let mut end = text.len().min(READ);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    let mut out = String::new();
    // Where the first heading began, while it is read.
    let mut heading = None;
    let mut first = true;
    // Inside something of which no words are taken.
    let mut hidden = 0;
    let options = Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS | Options::ENABLE_WIKILINKS | Options::ENABLE_FOOTNOTES | Options::ENABLE_YAML_STYLE_METADATA_BLOCKS;
    // Whether a quote's first words are next.
    let mut quote: Option<()> = None;
    for event in pulldown_cmark::TextMergeStream::new(Parser::new_ext(&text[..end], options)) {
        match event {
            Event::Start(tag) => {
                match tag {
                    Tag::CodeBlock(_) if code => {}
                    Tag::Image { .. } | Tag::CodeBlock(_) | Tag::HtmlBlock | Tag::MetadataBlock(_) | Tag::FootnoteDefinition(_) => hidden += 1,
                    Tag::BlockQuote(_) => quote = Some(()),
                    Tag::Heading { .. } if first => heading = Some(out.len()),
                    _ => {}
                }
            }
            Event::End(tag) => {
                match tag {
                    TagEnd::CodeBlock if code => ends(&mut out),
                    TagEnd::Image | TagEnd::CodeBlock | TagEnd::HtmlBlock | TagEnd::MetadataBlock(_) | TagEnd::FootnoteDefinition => hidden -= 1,
                    TagEnd::Heading(_) => {
                        if let Some(from) = heading.take() {
                            first = false;
                            if out[from..].trim() == name.trim() {
                                out.truncate(from);
                            }
                        }
                    }
                    _ => {}
                }
                if matches!(tag, TagEnd::Paragraph | TagEnd::Heading(_) | TagEnd::Item | TagEnd::TableRow | TagEnd::TableHead) {
                    ends(&mut out);
                } else if tag == TagEnd::TableCell && !out.ends_with(' ') {
                    out.push(' ');
                }
            }
            // A callout's mark, whose title is among the words and whose kind is not.
            Event::Text(words) if hidden == 0 && quote.take().is_some() && words.starts_with("[!") && words.contains(']') => out.push_str(words.split_once(']').map_or("", |(_, title)| title.trim_start_matches(['-', '+']).trim_start())),
            Event::Text(words) | Event::Code(words) if hidden == 0 => out.push_str(&words.replace("==", "")),
            Event::SoftBreak | Event::HardBreak if hidden == 0 => ends(&mut out),
            _ => {}
        }
        if heading.is_none() && out.chars().count() >= enough {
            break;
        }
    }
    out.trim().chars().take(enough).collect()
}

/// The first picture a note shows, a file of the vault: `files` are those,
/// asked for where the link does not say its place. A drawing (SVG) is passed
/// over: it is made of lines for one ground.
pub fn picture(root: &Path, note: &Path, text: &str, files: &Arc<Vec<PathBuf>>) -> Option<PathBuf> {
    let mut end = text.len().min(4 * READ);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    crate::uses::links(&text[..end]).into_iter().find_map(|(link, ..)| {
        let named = Path::new(link.split(['|', '#', '?']).next().unwrap_or_default());
        if !vault::is_picture(named) || named.extension().is_some_and(|e| e.eq_ignore_ascii_case("svg")) {
            return None;
        }
        vault::find_file_with(Some(root), note, &link, &mut || files.clone())
    })
}

/// A space between two lines, but after Chinese and Japanese, which have none.
fn part(out: &mut String) {
    if out.chars().last().is_some_and(|c| !c.is_whitespace() && !matches!(c as u32, 0x2E80..=0x9FFF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF)) {
        out.push(' ');
    }
}

#[cfg(test)]
mod tests {
    use super::words;

    #[test]
    fn a_notes_first_words_are_read_without_their_marks() {
        assert_eq!(words("---\ntags: a\n---\n\n# Kyoto\n\nFive **days** in\n[April](x), ==pink==.\n\n![[hills.png]]\n\n- [ ] Rail `pass`\n", "Kyoto"), "Five days in April, pink. Rail pass");
        assert_eq!(words("## Kyoto in spring\n\nWords", "Kyoto"), "Kyoto in spring Words");
        assert_eq!(words("四月，城后面的山\n开始变粉。\n\n- 第一天走路", "京都"), "四月，城后面的山开始变粉。第一天走路");
        assert_eq!(words("```\ncode\n```\n<div>x</div>\n\nSee [[Lisbon|the plan]]", ""), "See the plan");
        assert_eq!(words("| 项 | 数 |\n|---|---|\n| 书 | 210 |", ""), "项 数 书 210");
        assert_eq!(words("a\n\n> [!tip]- Go early\n> Nobody is there.\n\n> [!NOTE]\n> See.\n\n> [1] said", ""), "a Go early Nobody is there. See. [1] said");
        assert_eq!(words("", ""), "");
    }

    #[test]
    fn a_sheets_lines_are_the_notes_own() {
        assert_eq!(super::lines("# Home\n\n- rent\n- water\n\n| a | b |\n|---|---|\n| c | d |\n\nEnd.", "Home"), "rent\nwater\na b\nc d\nEnd.");
        assert_eq!(super::lines("![](x.png)\n\n", ""), "");
        assert_eq!(super::lines("So:\n\n```r\nx <- 1\ny\n```\n\nEnd", ""), "So:\nx <- 1\ny\nEnd");
    }

    #[test]
    fn a_notes_first_picture_is_the_first_file_it_shows() {
        let dir = std::env::temp_dir().join(format!("onyx-picture-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("in")).unwrap();
        for f in ["a.svg", "in/b.jpg", "c.png"] {
            std::fs::write(dir.join(f), "x").unwrap();
        }
        let files = std::sync::Arc::new(vec![dir.join("a.svg"), dir.join("in/b.jpg"), dir.join("c.png")]);
        let of = |text: &str| super::picture(&dir, &dir.join("n.md"), text, &files);
        assert_eq!(of("[x](https://a.b/z.png) ![[a.svg]] ![[gone.png]]\n\n![[b.jpg|300]] ![](c.png)"), Some(dir.join("in/b.jpg")));
        assert_eq!(of("words"), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_long_note_is_read_as_far_as_a_card_needs() {
        let long = "长".repeat(9000);
        assert_eq!(words(&long, "").chars().count(), 200);
    }
}
