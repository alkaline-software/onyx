//! The measures of a note's name over its words, which the windows draw. What is
//! under it is the panes' to set (`file-view`).

/// A line of the words, as a share of their size.
pub const LINE: f32 = 1.6;
/// The name, as a share of the words' size, and its line: a step over the top
/// heading, so it leads a note that opens with one.
pub const TITLE: f32 = 1.9;
pub const TITLE_LINE: f32 = 1.25;
