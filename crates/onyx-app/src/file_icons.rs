//! What a file and a type of file wear: the studio's icons (`icons::files`),
//! drawn at the pixels they take.

use gpui::px;
use onyx_core::preview::FileType;

/// A file's own icon, by its name.
pub fn of_file(name: &str, dark: bool, size: f32) -> gpui::Img {
    icons::icon(icons::files::path(name, dark), px(size))
}

/// The icon a type of file has at the head of its group.
pub fn of_type(of: FileType, dark: bool, size: f32) -> gpui::Img {
    icons::icon(format!("{}{}/{}.svg", icons::files::PREFIX, if dark { "dark" } else { "light" }, type_id(of)), px(size))
}

fn type_id(of: FileType) -> &'static str {
    match of {
        FileType::Picture => "image",
        FileType::Pdf => "pdf",
        FileType::Word => "ms-word",
        FileType::PowerPoint => "ms-powerpoint",
        FileType::Table => "ms-excel",
        FileType::Markdown => "markdown",
        FileType::Text => "text",
        FileType::Ebook => "ebook",
        FileType::Html => "html",
        FileType::Code => "code",
        FileType::Audio => "audio",
        FileType::Video => "video",
        FileType::Archive => "zip",
        FileType::Other => "_file",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_type_has_an_icon() {
        for of in FileType::ALL {
            for look in ["light", "dark"] {
                let path = format!("files/{look}/{}.svg", type_id(of));
                assert!(icons::load(&path).is_some(), "{path}");
            }
        }
    }
}
