//! The top of a note as a small sheet of it shows, on the vault's page: its
//! headings, paragraphs, lists, tasks, quotes, code and tables, each as what it
//! is, so the sheet can be set as the note is and not as a run of its words.

use pulldown_cmark::{CodeBlockKind, Event, Options, Parser, Tag, TagEnd};

/// How much of a note is read for it, in bytes; and what is enough to fill a
/// sheet: its letters, its blocks, a code block's lines, a table's rows.
const READ: usize = 8000;
const LETTERS: usize = 520;
const BLOCKS: usize = 24;
const LINES: usize = 16;
const ROWS: usize = 9;
const COLUMNS: usize = 5;

/// Some words in one look.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Span {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub struck: bool,
    pub code: bool,
    pub link: bool,
    /// `==marked==`.
    pub marked: bool,
}

/// What stands before an item of a list.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mark {
    Dot,
    Number(u64),
    Task(bool),
}

/// What some words are.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Plain,
    Heading(u8),
    /// How deep in lists it is, from 0, and its mark: none for an item's
    /// second paragraph.
    Item(usize, Option<Mark>),
    Quote,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Block {
    Words(Kind, Vec<Span>),
    /// A language, as the fence names it, and the code.
    Code(String, String),
    /// Rows of cells, the first the head.
    Table(Vec<Vec<Vec<Span>>>),
    /// A picture, by its link.
    Picture(String),
    Rule,
}

/// The blocks `text` begins with, but a first heading that is only the note's
/// `name` again, and its header.
pub fn blocks(text: &str, name: &str) -> Vec<Block> {
    let mut end = text.len().min(READ);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    let options = Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS | Options::ENABLE_WIKILINKS | Options::ENABLE_FOOTNOTES | Options::ENABLE_YAML_STYLE_METADATA_BLOCKS | Options::ENABLE_MATH;
    let mut s = Reading::default();
    for event in pulldown_cmark::TextMergeStream::new(Parser::new_ext(&text[..end], options)) {
        s.take(event);
        // A table is whole before it is one.
        if s.table.is_none() && (s.letters >= LETTERS || s.out.len() >= BLOCKS) {
            break;
        }
    }
    s.end_words();
    let title = s.out.iter().position(|b| !matches!(b, Block::Picture(_)));
    if let Some(ix) = title.filter(|ix| matches!(&s.out[*ix], Block::Words(Kind::Heading(_), spans) if spans.iter().map(|s| s.text.as_str()).collect::<String>().trim() == name.trim())) {
        s.out.remove(ix);
    }
    s.out
}

/// A list being read: the number its next item has, none for dots.
type List = Option<u64>;

#[derive(Default)]
struct Reading {
    out: Vec<Block>,
    spans: Vec<Span>,
    look: Span,
    kind: Option<Kind>,
    lists: Vec<List>,
    /// The mark of the item begun, until its first words take it.
    mark: Option<Mark>,
    quotes: usize,
    code: Option<(String, String)>,
    table: Option<Vec<Vec<Vec<Span>>>>,
    /// Inside something of which no words are taken.
    hidden: usize,
    letters: usize,
}

impl Reading {
    fn kind(&self) -> Kind {
        self.kind.unwrap_or(if !self.lists.is_empty() { Kind::Item(self.lists.len() - 1, self.mark) } else if self.quotes > 0 { Kind::Quote } else { Kind::Plain })
    }

    /// The words read so far are a block.
    fn end_words(&mut self) {
        let mut spans = std::mem::take(&mut self.spans);
        while spans.last().is_some_and(|s| s.text.trim().is_empty()) {
            spans.pop();
        }
        if spans.is_empty() && self.mark.is_none() {
            return;
        }
        let kind = self.kind();
        self.mark = None;
        self.letters += spans.iter().map(|s| s.text.chars().count()).sum::<usize>().max(12);
        self.out.push(Block::Words(kind, spans));
    }

    fn say(&mut self, text: &str) {
        if self.hidden > 0 || text.is_empty() {
            return;
        }
        // `==marked==` is the notes' own, and no parser's.
        for (ix, piece) in text.split("==").enumerate() {
            if ix > 0 {
                self.look.marked = !self.look.marked;
            }
            if piece.is_empty() {
                continue;
            }
            let look = Span { text: String::new(), ..self.look.clone() };
            match self.spans.last_mut() {
                Some(last) if Span { text: String::new(), ..last.clone() } == look => last.text.push_str(piece),
                _ => self.spans.push(Span { text: piece.into(), ..look }),
            }
        }
    }

    fn take(&mut self, event: Event) {
        match event {
            Event::Start(tag) => match tag {
                Tag::Image { dest_url, .. } => {
                    self.hidden += 1;
                    if self.hidden == 1 && self.table.is_none() {
                        let mark = self.mark.take();
                        self.end_words();
                        self.mark = mark;
                        self.out.push(Block::Picture(dest_url.to_string()));
                    }
                }
                Tag::HtmlBlock | Tag::MetadataBlock(_) | Tag::FootnoteDefinition(_) => self.hidden += 1,
                Tag::CodeBlock(kind) => {
                    self.end_words();
                    let lang = match kind {
                        CodeBlockKind::Fenced(info) => info.split([' ', ',', '{', '}']).find(|w| !w.is_empty()).unwrap_or_default().trim_start_matches('.').to_string(),
                        CodeBlockKind::Indented => String::new(),
                    };
                    self.code = Some((lang, String::new()));
                }
                Tag::Heading { level, .. } => {
                    self.end_words();
                    self.kind = Some(Kind::Heading(level as u8));
                }
                Tag::List(first) => {
                    self.end_words();
                    self.lists.push(first);
                }
                Tag::Item => {
                    self.end_words();
                    self.mark = match self.lists.last_mut() {
                        Some(Some(n)) => {
                            *n += 1;
                            Some(Mark::Number(*n - 1))
                        }
                        _ => Some(Mark::Dot),
                    };
                }
                Tag::BlockQuote(_) => {
                    self.end_words();
                    self.quotes += 1;
                }
                Tag::Table(_) => {
                    self.end_words();
                    self.table = Some(Vec::new());
                }
                Tag::TableHead | Tag::TableRow => {
                    if let Some(rows) = &mut self.table {
                        rows.push(Vec::new());
                    }
                }
                Tag::Strong => self.look.bold = true,
                Tag::Emphasis => self.look.italic = true,
                Tag::Strikethrough => self.look.struck = true,
                Tag::Link { .. } => self.look.link = true,
                _ => {}
            },
            Event::End(tag) => match tag {
                TagEnd::Image | TagEnd::HtmlBlock | TagEnd::MetadataBlock(_) | TagEnd::FootnoteDefinition => self.hidden = self.hidden.saturating_sub(1),
                TagEnd::CodeBlock => {
                    if let Some((lang, text)) = self.code.take() {
                        let text = text.lines().take(LINES).collect::<Vec<_>>().join("\n");
                        self.letters += text.chars().count().max(24);
                        self.out.push(Block::Code(lang, text));
                    }
                }
                TagEnd::Heading(_) => {
                    self.end_words();
                    self.kind = None;
                }
                TagEnd::Paragraph | TagEnd::Item => self.end_words(),
                TagEnd::List(_) => {
                    self.lists.pop();
                }
                TagEnd::BlockQuote(_) => {
                    self.end_words();
                    self.quotes = self.quotes.saturating_sub(1);
                }
                TagEnd::TableCell => {
                    let cell = std::mem::take(&mut self.spans);
                    if let Some(row) = self.table.as_mut().and_then(|t| t.last_mut()).filter(|r| r.len() < COLUMNS) {
                        row.push(cell);
                    }
                }
                TagEnd::Table => {
                    if let Some(mut rows) = self.table.take() {
                        rows.truncate(ROWS);
                        self.letters += rows.iter().flatten().flatten().map(|s| s.text.chars().count()).sum::<usize>() + 14 * rows.len();
                        self.out.push(Block::Table(rows));
                    }
                }
                TagEnd::Strong => self.look.bold = false,
                TagEnd::Emphasis => self.look.italic = false,
                TagEnd::Strikethrough => self.look.struck = false,
                TagEnd::Link => self.look.link = false,
                _ => {}
            },
            Event::Text(text) => match &mut self.code {
                Some((_, code)) => code.push_str(&text),
                None => {
                    // A callout's mark is its kind, and its title its words.
                    let title = (self.quotes > 0 && self.spans.is_empty() && text.starts_with("[!")).then(|| text.split_once(']')).flatten();
                    match title {
                        Some((_, title)) => {
                            self.look.bold = true;
                            self.say(title.trim_start_matches(['-', '+']).trim_start());
                            self.look.bold = false;
                        }
                        None => self.say(&text),
                    }
                }
            },
            Event::Code(text) if self.hidden == 0 => self.spans.push(Span { text: text.to_string(), code: true, ..self.look.clone() }),
            Event::InlineMath(text) | Event::DisplayMath(text) => {
                self.look.italic = true;
                self.say(&text);
                self.look.italic = false;
            }
            // The notes' lines are their own, as the editor has them.
            Event::SoftBreak | Event::HardBreak if self.table.is_none() => self.say("\n"),
            Event::TaskListMarker(done) => self.mark = Some(Mark::Task(done)),
            Event::Rule => {
                self.end_words();
                self.out.push(Block::Rule);
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain(text: &str) -> Vec<Span> {
        vec![Span { text: text.into(), ..Span::default() }]
    }

    #[test]
    fn a_sheet_has_the_notes_blocks_as_what_they_are() {
        let note = "---\ntags: a\n---\n\n# Home\n\n隐藏文件夹：\n\n```sh\n# 隐藏\nchflags hidden <PATH>\n```\n\n## Bills\n\n- rent\n  - water\n- [x] paid\n\n3. three\n4. four\n\n> said\n\n---\n\nEnd **now** `x`.";
        let got = blocks(note, "Home");
        assert_eq!(
            got,
            vec![
                Block::Words(Kind::Plain, plain("隐藏文件夹：")),
                Block::Code("sh".into(), "# 隐藏\nchflags hidden <PATH>".into()),
                Block::Words(Kind::Heading(2), plain("Bills")),
                Block::Words(Kind::Item(0, Some(Mark::Dot)), plain("rent")),
                Block::Words(Kind::Item(1, Some(Mark::Dot)), plain("water")),
                Block::Words(Kind::Item(0, Some(Mark::Task(true))), plain("paid")),
                Block::Words(Kind::Item(0, Some(Mark::Number(3))), plain("three")),
                Block::Words(Kind::Item(0, Some(Mark::Number(4))), plain("four")),
                Block::Words(Kind::Quote, plain("said")),
                Block::Rule,
                Block::Words(Kind::Plain, vec![Span { text: "End ".into(), ..Span::default() }, Span { text: "now".into(), bold: true, ..Span::default() }, Span { text: " ".into(), ..Span::default() }, Span { text: "x".into(), code: true, ..Span::default() }, Span { text: ".".into(), ..Span::default() }]),
            ]
        );
    }

    #[test]
    fn a_table_and_a_picture_keep_their_place() {
        let got = blocks("Over\n\n![[a b.png|300]]\n\n| a | b |\n|---|---|\n| 1 | ==2== |\n\nx ![](c.png) y", "");
        let marked = vec![Span { text: "2".into(), marked: true, ..Span::default() }];
        assert_eq!(got[1], Block::Picture("a b.png".into()));
        assert_eq!(got[2], Block::Table(vec![vec![plain("a"), plain("b")], vec![plain("1"), marked]]));
        assert_eq!(got[3..], [Block::Words(Kind::Plain, plain("x")).clone(), Block::Picture("c.png".into()), Block::Words(Kind::Plain, plain(" y"))].map(|b| if let Block::Words(k, mut s) = b { if s[0].text == "x" { s[0].text = "x ".into(); } Block::Words(k, s) } else { b }));
    }

    #[test]
    fn a_long_note_is_read_as_far_as_a_sheet_needs() {
        assert!(blocks(&"长".repeat(9000), "").len() == 1);
        assert!(blocks(&"- a\n".repeat(900), "").len() <= BLOCKS + 1);
        let rows = format!("| a |\n|---|\n{}", "| b |\n".repeat(400));
        assert!(matches!(&blocks(&rows, "")[0], Block::Table(r) if r.len() == ROWS));
        for odd in ["", "![", "```", "- ", "| a |", "> [!note", "====", "**", "1. ", "- [ ]", "$x"] {
            blocks(odd, "");
        }
    }
}
