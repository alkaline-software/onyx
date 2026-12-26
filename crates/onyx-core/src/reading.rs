//! How a note is read wherever the core reads one: the parser's options, the
//! same as the editor's and the PDF's, and what an address is.

use pulldown_cmark::Options;

pub(crate) fn options() -> Options {
    Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS | Options::ENABLE_MATH | Options::ENABLE_WIKILINKS | Options::ENABLE_YAML_STYLE_METADATA_BLOCKS | Options::ENABLE_FOOTNOTES
}

/// An address a reader can follow: one with a scheme.
pub(crate) fn live_address(url: &str) -> bool {
    url.split_once(':').is_some_and(|(scheme, _)| scheme.len() > 1 && scheme.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.')))
}
