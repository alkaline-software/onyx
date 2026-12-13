//! The core from a terminal: each part run without the window, by a
//! person or an agent. A product adds a subcommand for each part it has.

use onyx_core::{config::Config, paths, update, vault};
#[cfg(not(target_os = "ios"))]
use onyx_core::{docx, pdf, web};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let code = match args.first().map(String::as_str) {
        Some("paths") => {
            println!("home    {}", paths::root().display());
            println!("config  {}", paths::config_file().display());
            println!("state   {}", paths::state_dir().display());
            println!("cache   {}", paths::cache_dir().display());
            0
        }
        Some("config") => {
            println!("{}", serde_json::to_string_pretty(&Config::load()).unwrap_or_default());
            0
        }
        Some("update") => match update::latest() {
            Ok(latest) => {
                let now = update::current_version();
                println!("this {now}, newest {latest}{}", if update::is_newer(&latest, now) { ", newer" } else { "" });
                0
            }
            Err(e) => {
                eprintln!("onyx-core: {e}");
                1
            }
        },
        // No Typst on an iPhone or an iPad (`docs/ios.md`).
        #[cfg(not(target_os = "ios"))]
        Some("pdf") => pdf_of(&args[1..]),
        #[cfg(not(target_os = "ios"))]
        Some(kind @ ("docx" | "html")) => document_of(kind, &args[1..]),
        // A file or a folder put in the system's trash, as a note deleted is.
        Some("trash") => match args.get(1).map(std::path::Path::new).map(vault::trash) {
            Some(Ok(())) => 0,
            Some(Err(e)) => {
                eprintln!("onyx-core: {e}");
                1
            }
            None => {
                eprintln!("usage: onyx-core trash <path>");
                2
            }
        },
        // An Obsidian container said, or copied as an Onyx one.
        Some("obsidian") => match args.get(1) {
            Some(from) => obsidian_to(std::path::Path::new(from), args.get(2).map(std::path::Path::new), args.get(3).is_some_and(|a| a == "replace")),
            None => {
                eprintln!("usage: onyx-core obsidian <container> [<where to> [replace]]");
                2
            }
        },
        Some("vault") => {
            // The tree of a vault, as the window shows it, or a note made in it.
            let Some(root) = args.get(1).map(std::path::PathBuf::from) else {
                eprintln!("usage: onyx-core vault <folder> [new <name>]");
                std::process::exit(2);
            };
            if args.get(2).map(String::as_str) == Some("new") {
                match vault::new_note(&root, args.get(3).map_or("Untitled", String::as_str)) {
                    Ok(p) => {
                        println!("{}", p.display());
                        0
                    }
                    Err(e) => {
                        eprintln!("onyx-core: {e}");
                        1
                    }
                }
            } else {
                fn show(e: &vault::Entry, depth: usize) {
                    for c in &e.children {
                        println!("{}{}{}", "  ".repeat(depth), c.name, if c.dir { "/" } else { "" });
                        show(c, depth + 1);
                    }
                }
                let started = std::time::Instant::now();
                let tree = vault::tree(&root);
                show(&tree, 0);
                eprintln!("{} notes, read in {:?}", vault::notes(&root).len(), started.elapsed());
                0
            }
        }
        Some("--try-update") => {
            // The download and the swap on a throwaway copy of the bundle,
            // so the steps can be checked without replacing the installed app.
            let (Some(version), Some(bundle)) = (args.get(1), args.get(2)) else {
                eprintln!("usage: onyx-core --try-update <version> <copy of Onyx.app>");
                std::process::exit(2);
            };
            match update::download(version, &|done, total| eprint!("\r{done} of {}", total.map_or("?".into(), |t| t.to_string()))).and_then(|f| update::install_into(&f, Some(std::path::Path::new(bundle)))) {
                Ok(()) => 0,
                Err(e) => {
                    eprintln!("\nonyx-core: {e}");
                    1
                }
            }
        }
        _ => {
            eprintln!("usage: onyx-core paths | config | update | vault <folder> [new <name>] | obsidian <container> [<where to> [replace]] | trash <path> | pdf <note> <out> <fonts> | docx <note> <out> | html <note> <out> | --try-update <version> <bundle>");
            2
        }
    };
    std::process::exit(code);
}

/// A note set as a PDF with no window, in the carried faces under
/// `fonts`, with the settings file's options.
#[cfg(not(target_os = "ios"))]
fn pdf_of(args: &[String]) -> i32 {
    let [note, out, fonts] = args else {
        eprintln!("usage: onyx-core pdf <note> <out.pdf or .png> <fonts folder>");
        return 2;
    };
    let faces: Vec<&'static [u8]> = std::fs::read_dir(fonts).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "ttf" || x == "otf")).filter_map(|p| std::fs::read(p).ok()).map(|b| &*Vec::leak(b)).collect();
    pdf::carry(Vec::leak(faces));
    let path = std::path::Path::new(note);
    let Ok(text) = vault::read(path) else {
        eprintln!("onyx-core: {note} could not be read");
        return 1;
    };
    let title = vault::title(path);
    let look = pdf::Look { words: vec!["Inter".into(), "Noto Sans SC".into()], code: vec!["JetBrains Mono".into(), "Noto Sans SC".into()], fallbacks: vec!["PingFang SC".into(), "Apple Color Emoji".into(), "Noto Color Emoji".into(), "Segoe UI Emoji".into()], accent: "#277580".into(), link: "#1F6F79".into() };
    let mut options = Config::load().pdf;
    // A picture of the note, one long page, when the name asks for one.
    let png = out.to_ascii_lowercase().ends_with(".png");
    if png {
        options.format = "image".into();
    }
    let paper = if options.paper.is_empty() { "a4" } else { &options.paper };
    let started = std::time::Instant::now();
    let made = pdf::lay_out(&pdf::Note { text: &text, title: &title, path, vault: path.parent() }, &look, &options, paper).and_then(|laid| {
        let bytes = if png { laid.png(2.)? } else { laid.pdf()? };
        paths::write_atomic(std::path::Path::new(out), &bytes).map_err(|e| e.to_string())?;
        Ok((laid.pages(), bytes.len()))
    });
    match made {
        Ok((pages, size)) => {
            println!("{pages} pages, {} KB, in {:?}", size / 1024, started.elapsed());
            0
        }
        Err(e) => {
            eprintln!("onyx-core: {e}");
            1
        }
    }
}

/// A note written as a Word document or a web page, with the export
/// sheet's options as the settings keep them.
#[cfg(not(target_os = "ios"))]
fn document_of(kind: &str, args: &[String]) -> i32 {
    let [note, out] = args else {
        eprintln!("usage: onyx-core {kind} <note> <out>");
        return 2;
    };
    let path = std::path::Path::new(note);
    let Ok(text) = vault::read(path) else {
        eprintln!("onyx-core: {note} could not be read");
        return 1;
    };
    let title = vault::title(path);
    let look = pdf::Look { words: vec!["Inter".into(), "PingFang SC".into()], code: vec!["JetBrains Mono".into(), "PingFang SC".into()], fallbacks: vec!["Apple Color Emoji".into()], accent: "#277580".into(), link: "#1F6F79".into() };
    let mut options = Config::load().pdf;
    if options.paper.is_empty() {
        options.paper = "a4".into();
    }
    let note = pdf::Note { text: &text, title: &title, path, vault: path.parent() };
    let started = std::time::Instant::now();
    let made = match kind {
        "docx" => docx::write(&note, &look, &options),
        _ => web::write(&note, &look, &options).map(String::into_bytes),
    };
    match made.and_then(|bytes| paths::write_atomic(std::path::Path::new(out), &bytes).map(|_| bytes.len()).map_err(|e| e.to_string())) {
        Ok(size) => {
            println!("{} KB, in {:?}", size / 1024, started.elapsed());
            0
        }
        Err(e) => {
            eprintln!("onyx-core: {e}");
            1
        }
    }
}

/// What of Obsidian's is in `from`, and with `to` the same copied there as
/// the window's From Obsidian… does it: merged with the vaults there, or in
/// their place.
fn obsidian_to(from: &std::path::Path, to: Option<&std::path::Path>, replace: bool) -> i32 {
    use onyx_core::obsidian::{convert, look, place, Meet, Place, Progress};
    let Some(found) = look(from) else {
        eprintln!("onyx-core: no vault of Obsidian's there");
        return 1;
    };
    for v in found.vaults() {
        println!("vault   {}", v.display());
    }
    println!("{} notes, {} files", found.notes, found.files);
    let Some(to) = to else { return 0 };
    let Place::In(to, _) = place(to, from, None) else {
        eprintln!("onyx-core: {} is in the container copied from", to.display());
        return 1;
    };
    let meet = if replace { Meet::Replace } else { Meet::Merge };
    for c in found.coming(&to, meet).iter().filter(|c| c.meets) {
        println!("into    {}: {} new, {} newer", c.name, c.new, c.newer);
    }
    match convert(&found, &to, meet, "Onyx before Obsidian", &Progress::default()) {
        Ok(done) => {
            if let Some(aside) = &done.aside {
                match onyx_core::vault::trash(aside) {
                    Ok(()) => println!("trashed {}", aside.display()),
                    Err(why) => println!("kept    {}: {why}", aside.display()),
                }
            }
            for v in &done.vaults {
                println!("made    {}", v.display());
            }
            println!("{} notes, {} files, {} links written anew", done.notes, done.files, done.links);
            for m in &done.mended {
                println!("mended  {}:{} {} {:?}", m.note.display(), m.line, m.name, m.how);
            }
            for (path, why) in &done.failed {
                println!("failed  {}: {why}", path.display());
            }
            i32::from(!done.failed.is_empty())
        }
        Err(e) => {
            eprintln!("onyx-core: {e:?}");
            1
        }
    }
}
