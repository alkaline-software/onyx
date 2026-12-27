//! What a file of a vault is, by its name: the group it is listed in, and
//! whether it is a picture, words, a clip or none of them. It is shown by the
//! studio's panes (`file-view`), and read here for nothing but a picture's size.

use std::path::Path;

/// How a file is shown: as a picture, as words and tables, in a player,
/// or not at all. The assets' lists go by `FileType`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Picture,
    Document,
    Media,
    Other,
}

/// What a file is, by its name, as the assets are listed: a group for
/// each, in this order. The formats of one thing are one type (an old Word
/// file and a new one, every file of rows and columns).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FileType {
    Picture,
    Pdf,
    Word,
    PowerPoint,
    Table,
    Markdown,
    Text,
    Ebook,
    Html,
    Code,
    Audio,
    Video,
    Archive,
    Other,
}

impl FileType {
    pub const ALL: [FileType; 14] = [
        FileType::Picture,
        FileType::Pdf,
        FileType::Word,
        FileType::PowerPoint,
        FileType::Table,
        FileType::Markdown,
        FileType::Text,
        FileType::Ebook,
        FileType::Html,
        FileType::Code,
        FileType::Audio,
        FileType::Video,
        FileType::Archive,
        FileType::Other,
    ];

    pub fn of(path: &Path) -> FileType {
        let ext = ext_of(path);
        let ext = ext.as_str();
        match ext {
            _ if PICTURES.contains(&ext) => FileType::Picture,
            "heic" | "heif" | "avif" => FileType::Picture,
            "pdf" => FileType::Pdf,
            "doc" | "docx" | "docm" | "dot" | "dotx" | "dotm" | "rtf" | "odt" => FileType::Word,
            "ppt" | "pptx" | "pptm" | "pps" | "ppsx" | "ppsm" | "pot" | "potx" | "potm" | "odp" => FileType::PowerPoint,
            _ if BOOKS.contains(&ext) => FileType::Table,
            "csv" | "tsv" | "xlt" | "xltx" | "xltm" | "numbers" | "parquet" | "feather" | "arrow" | "rds" | "rda" | "rdata" | "sav" | "zsav" | "por" | "dta" | "sas7bdat" | "xpt" | "dbf" => FileType::Table,
            "md" | "markdown" | "mdx" | "qmd" | "rmd" => FileType::Markdown,
            "txt" | "text" | "log" => FileType::Text,
            "epub" | "mobi" | "azw" | "azw3" | "fb2" => FileType::Ebook,
            "html" | "htm" | "xhtml" | "mhtml" => FileType::Html,
            _ if SOUNDS.contains(&ext) => FileType::Audio,
            "wma" | "mid" | "midi" | "amr" | "caf" => FileType::Audio,
            _ if VIDEOS.contains(&ext) => FileType::Video,
            "avi" | "mkv" | "wmv" | "flv" | "mpg" | "mpeg" | "3gp" => FileType::Video,
            "zip" | "rar" | "7z" | "tar" | "gz" | "tgz" | "bz2" | "xz" | "zst" => FileType::Archive,
            "ipynb" => FileType::Code,
            _ if language(path).is_some() => FileType::Code,
            _ => FileType::Other,
        }
    }
}

const PICTURES: &[&str] = &["png", "jpg", "jpeg", "gif", "webp", "svg", "bmp", "tif", "tiff", "ico"];
const VIDEOS: &[&str] = &["mp4", "m4v", "mov", "webm", "ogv"];
const SOUNDS: &[&str] = &["mp3", "wav", "m4a", "aac", "flac", "ogg", "oga", "opus", "aif", "aiff"];
const MARKDOWN: &[&str] = &["md", "markdown", "qmd", "rmd", "txt"];
const DOCUMENTS: &[&str] = &["docx", "pptx"];
const BOOKS: &[&str] = &["xlsx", "xlsm", "xlsb", "xls", "ods"];
/// Text read as text whatever its bytes, as well as markdown and code.
const TEXTS: &[&str] = &["csv", "tsv", "ipynb", "html", "htm"];

fn ext_of(path: &Path) -> String {
    path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase()
}

/// How a file is shown, by its name alone. A file of a name not
/// known here is `Other`.
pub fn kind(path: &Path) -> Kind {
    let ext = ext_of(path);
    let ext = ext.as_str();
    if PICTURES.contains(&ext) {
        Kind::Picture
    } else if VIDEOS.contains(&ext) || SOUNDS.contains(&ext) {
        Kind::Media
    } else if ext == "pdf" || MARKDOWN.contains(&ext) || DOCUMENTS.contains(&ext) || BOOKS.contains(&ext) || TEXTS.contains(&ext) || language(path).is_some() {
        Kind::Document
    } else {
        Kind::Other
    }
}

/// The language a file is written in, by its name; None for a file that is no code.
fn language(path: &Path) -> Option<&'static str> {
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("").to_ascii_lowercase();
    // A file known by its whole name.
    let by_name = match name.as_str() {
        "makefile" | "gnumakefile" => Some("make"),
        "cmakelists.txt" => Some("cmake"),
        "dockerfile" | "containerfile" => Some("dockerfile"),
        ".bashrc" | ".zshrc" | ".profile" | ".bash_profile" | ".zprofile" => Some("bash"),
        ".gitignore" | ".gitattributes" | ".editorconfig" => Some(""),
        _ => None,
    };
    if by_name.is_some() {
        return by_name;
    }
    Some(match ext_of(path).as_str() {
        "rs" => "rust",
        "py" | "pyw" | "pyi" => "python",
        "r" => "r",
        "jl" => "julia",
        "js" | "mjs" | "cjs" => "javascript",
        "jsx" => "jsx",
        "ts" | "mts" | "cts" => "typescript",
        "tsx" => "tsx",
        "json" | "jsonc" | "geojson" | "json5" => "json",
        "sh" | "bash" | "zsh" | "fish" | "ksh" => "bash",
        "yml" | "yaml" => "yaml",
        "toml" => "toml",
        "ini" | "cfg" | "conf" => "ini",
        "css" => "css",
        "scss" | "sass" | "less" => "scss",
        "sql" => "sql",
        "go" => "go",
        "c" | "h" => "c",
        "cpp" | "cc" | "cxx" | "hpp" | "hh" | "hxx" => "cpp",
        "m" | "mm" => "objc",
        "cs" => "csharp",
        "java" => "java",
        "kt" | "kts" => "kotlin",
        "scala" => "scala",
        "swift" => "swift",
        "php" => "php",
        "rb" => "ruby",
        "lua" => "lua",
        "zig" => "zig",
        "ex" | "exs" => "elixir",
        "hs" => "haskell",
        "pl" | "pm" => "perl",
        "dart" => "dart",
        "proto" => "proto",
        "graphql" | "gql" => "graphql",
        "cmake" => "cmake",
        "mk" => "make",
        "diff" | "patch" => "diff",
        "svelte" => "svelte",
        "astro" => "astro",
        "vue" => "vue",
        "vim" => "vim",
        "xml" | "plist" | "xsl" | "xslt" | "rss" | "atom" => "xml",
        "tex" | "latex" | "ltx" | "sty" | "cls" => "latex",
        "bib" => "bibtex",
        "typ" => "typst",
        "do" | "ado" => "stata",
        "ps1" | "psm1" => "powershell",
        "bat" | "cmd" => "batch",
        "log" => "",
        _ => return None,
    })
}

/// A picture's width and height as it is shown: the two change places
/// where its camera says it stands on its side (a phone keeps a photo as
/// the sensor saw it and writes the turn beside it).
pub fn picture_size<R: std::io::BufRead + std::io::Seek>(from: R) -> Option<(u32, u32)> {
    use image::ImageDecoder as _;
    use image::metadata::Orientation as O;
    let mut decoder = image::ImageReader::new(from).with_guessed_format().ok()?.into_decoder().ok()?;
    let (w, h) = decoder.dimensions();
    match decoder.orientation() {
        Ok(O::Rotate90 | O::Rotate270 | O::Rotate90FlipH | O::Rotate270FlipH) => Some((h, w)),
        _ => Some((w, h)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_photo_on_its_side_is_measured_as_it_is_shown() {
        use image::ImageEncoder as _;
        // Exif with the turn alone: 6, a quarter turn to the right.
        let exif = |turn: u8| [b"MM\0*\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0".as_slice(), &[turn], &[0; 6]].concat();
        let photo = |turn: u8| {
            let mut out = Vec::new();
            let mut encoder = image::codecs::jpeg::JpegEncoder::new(&mut out);
            encoder.set_exif_metadata(exif(turn)).unwrap();
            encoder.write_image(&[90; 40 * 30 * 3], 40, 30, image::ExtendedColorType::Rgb8).unwrap();
            out
        };
        let size = |bytes: &[u8]| picture_size(std::io::Cursor::new(bytes));
        assert_eq!(size(&photo(1)), Some((40, 30)));
        assert_eq!(size(&photo(3)), Some((40, 30)));
        assert_eq!(size(&photo(6)), Some((30, 40)));
    }

    #[test]
    fn a_file_is_grouped_by_its_name() {
        assert_eq!(kind(Path::new("a/Cat.PNG")), Kind::Picture);
        assert_eq!(kind(Path::new("a.svg")), Kind::Picture);
        assert_eq!(kind(Path::new("talk.mov")), Kind::Media);
        assert_eq!(kind(Path::new("song.flac")), Kind::Media);
        for doc in ["paper.pdf", "notes.md", "data.csv", "run.ipynb", "deck.pptx", "book.xlsx", "main.rs", "Makefile", "page.html"] {
            assert_eq!(kind(Path::new(doc)), Kind::Document, "{doc}");
        }
        assert_eq!(kind(Path::new("archive.zip")), Kind::Other);
        assert_eq!(kind(Path::new("noext")), Kind::Other);
    }

    #[test]
    fn a_file_s_type_takes_its_formats_together() {
        let all = |of: FileType, names: &[&str]| {
            for n in names {
                assert_eq!(FileType::of(Path::new(n)), of, "{n}");
            }
        };
        all(FileType::Picture, &["a/Cat.PNG", "a.svg", "IMG_1.HEIC"]);
        all(FileType::Pdf, &["paper.pdf"]);
        all(FileType::Word, &["old.doc", "new.DOCX", "draft.rtf"]);
        all(FileType::PowerPoint, &["old.ppt", "new.pptx"]);
        all(FileType::Table, &["a.csv", "a.tsv", "a.xls", "a.xlsx", "a.parquet", "a.ods", "a.rds"]);
        all(FileType::Markdown, &["notes.md", "page.qmd"]);
        all(FileType::Text, &["a.txt", "run.log"]);
        all(FileType::Html, &["page.html"]);
        all(FileType::Code, &["main.rs", "Makefile", "run.ipynb", "data.json", "paper.tex"]);
        all(FileType::Audio, &["song.flac"]);
        all(FileType::Video, &["talk.mov"]);
        all(FileType::Archive, &["archive.zip"]);
        all(FileType::Other, &["noext", "a.zzzz"]);
    }
}
