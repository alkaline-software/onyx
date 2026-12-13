//! The core's tests. Each points `ONYX_HOME` at a temp folder of its
//! own (`isolated`), so none reads or writes the person's files.

use std::sync::Mutex;

use onyx_core::{config::Config, paths, update};

/// Tests run on threads of one process and share its environment.
static ENV: Mutex<()> = Mutex::new(());

fn isolated() -> (tempfile::TempDir, std::sync::MutexGuard<'static, ()>) {
    let guard = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let dir = tempfile::tempdir().expect("a temp folder");
    std::env::set_var("ONYX_HOME", dir.path());
    std::env::remove_var("ONYX_APPEARANCE");
    (dir, guard)
}

#[test]
fn a_missing_or_broken_file_is_the_defaults() {
    let (_dir, _g) = isolated();
    assert_eq!(Config::load(), Config::default());
    std::fs::write(paths::config_file(), "{ not json").unwrap();
    assert_eq!(Config::load(), Config::default());
}

#[test]
fn a_file_with_a_field_missing_still_loads() {
    let (_dir, _g) = isolated();
    std::fs::write(paths::config_file(), r#"{"app": {"accent": "jade"}}"#).unwrap();
    let cfg = Config::load();
    assert_eq!(cfg.app.accent, "jade");
    assert_eq!(cfg.app.appearance, "system");
}

#[test]
fn an_override_is_never_written_back() {
    let (_dir, _g) = isolated();
    std::env::set_var("ONYX_APPEARANCE", "dark");
    assert_eq!(Config::load().app.appearance, "dark");
    Config::edit(|c| c.app.accent = "rose".into()).unwrap();
    std::env::remove_var("ONYX_APPEARANCE");
    let cfg = Config::load();
    assert_eq!(cfg.app.appearance, "system");
    assert_eq!(cfg.app.accent, "rose");
}

#[test]
fn text_sizes_are_the_persons_own() {
    use onyx_core::config::{EditorConfig, TextSizes};
    let mut e = EditorConfig::default();
    assert_eq!(e.text_sizes(), TextSizes::MEDIUM);
    e.size = TextSizes { note: 40., code: 3. };
    assert_eq!(e.text_sizes(), TextSizes { note: TextSizes::MOST, code: TextSizes::LEAST }, "a size out of range is held in");
    // A file from the presets keeps what it showed.
    for (old, sizes) in [(serde_json::json!({ "text_size": "large" }), TextSizes { note: 18., code: 16. }), (serde_json::json!({ "text_size": "custom", "sizes": { "note": 20., "code": 15. } }), TextSizes { note: 20., code: 15. }), (serde_json::json!({ "text_size": "medium", "sizes": null }), TextSizes::MEDIUM)] {
        let mut e: EditorConfig = serde_json::from_value(old).unwrap();
        e.key_custom();
        assert_eq!(e.size, sizes);
        let written = serde_json::to_value(&e).unwrap();
        assert!(written.get("text_size").is_none() && written.get("sizes").is_none(), "the old keys are not written back");
    }
    assert_eq!(TextSizes::step(16., true), 17.);
    assert_eq!(TextSizes::step(16.4, false), 16.);
    assert_eq!(TextSizes::step(TextSizes::MOST, true), TextSizes::MOST);
}

#[test]
fn a_write_leaves_no_temp_file() {
    let (dir, _g) = isolated();
    paths::write_json(&paths::state_dir().join("x.json"), &serde_json::json!({"a": 1})).unwrap();
    let names: Vec<String> = std::fs::read_dir(dir.path().join("state")).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    assert_eq!(names, ["x.json"]);
}

#[test]
fn a_note_never_makes_its_folder_again() {
    let (dir, _g) = isolated();
    let vault = dir.path().join("Work");
    let note = vault::new_note(&vault, "Note").unwrap();
    vault::write(&note, "kept").unwrap();
    std::fs::remove_dir_all(&vault).unwrap();
    assert!(vault::write(&note, "typed as it went").is_err());
    assert!(!vault.exists());
}

#[test]
fn the_version_is_read_off_the_redirect() {
    assert_eq!(update::version_from_location("https://github.com/o/r/releases/tag/v1.2.3").as_deref(), Some("1.2.3"));
    assert_eq!(update::version_from_location("https://github.com/o/r/releases/tag/1.2.3/").as_deref(), Some("1.2.3"));
    assert_eq!(update::version_from_location("https://github.com/o/r/releases"), None);
    assert!(update::is_newer("0.10.0", "0.9.9"));
    assert!(!update::is_newer("1.0", "1.0.0"));
}

#[test]
fn every_system_has_an_installer_name() {
    let name = update::asset_name().expect("this system has an installer");
    assert!(name.starts_with(update::APP), "{name}");
}

// -- the vault ---------------------------------------------------------------

use onyx_core::vault;

fn a_vault() -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("a temp folder");
    let r = dir.path();
    std::fs::create_dir_all(r.join("Projects/Onyx")).unwrap();
    std::fs::create_dir_all(r.join(".obsidian")).unwrap();
    std::fs::write(r.join("Note 10.md"), "# ten").unwrap();
    std::fs::write(r.join("Note 2.md"), "# two").unwrap();
    std::fs::write(r.join("about.md"), "").unwrap();
    std::fs::write(r.join("picture.png"), "").unwrap();
    std::fs::write(r.join(".hidden.md"), "").unwrap();
    std::fs::write(r.join("Projects/Onyx/Plan.md"), "").unwrap();
    std::fs::write(r.join("Projects/Plan.md"), "").unwrap();
    dir
}

#[test]
fn the_tree_has_folders_first_in_the_file_managers_order() {
    let dir = a_vault();
    let tree = vault::tree(dir.path());
    let names: Vec<String> = tree.children.iter().map(|e| format!("{}{}", e.name, if e.dir { "/" } else { "" })).collect();
    assert_eq!(names, ["Projects/", "about", "Note 2", "Note 10"]);
    let projects = &tree.children[0];
    assert_eq!(projects.children.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), ["Onyx", "Plan"]);
    assert_eq!(vault::notes(dir.path()).len(), 5);
}

#[test]
fn a_new_vault_is_a_folder_and_a_taken_folder_is_kept() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault::new_vault(dir.path(), " Notes ").unwrap();
    assert_eq!(v, dir.path().join("Notes"));
    assert!(v.is_dir());
    std::fs::write(v.join("a.md"), "hi").unwrap();
    let again = vault::new_vault(dir.path(), "Notes").unwrap();
    assert_eq!(again, v);
    assert!(v.join("a.md").is_file(), "a folder that is there is kept as it is");
    std::fs::write(dir.path().join("file"), "").unwrap();
    assert!(vault::new_vault(dir.path(), "file").is_err());
    assert!(vault::new_vault(dir.path(), "").is_err());
    assert!(vault::new_vault(dir.path(), "a/b").is_err());
}

#[test]
fn a_new_note_takes_the_first_free_name() {
    let dir = a_vault();
    let a = vault::new_note(dir.path(), "Untitled").unwrap();
    let b = vault::new_note(dir.path(), "Untitled").unwrap();
    assert_eq!(a.file_name().unwrap(), "Untitled.md");
    assert_eq!(b.file_name().unwrap(), "Untitled 1.md");
    assert_eq!(vault::new_folder(dir.path(), "Projects").unwrap().file_name().unwrap(), "Projects 1");
}

#[test]
fn a_rename_keeps_the_extension_and_refuses_a_taken_name() {
    let dir = a_vault();
    let renamed = vault::rename(&dir.path().join("about.md"), "About Onyx").unwrap();
    assert_eq!(renamed.file_name().unwrap(), "About Onyx.md");
    assert!(renamed.is_file());
    assert!(vault::rename(&renamed, "Note 2").is_err());
    assert!(vault::rename(&renamed, "").is_err());
    assert!(vault::rename(&renamed, "a/b").is_err());
    let folder = vault::rename(&dir.path().join("Projects"), "Work").unwrap();
    assert!(folder.join("Plan.md").is_file());
}

#[test]
fn a_wikilink_finds_the_nearest_note_of_that_name() {
    let dir = a_vault();
    let r = dir.path();
    let from = r.join("Projects/Onyx/Plan.md");
    assert_eq!(vault::resolve_link(r, &from, "Plan"), Some(r.join("Projects/Onyx/Plan.md")));
    assert_eq!(vault::resolve_link(r, &r.join("about.md"), "plan#Heading|alias"), Some(r.join("Projects/Plan.md")));
    assert_eq!(vault::resolve_link(r, &from, "Projects/Plan.md"), Some(r.join("Projects/Plan.md")));
    assert_eq!(vault::resolve_link(r, &from, "Nowhere"), None);
}

#[test]
fn the_assets_folder_stays_out_of_the_tree_and_lists_its_files() {
    let dir = a_vault();
    let r = dir.path();
    std::fs::create_dir_all(r.join(".onyx/assets/Scans")).unwrap();
    std::fs::write(r.join(".onyx/assets/b 10.png"), "").unwrap();
    std::fs::write(r.join(".onyx/assets/b 2.png"), "").unwrap();
    std::fs::write(r.join(".onyx/assets/Scans/a.pdf"), "").unwrap();
    std::fs::write(r.join(".onyx/assets/.DS_Store"), "").unwrap();
    std::fs::create_dir_all(r.join("assets")).unwrap();
    let names: Vec<_> = vault::tree(r).children.iter().map(|c| c.name.clone()).collect();
    assert!(!names.contains(&".onyx".to_string()));
    assert!(names.contains(&"assets".to_string()));
    assert_eq!(vault::asset_files(r), vec![r.join(".onyx/assets/Scans/a.pdf"), r.join(".onyx/assets/b 2.png"), r.join(".onyx/assets/b 10.png")]);
}

#[test]
fn a_file_is_found_beside_the_note_then_in_the_assets_then_anywhere() {
    let dir = a_vault();
    let r = dir.path();
    let from = r.join("Projects/Onyx/Plan.md");
    std::fs::create_dir_all(r.join(".onyx/assets")).unwrap();
    std::fs::write(r.join(".onyx/assets/trip plan.pdf"), "").unwrap();
    std::fs::write(r.join("Projects/deep.png"), "").unwrap();
    assert_eq!(vault::find_file(Some(r), &from, "trip plan.pdf"), Some(r.join(".onyx/assets/trip plan.pdf")));
    assert_eq!(vault::find_file(Some(r), &from, "../../.onyx/assets/trip%20plan.pdf"), Some(r.join(".onyx/assets/trip plan.pdf")));
    assert_eq!(vault::find_file(Some(r), &from, "deep.png|300"), Some(r.join("Projects/deep.png")));
    assert_eq!(vault::find_file(Some(r), &from, "picture.png"), Some(r.join("picture.png")));
    assert_eq!(vault::find_file(Some(r), &from, "https://example.com/a.png"), None);
    assert_eq!(vault::find_file(Some(r), &from, "nowhere.png"), None);
}

#[test]
fn an_asset_takes_a_free_name_and_one_in_the_vault_stays_put() {
    let dir = a_vault();
    let r = dir.path();
    let outside = tempfile::tempdir().unwrap();
    let file = outside.path().join("scan (1).pdf");
    std::fs::write(&file, "pdf").unwrap();
    let a = vault::copy_asset(r, &file).unwrap();
    let b = vault::copy_asset(r, &file).unwrap();
    assert_eq!(a, r.join(".onyx/assets/pdf/scan (1).pdf"));
    assert_eq!(b, r.join(".onyx/assets/pdf/scan (1) 1.pdf"));
    assert_eq!(std::fs::read(&b).unwrap(), b"pdf");
    assert_eq!(vault::copy_asset(r, &r.join("picture.png")).unwrap(), r.join("picture.png"));
    let pasted = vault::add_asset(r, "Pasted image.png", b"png").unwrap();
    assert_eq!(pasted, r.join(".onyx/assets/pictures/Pasted image.png"));
    let leftovers = std::fs::read_dir(r.join(".onyx/assets/pictures")).unwrap().filter(|e| e.as_ref().unwrap().file_name().to_string_lossy().contains(".tmp")).count();
    assert_eq!(leftovers, 0);
}

#[test]
fn assets_coming_in_at_once_each_take_their_own_name() {
    let dir = a_vault();
    let r = dir.path().to_path_buf();
    let outside = tempfile::tempdir().unwrap();
    let file = outside.path().join("scan.pdf");
    std::fs::write(&file, "pdf").unwrap();
    let threads: Vec<_> = (0..8).map(|_| {
        let (r, file) = (r.clone(), file.clone());
        std::thread::spawn(move || vault::copy_asset(&r, &file).unwrap())
    }).collect();
    let mut kept: Vec<_> = threads.into_iter().map(|t| t.join().unwrap()).collect();
    kept.sort();
    kept.dedup();
    assert_eq!(kept.len(), 8);
    assert!(kept.iter().all(|p| std::fs::read(p).unwrap() == b"pdf"));
    assert_eq!(std::fs::read_dir(r.join(".onyx/assets/pdf")).unwrap().count(), 8);
}


#[test]
fn an_older_assets_folder_goes_into_onyx_and_its_links_follow() {
    let dir = a_vault();
    let r = dir.path();
    std::fs::create_dir_all(r.join(".assets/Scans")).unwrap();
    std::fs::write(r.join(".assets/map.png"), "png").unwrap();
    std::fs::write(r.join(".assets/Scans/plan a.pdf"), "pdf").unwrap();
    let trip = r.join("Projects/Trip.md");
    std::fs::write(&trip, "![map](../.assets/map.png) and ![[map.png]] and [plan](../.assets/Scans/plan%20a.pdf)\n").unwrap();
    std::fs::write(r.join("Top.md"), "<img src=\".assets/map.png\" width=\"300\">\n").unwrap();
    assert_eq!(vault::gather_assets(r).unwrap(), 2);
    assert!(!r.join(".assets").exists());
    assert_eq!(std::fs::read(r.join(".onyx/assets/Scans/plan a.pdf")).unwrap(), b"pdf");
    assert_eq!(std::fs::read_to_string(&trip).unwrap(), "![map](../.onyx/assets/map.png) and ![[map.png]] and [plan](../.onyx/assets/Scans/plan%20a.pdf)\n");
    assert_eq!(std::fs::read_to_string(r.join("Top.md")).unwrap(), "<img src=\".onyx/assets/map.png\" width=\"300\">\n");
    // An older Onyx puts a file in `.assets` again, under a name taken.
    std::fs::create_dir_all(r.join(".assets")).unwrap();
    std::fs::write(r.join(".assets/map.png"), "new").unwrap();
    std::fs::write(r.join("New.md"), "![map](.assets/map.png)\n").unwrap();
    assert_eq!(vault::gather_assets(r).unwrap(), 1);
    assert_eq!(std::fs::read(r.join(".onyx/assets/map 1.png")).unwrap(), b"new");
    assert_eq!(std::fs::read_to_string(r.join("New.md")).unwrap(), "![map 1](.onyx/assets/map%201.png)\n");
    assert_eq!(std::fs::read_to_string(&trip).unwrap(), "![map](../.onyx/assets/map.png) and ![[map.png]] and [plan](../.onyx/assets/Scans/plan%20a.pdf)\n");
    assert!(!r.join(".assets").exists());
    assert_eq!(vault::gather_assets(r).unwrap(), 0);
}
#[test]
fn a_reference_is_standard_markdown_from_the_notes_folder() {
    let r = std::path::Path::new("/v");
    let note = r.join("旅行/Trip.md");
    assert_eq!(vault::reference(&note, &r.join(".onyx/assets/夏威夷 banner.png")), "![夏威夷 banner](../.onyx/assets/夏威夷%20banner.png)");
    assert_eq!(vault::reference(&note, &r.join(".onyx/assets/Plan (v2).pdf")), "![Plan (v2)](../.onyx/assets/Plan%20%28v2%29.pdf)");
    assert_eq!(vault::reference(&r.join("Top.md"), &r.join(".onyx/assets/a.jpg")), "![a](.onyx/assets/a.jpg)");
    assert_eq!(vault::decoded("my%20picture.png"), "my picture.png");
    assert_eq!(vault::decoded("100%.png"), "100%.png");
}

#[test]
fn a_note_is_written_whole_and_leaves_no_temp_file() {
    let dir = a_vault();
    let note = dir.path().join("about.md");
    vault::write(&note, "words").unwrap();
    assert_eq!(vault::read(&note).unwrap(), "words");
    let names: Vec<String> = std::fs::read_dir(dir.path()).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).filter(|n| n.contains(".tmp")).collect();
    assert!(names.is_empty(), "{names:?}");
}

#[test]
fn names_sort_as_the_file_manager_sorts_them() {
    use std::cmp::Ordering::*;
    assert_eq!(vault::natural_cmp("Note 2", "Note 10"), Less);
    assert_eq!(vault::natural_cmp("b", "A"), Greater);
    assert_eq!(vault::natural_cmp("x", "x"), Equal);
    assert_eq!(vault::natural_cmp("note", "note 1"), Less);
}

// -- a note as a PDF ------------------------------------------------------

mod pdf {
    use std::path::Path;

    use onyx_core::config::PdfConfig;
    use onyx_core::pdf::{self, Laid, Look, Note};

    fn carried() {
        static FACES: &[&[u8]] = &[
            include_bytes!("../../onyx-app/assets/fonts/Inter-Regular.ttf"),
            include_bytes!("../../onyx-app/assets/fonts/Inter-Bold.ttf"),
            include_bytes!("../../onyx-app/assets/fonts/Inter-SemiBold.ttf"),
            include_bytes!("../../onyx-app/assets/fonts/Inter-Italic.ttf"),
            include_bytes!("../../onyx-app/assets/fonts/JetBrainsMono-Regular.ttf"),
            include_bytes!("../../onyx-app/assets/fonts/NotoSansSC-Regular.otf"),
        ];
        pdf::carry(FACES);
    }

    fn look() -> Look {
        Look { words: vec!["Inter".into(), "Noto Sans SC".into()], code: vec!["JetBrains Mono".into(), "Noto Sans SC".into()], fallbacks: vec![], accent: "#277580".into(), link: "#1F6F79".into() }
    }

    fn laid_in(dir: &Path, text: &str, o: &PdfConfig) -> Result<std::sync::Arc<Laid>, String> {
        carried();
        let path = dir.join("Field Notes.md");
        pdf::lay_out(&Note { text, title: "Field Notes", path: &path, vault: Some(dir) }, &look(), o, if o.paper.is_empty() { "a4" } else { &o.paper })
    }

    fn laid(text: &str, o: &PdfConfig) -> Result<std::sync::Arc<Laid>, String> {
        laid_in(tempfile::tempdir().expect("a temp folder").path(), text, o)
    }

    /// How many pages a note comes to: Typst refusing it fails the test.
    fn pages(text: &str) -> usize {
        laid(text, &PdfConfig::default()).expect("the note is set").pages()
    }

    #[test]
    fn bullets_at_every_depth_are_set() {
        // A list in a list, in a numbered one, and among tasks in a list.
        let text = "- one\n  - two\n    - three\n\n1. first\n   - under a number\n\n- [ ] a task\n- plain\n  - [x] done\n  - plain under it\n";
        assert_eq!(pages(text), 1);
    }

    #[test]
    fn a_note_with_everything_in_it_is_made() {
        let text = "---\ntags: [a]\n---\nWords, **bold**, *italic*, ~~gone~~, ==marked==, `code`, [a link](https://example.com), [[A Note|words]]. 中文也在。[^1]\n\n# One\n\n$e^{i\\pi} + 1 = 0$\n\n$$\n\\frac{a}{b}\n$$\n\n- [ ] open\n- [x] done\n  - under it\n- plain\n\n1. first\n2. second\n\n> A quote.\n\n| Name | N |\n|:---|--:|\n| a | 1 |\n\n```rust\nfn main() {}\n```\n\n---\n\n<div>html</div>\n\n[^1]: A note under the page.\n";
        let done = laid(text, &PdfConfig::default()).expect("the note is set");
        let bytes = done.pdf().expect("the file is written");
        assert!(bytes.starts_with(b"%PDF-"));
    }

    #[test]
    fn a_pdfs_words_are_found_on_their_pages() {
        let dir = tempfile::tempdir().expect("a temp folder");
        let text = "Alpha beta gamma.\n\n<div style=\"page-break-after: always\"></div>\n\n".to_string() + &"Filler line.\n\n".repeat(80) + "Second Zebra here.\n";
        let done = laid_in(dir.path(), &text, &PdfConfig::default()).expect("the note is set");
        let file = dir.path().join("out.pdf");
        std::fs::write(&file, done.pdf().expect("the file is written")).expect("written");
        let pages = onyx_core::preview::pdf_text(&file).expect("its text is read");
        assert!(pages.len() >= 2, "{} pages", pages.len());
        let first = onyx_core::preview::pdf_find(&pages, "beta gamma");
        assert_eq!(first.len(), 1);
        let (page, from, to) = first[0];
        assert_eq!(page, 0);
        let t = &pages[0];
        assert_eq!(t.glyphs[from].text, "b");
        assert_eq!(t.glyphs[to].text, "a");
        // Its place is on the page, one line high, left to right.
        let boxes = t.boxes(from, to);
        assert_eq!(boxes.len(), 1);
        let (x, y, w, h) = boxes[0];
        assert!(x > 0. && y > 0. && w > 10. && h > 4. && x + w < t.size.0 && y + h < t.size.1, "{:?} on {:?}", boxes[0], t.size);
        // Any case, and on a later page.
        let zebra = onyx_core::preview::pdf_find(&pages, "zebra");
        assert_eq!(zebra.len(), 1);
        assert!(zebra[0].0 >= 1);
    }

    #[test]
    fn a_note_cannot_run_typst() {
        // None of these is read as markup or code, or the note would fail
        // or a file would be reached for.
        let text = "#panic(\"no\") and #read(\"/etc/passwd\") and $ and *a and _b and [c and <d> and @e and \\f and ` and # and // and /* and =\n\n#import \"/x\": *\n\n# #panic(\"heading\")\n\n- #panic()\n\n| #panic() |\n|---|\n| [ |\n";
        assert_eq!(pages(text), 1);
    }

    #[test]
    fn a_formula_typst_refuses_does_not_lose_the_note() {
        assert_eq!(pages("Before.\n\n$\\frac{a}{$ and $\\badcommand{x}$ and $$x_$$ and $1)($\n\nAfter.\n"), 1);
    }

    #[test]
    fn a_picture_that_cannot_be_read_is_its_alt_text() {
        let dir = tempfile::tempdir().expect("a temp folder");
        std::fs::write(dir.path().join("broken.png"), b"not a picture").expect("written");
        let text = "![Gone](gone.png)\n\n![Far](https://example.com/a.png)\n\n![Broken](broken.png)\n\nWords.\n";
        assert_eq!(laid_in(dir.path(), text, &PdfConfig::default()).expect("the note is set").pages(), 1);
    }

    #[test]
    fn a_picture_left_out_leaves_the_others_their_own() {
        let dir = tempfile::tempdir().expect("a temp folder");
        std::fs::write(dir.path().join("broken.png"), b"not a picture").expect("written");
        std::fs::write(dir.path().join("good.png"), include_bytes!("../../onyx-app/assets/icon/icon-128.png")).expect("written");
        // The good one takes the broken one's number once that is left out.
        let text = "![B](broken.png)\n\n![G](good.png)\n";
        assert!(laid_in(dir.path(), text, &PdfConfig::default()).is_ok());
        // Two footnotes and the note, each with a picture, keep three.
        let text = "One[^a] and two[^b].\n\n![G](good.png)\n\n[^a]: ![B](broken.png)\n[^b]: ![G](good.png)\n";
        assert!(laid_in(dir.path(), text, &PdfConfig::default()).is_ok());
    }

    #[test]
    fn a_picture_by_its_bare_name_is_found_anywhere_in_the_vault() {
        let dir = tempfile::tempdir().expect("a temp folder");
        std::fs::create_dir_all(dir.path().join("attachments/deep")).expect("made");
        std::fs::write(dir.path().join("attachments/deep/my picture.png"), include_bytes!("../../onyx-app/assets/icon/icon-128.png")).expect("written");
        // One page of words either way; two only if the picture came in
        // and took the rest of the first.
        let filler = "Words.\n\n".repeat(30);
        let text = format!("{filler}![[my picture.png]]\n\n![A](my%20picture.png)\n\n{filler}");
        assert!(laid_in(dir.path(), &text, &PdfConfig::default()).expect("set").pages() >= 2);
    }

    #[test]
    fn the_options_change_the_page() {
        let mut o = PdfConfig { paper: "letter".into(), ..Default::default() };
        let (w, h) = laid("Words.", &o).expect("set").size(0).expect("a page");
        assert_eq!((w.round(), h.round()), (612., 792.));
        o.landscape = true;
        let (w, h) = laid("Words.", &o).expect("set").size(0).expect("a page");
        assert_eq!((w.round(), h.round()), (792., 612.));
        // Each top heading on a page of its own, the first where it stands.
        o = PdfConfig { breaks: true, ..Default::default() };
        assert_eq!(laid("# One\n\nA\n\n# Two\n\nB\n\n# Three\n", &o).expect("set").pages(), 3);
        // Every option, at its ends.
        for spacing in ["tight", "loose"] {
            for margins in ["small", "large"] {
                let o = PdfConfig { spacing: spacing.into(), margins: margins.into(), size: PdfConfig::MOST_SIZE, contents: true, color: false, numbers: false, name: false, ..Default::default() };
                assert!(laid("# One\n\n`code`\n\n```rust\nfn a() {}\n```\n", &o).is_ok());
            }
        }
    }

    #[test]
    fn a_page_is_drawn_as_it_will_print() {
        let done = laid("Words.", &PdfConfig::default()).expect("set");
        let picture = done.draw(0, 1.).expect("a picture");
        assert_eq!((picture.width, picture.height), (595, 842));
        assert_eq!(picture.rgba.len(), 595 * 842 * 4);
        assert!(picture.rgba[..4] == [255, 255, 255, 255], "the paper is white");
    }

    #[test]
    fn a_name_the_panel_never_asked_about_is_not_overwritten() {
        let dir = tempfile::tempdir().expect("a temp folder");
        let asked = dir.path().join("Asked.pdf");
        assert_eq!(pdf::output_path(&asked), asked);
        std::fs::write(dir.path().join("Plain.pdf"), b"keep").expect("written");
        assert_eq!(pdf::output_path(&dir.path().join("Plain")), dir.path().join("Plain 1.pdf"));
        assert_eq!(pdf::output_path(&dir.path().join("v1.2")), dir.path().join("v1.2.pdf"));
    }
}

mod html_on_paper {
    use onyx_core::config::PdfConfig;
    use onyx_core::pdf::{self, Look, Note};

    fn laid(text: &str) -> Result<std::sync::Arc<pdf::Laid>, String> {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("n.md");
        let note = Note { text, title: "n", path: &path, vault: None };
        let look = Look { words: vec!["Inter".into()], code: vec!["JetBrains Mono".into()], fallbacks: vec![], accent: "#0d9488".into(), link: "#0f766e".into() };
        pdf::lay_out(&note, &look, &PdfConfig::default(), "a4")
    }

    #[test]
    fn tags_among_the_words_are_set() {
        let text = "a <u>u</u> <b>b</b> <i>i</i> <s>s</s> <mark>m</mark> <kbd>k</kbd> <sub>2</sub> <sup>3</sup> <small>t</small> <a href=\"https://a.b\">l</a> <span style=\"color: red; background: yellow\">c</span> <!-- no --> <x>y</x> <b>open\n\nline<br>break\n";
        assert!(laid(text).is_ok());
    }

    #[test]
    fn a_block_of_html_is_set() {
        let text = "<table>\n<tr><th>A</th><th align=\"right\">B</th></tr>\n<tr><td>1<br>2</td><td><b>x</b></td></tr>\n</table>\n\n<div align=\"center\">\n<h2>Title</h2>\n<ul><li>a</li><li>b</li></ul>\n</div>\n\n<details><summary>More</summary>Inside</details>\n\n<script>alert(1)</script>\n\n<!-- nothing -->\n\n</div>\n";
        assert!(laid(text).is_ok());
    }

    #[test]
    fn a_table_with_a_persons_widths_is_set() {
        let text = format!("| a | b |\n|{}|{}|\n| 1 | 2 |\n", "-".repeat(30), "-".repeat(70));
        assert!(laid(&text).is_ok());
    }

    #[test]
    fn html_cannot_run_typst() {
        let text = "<span style=\"color: red\">#panic(\"no\")</span>\n\n<p>#panic(\"no\")</p>\n\n| #panic(\"x\") |\n|---|\n";
        assert!(laid(text).is_ok());
    }
}

mod writing {
    use onyx_core::rhythm::widths_of;

    #[test]
    fn a_separator_of_a_hundred_dashes_says_widths() {
        assert_eq!(widths_of(&format!("|{}|{}|", "-".repeat(40), "-".repeat(60)), &[]), Some(vec![40., 60.]));
        assert_eq!(widths_of(&format!("> | :{}: | {}: |", "-".repeat(40), "-".repeat(60)), &[]), Some(vec![40., 60.]));
        assert_eq!(widths_of("|---|---|", &[]), None);
    }

    #[test]
    fn fewer_dashes_say_a_narrower_table_only_where_no_hand_wrote_them() {
        let rows = ["| Name | Age |", "| Ann | 7 |"];
        // A table Onyx narrowed: a share each, adding up to less than 100.
        assert_eq!(widths_of(&format!("| {} | {} |", "-".repeat(30), "-".repeat(12)), &rows), Some(vec![30., 12.]));
        // Typed: the same dashes in every column, or too few to be shares.
        assert_eq!(widths_of("| ------ | ------ |", &rows), None);
        assert_eq!(widths_of("| --- | ---- |", &rows), None);
        // Padded by a formatter: every row as long as the separator.
        let padded = ["| Name  | Age |", "| Ann   | 7   |"];
        assert_eq!(widths_of("| ----- | --- |", &padded), None);
        let padded = ["| 名字 | Age    |", "| Ann  | 7      |"];
        assert_eq!(widths_of("| ---- | ------ |", &padded), None);
        // Ruled off under its head, cell for cell, the rows as long as
        // their words: a table typed elsewhere or written by a model.
        let ruled = ["| Skill | Invoke as | Purpose |", "| `ph-app/` | `/ph-app` | End-to-end macOS app development |"];
        assert_eq!(widths_of("|-------|-----------|---------|", &ruled), None);
        assert_eq!(widths_of("| ----- | --------- | ------- |", &ruled), None);
        assert_eq!(widths_of("|:------|:---------:|--------:|", &ruled), None);
        assert_eq!(widths_of("> |-------|-----------|---------|", &["> | Skill | Invoke as | Purpose |"]), None);
        // The same dashes under another head are a person's widths.
        assert_eq!(widths_of("|-------|-----------|---------|", &["| A | B | C |", "| 1 | 2 | 3 |"]), Some(vec![7., 11., 9.]));
        // More than the room says nothing.
        assert_eq!(widths_of(&format!("| {} | {} |", "-".repeat(70), "-".repeat(50)), &rows), None);
    }
}

#[test]
fn renaming_a_pasted_picture_follows_its_link_from_a_folder_with_an_emoji() {
    let dir = a_vault();
    let r = dir.path();
    std::fs::create_dir_all(r.join(".onyx/assets")).unwrap();
    std::fs::create_dir_all(r.join("资料🗂️")).unwrap();
    std::fs::write(r.join(".onyx/assets/Pasted image 20261104135838.png"), "png").unwrap();
    let note = r.join("资料🗂️/代码📝.md");
    let text = "# 代码📝\n\n一张图片：\n\n![Pasted image 20261104135838](../.onyx/assets/Pasted%20image%2020261104135838.png)\n";
    std::fs::write(&note, text).unwrap();
    let old = r.join(".onyx/assets/Pasted image 20261104135838.png");
    // Found as the picture's own path, not one through the note's folder,
    // so the window knows it for an asset and renames it as one.
    assert_eq!(vault::find_file(Some(r), &note, "../.onyx/assets/Pasted%20image%2020261104135838.png"), Some(old.clone()));
    let new = vault::asset_renamed(&old, "图片1").unwrap();
    let edits = vault::relink(r, &note, text, &old, &new);
    assert_eq!(vault::apply_edits(text, &edits), "# 代码📝\n\n一张图片：\n\n![图片1](../.onyx/assets/图片1.png)\n");
    vault::rename_asset(r, &old, &new, &[]).unwrap();
    assert_eq!(std::fs::read_to_string(&note).unwrap(), "# 代码📝\n\n一张图片：\n\n![图片1](../.onyx/assets/图片1.png)\n");
}

#[test]
fn renaming_an_asset_follows_every_link_to_it() {
    let dir = a_vault();
    let r = dir.path();
    std::fs::create_dir_all(r.join(".onyx/assets")).unwrap();
    std::fs::create_dir_all(r.join("Trips")).unwrap();
    std::fs::write(r.join(".onyx/assets/Hawaii plan.pdf"), "pdf").unwrap();
    std::fs::write(r.join(".onyx/assets/map.png"), "png").unwrap();
    let note = r.join("Trips/Hawaii.md");
    let text = "\
# Hawaii

[Hawaii plan](../.onyx/assets/Hawaii%20plan.pdf#page=2) and [the plan](<../.onyx/assets/Hawaii plan.pdf>).

![[Hawaii plan.pdf|Plan]] and [[.onyx/assets/Hawaii plan.pdf]]

<a href=\"../.onyx/assets/Hawaii%20plan.pdf\">plan</a>

![map](../.onyx/assets/map.png) stays, and so does `[Hawaii plan](../.onyx/assets/Hawaii%20plan.pdf)` in code.
";
    std::fs::write(&note, text).unwrap();
    let other = r.join("Other.md");
    std::fs::write(&other, "See [Hawaii plan](.onyx/assets/Hawaii%20plan.pdf).\n").unwrap();
    let old = r.join(".onyx/assets/Hawaii plan.pdf");
    let new = vault::asset_renamed(&old, "Oahu (final)").unwrap();
    assert_eq!(new, r.join(".onyx/assets/Oahu (final).pdf"));
    // The open note's changes, from its own text, while the old file is there.
    let edits = vault::relink(r, &note, text, &old, &new);
    vault::rename_asset(r, &old, &new, &[note.clone()]).unwrap();
    assert!(new.is_file() && !old.exists());
    assert_eq!(
        vault::apply_edits(text, &edits),
        "\
# Hawaii

[Oahu (final)](../.onyx/assets/Oahu%20%28final%29.pdf#page=2) and [the plan](<../.onyx/assets/Oahu (final).pdf>).

![[Oahu (final).pdf|Plan]] and [[.onyx/assets/Oahu (final).pdf]]

<a href=\"../.onyx/assets/Oahu%20%28final%29.pdf\">plan</a>

![map](../.onyx/assets/map.png) stays, and so does `[Hawaii plan](../.onyx/assets/Hawaii%20plan.pdf)` in code.
"
    );
    // The open note's file is left for its editor; the other note is written.
    assert_eq!(std::fs::read_to_string(&note).unwrap(), text);
    assert_eq!(std::fs::read_to_string(&other).unwrap(), "See [Oahu (final)](.onyx/assets/Oahu%20%28final%29.pdf).\n");
    std::fs::write(r.join(".onyx/assets/taken.pdf"), "").unwrap();
    assert!(vault::asset_renamed(&new, "taken").is_err());
    assert!(vault::asset_renamed(&new, "a/b").is_err());
}

#[test]
fn a_note_or_folder_is_made_only_under_a_free_name_typed_for_it() {
    let dir = a_vault();
    let r = dir.path();
    assert_eq!(vault::free_stem(r, "Untitled", false), "Untitled");
    std::fs::write(r.join("Untitled.md"), "").unwrap();
    assert_eq!(vault::free_stem(r, "Untitled", false), "Untitled 1");
    assert_eq!(vault::free_stem(r, "Projects", true), "Projects 1");
    // Nothing is made until a name is given, and a taken one is refused.
    let made = vault::create(r, " Trip plan ", false).unwrap();
    assert_eq!(made, r.join("Trip plan.md"));
    assert_eq!(std::fs::read_to_string(&made).unwrap(), "");
    assert!(vault::create(r, "Trip plan", false).is_err());
    assert!(vault::create(r, "about", false).is_err());
    assert!(vault::create(r, "", false).is_err());
    assert!(vault::create(r, "a/b", false).is_err());
    assert_eq!(vault::create(r, "Notes.markdown", false).unwrap(), r.join("Notes.markdown"));
    assert!(vault::create(r, "Projects", true).is_err());
    assert!(vault::create(r, "Work", true).unwrap().is_dir());
}

#[test]
fn moving_notes_and_folders_keeps_every_link_going_where_it_went() {
    let dir = a_vault();
    let r = dir.path();
    std::fs::create_dir_all(r.join(".onyx/assets")).unwrap();
    std::fs::write(r.join(".onyx/assets/map.png"), "png").unwrap();
    std::fs::create_dir_all(r.join("Trips/Hawaii")).unwrap();
    std::fs::create_dir_all(r.join("Archive")).unwrap();
    // A note that links out by paths from its own folder.
    let trip = r.join("Trips/Hawaii/Plan.md");
    std::fs::write(&trip, "![map](../../.onyx/assets/map.png) [about](../../about.md) [[Note 2]]\n").unwrap();
    // A note that links to it three ways.
    let index = r.join("Index.md");
    std::fs::write(&index, "[plan](Trips/Hawaii/Plan.md) [[Trips/Hawaii/Plan]] [[Plan]]\n").unwrap();
    // The folder moves into Archive, the note with it.
    let open: Vec<std::path::PathBuf> = Vec::new();
    let moves = vault::move_into(r, &[r.join("Trips")], &r.join("Archive"), &open).unwrap();
    assert_eq!(moves, vec![(r.join("Trips"), r.join("Archive/Trips"))]);
    let moved = r.join("Archive/Trips/Hawaii/Plan.md");
    assert_eq!(std::fs::read_to_string(&moved).unwrap(), "![map](../../../.onyx/assets/map.png) [about](../../../about.md) [[Note 2]]\n");
    assert_eq!(std::fs::read_to_string(&index).unwrap(), "[plan](Archive/Trips/Hawaii/Plan.md) [[Archive/Trips/Hawaii/Plan]] [[Plan]]\n");
    // One already there is passed by; a taken name refuses before anything moves.
    assert!(vault::move_into(r, &[r.join("Index.md")], r, &open).unwrap().is_empty());
    std::fs::write(r.join("Archive/Index.md"), "").unwrap();
    assert!(vault::move_into(r, &[index.clone()], &r.join("Archive"), &open).is_err());
    assert!(index.is_file());
    // A folder is never put into itself.
    assert!(vault::move_into(r, &[r.join("Archive")], &r.join("Archive/Trips"), &open).unwrap().is_empty());
    // An open note's changes come from its own text, and its file is left.
    let text = "[plan](Archive/Trips/Hawaii/Plan.md) typed and not saved\n";
    let edits = vault::relink_moves(r, &index, &index, text, &[(moved.clone(), r.join("Plan.md"))]);
    assert_eq!(vault::apply_edits(text, &edits), "[plan](Plan.md) typed and not saved\n");
}

mod documents {
    use std::io::Read as _;
    use std::path::Path;

    use onyx_core::config::PdfConfig;
    use onyx_core::pdf::{Look, Note};
    use onyx_core::{docx, web};

    const EVERYTHING: &str = "---\ntags: [a]\n---\n# Field Notes\n\nWords, **bold**, *italic*, ~~gone~~, ==marked==, `code`, [a link](https://example.com), [[A Note|words]], <u>under</u> & <b>\"quoted\"</b>.\nA second line.[^1]\n\n## Two\n\n$e^{i\\pi}$\n\n$$\n\\frac{a}{b}\n$$\n\n- [ ] open\n- [x] done\n  - under it\n\n3. third\n4. fourth\n\n> A quote.\n\n| Name | N |\n|:---|--:|\n| a | 1 |\n\n```rust\nfn main() {}\n```\n\n---\n\n![A dot](dot.png)\n\n<p align=\"center\"><img src=\"dot.png\" alt=\"Half\" width=\"50%\"></p>\n\n![Gone](missing.png)\n\n<script>alert(1)</script>\n\n[^1]: A note at the end.\n";

    /// A one-pixel PNG.
    const DOT: &[u8] = &[0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 0x0D, 0x49, 0x48, 0x44, 0x52, 0, 0, 0, 1, 0, 0, 0, 1, 8, 6, 0, 0, 0, 0x1F, 0x15, 0xC4, 0x89, 0, 0, 0, 0x0D, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0xF8, 0xCF, 0xC0, 0xF0, 0x1F, 0, 0x05, 0, 0x01, 0xFF, 0x89, 0x99, 0x3D, 0x1D, 0, 0, 0, 0, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82];

    fn look() -> Look {
        Look { words: vec!["Inter".into(), "Noto Sans SC".into()], code: vec!["JetBrains Mono".into()], fallbacks: vec![], accent: "#277580".into(), link: "#1F6F79".into() }
    }

    fn with_note<T>(text: &str, f: impl FnOnce(&Note) -> T) -> T {
        let dir = tempfile::tempdir().expect("a temp folder");
        std::fs::write(dir.path().join("dot.png"), DOT).expect("written");
        let path = dir.path().join("Field Notes.md");
        f(&Note { text, title: "Field Notes", path: &path, vault: Some(dir.path()) })
    }

    fn bytes_of(zip: &[u8], name: &str) -> Option<Vec<u8>> {
        let mut archive = zip::ZipArchive::new(std::io::Cursor::new(zip)).expect("a zip");
        let mut file = archive.by_name(name).ok()?;
        let mut out = Vec::new();
        file.read_to_end(&mut out).expect("read");
        Some(out)
    }

    fn part(zip: &[u8], name: &str) -> Option<String> {
        bytes_of(zip, name).map(|b| String::from_utf8(b).expect("text"))
    }

    #[test]
    fn a_word_document_holds_the_note_and_its_picture() {
        let o = PdfConfig { contents: true, ..PdfConfig::default() };
        let bytes = with_note(EVERYTHING, |note| docx::write(note, &look(), &o)).expect("written");
        let document = part(&bytes, "word/document.xml").expect("the document");
        for words in ["Field Notes", "bold", "A second line.", "fn main() {}", "\\frac{a}{b}", "&amp; ", "&quot;quoted&quot;"] {
            assert!(document.contains(words), "{words} is in the document");
        }
        // The name is the note's own heading, not printed twice; the
        // script and the YAML header are left out.
        assert!(!document.contains("w:val=\"Title\""));
        assert!(!document.contains("alert") && !document.contains("tags:"));
        assert!(document.contains("<w:footnoteReference w:id=\"1\"/>"));
        assert!(part(&bytes, "word/footnotes.xml").expect("the footnotes").contains("A note at the end."));
        assert!(document.contains("TOC \\o"));
        // The picture goes in once though named twice; the missing one is
        // its words.
        assert_eq!(bytes_of(&bytes, "word/media/image1.png").as_deref(), Some(DOT));
        assert!(bytes_of(&bytes, "word/media/image2.png").is_none());
        // The two formulas are set as the PDF sets them, each a picture
        // of its own, its LaTeX the picture's words.
        assert!(bytes_of(&bytes, "word/media/math1.png").is_some() && bytes_of(&bytes, "word/media/math2.png").is_some());
        assert_eq!(document.matches("<w:drawing>").count(), 4);
        assert!(document.contains(">Gone<"));
        assert!(part(&bytes, "word/numbering.xml").expect("the numbering").contains("<w:start w:val=\"3\"/>"));
    }

    #[test]
    fn a_bullet_is_a_quiet_dash_in_word_and_a_hairline_on_the_web() {
        let text = "- one\n  - under it\n\n1. first\n   - under a number\n\n- [ ] a task\n- plain among tasks\n";
        let bytes = with_note(text, |note| docx::write(note, &look(), &PdfConfig::default())).expect("written");
        let numbering = part(&bytes, "word/numbering.xml").expect("the numbering");
        assert!(numbering.contains("<w:numFmt w:val=\"bullet\"/><w:lvlText w:val=\"–\"/>"));
        assert!(numbering.contains("<w:rPr><w:color w:val=\"77746B\"/></w:rPr>"));
        assert!(!numbering.contains('•') && !numbering.contains('◦') && !numbering.contains('▪'));
        let page = with_note(text, |note| web::write(note, &look(), &PdfConfig::default())).expect("written");
        assert!(!page.contains("disc"));
        assert!(page.contains("ul:not(.tasks) > li::before, li.plain::before { content: \"\"; position: absolute; left: -0.95em; top: calc(0.864em - 0.5px); width: 0.55em; border-top: 1px solid #77746B; }"));
        assert!(page.contains("li ul:not(.tasks) > li::before, li li.plain::before { width: 0.35em; }"));
        assert!(page.contains("<li class=\"plain\">plain among tasks"));
    }

    #[test]
    fn a_word_document_is_set_on_the_chosen_paper() {
        let o = PdfConfig { paper: "letter".into(), landscape: true, numbers: true, ..PdfConfig::default() };
        let bytes = with_note("Words.", |note| docx::write(note, &look(), &o)).expect("written");
        let document = part(&bytes, "word/document.xml").expect("the document");
        assert!(document.contains("<w:pgSz w:w=\"15840\" w:h=\"12240\" w:orient=\"landscape\"/>"));
        assert!(part(&bytes, "word/footer1.xml").is_some());
        // The note opens without its name, so the name stands on top.
        assert!(document.contains("w:val=\"Title\""));
    }

    #[test]
    fn a_web_page_holds_the_note_and_its_picture() {
        let o = PdfConfig { contents: true, color: false, ..PdfConfig::default() };
        let page = with_note(EVERYTHING, |note| web::write(note, &look(), &o)).expect("written");
        assert!(page.starts_with("<!doctype html>"));
        assert!(page.contains("<title>Field Notes</title>"));
        assert!(page.contains("<strong>bold</strong>") && page.contains("<mark>marked</mark>") && page.contains("<s>gone</s>"));
        assert!(page.contains("<a href=\"https://example.com\">a link</a>"));
        assert!(page.contains("&amp; <strong>&quot;quoted&quot;</strong>"));
        assert!(page.contains("A second line.") && page.contains("<br>"));
        assert!(page.contains("<ol start=\"3\">"));
        assert!(page.contains("<input type=\"checkbox\" disabled checked>"));
        assert!(page.contains("src=\"data:image/png;base64,iVBORw0KGgo"));
        assert!(page.contains("style=\"width: 50%\"") && page.contains("text-align: center"));
        assert!(page.contains("<nav class=\"contents\">") && page.contains("href=\"#two\""));
        assert!(page.contains("id=\"note-1\"") && page.contains("href=\"#ref-1\""));
        assert!(!page.contains("alert(1)") && !page.contains("tags:"));
        // The formulas are set as the PDF sets them, on the words' line,
        // their LaTeX the pictures' words.
        assert!(page.contains("<img class=\"math\"") && page.contains("alt=\"\\frac{a}{b}\"") && page.contains("vertical-align: -"));
        assert!(!page.contains("<code class=\"math"));
        // The note opens with its name, which is not printed twice.
        assert!(!page.contains("class=\"title\""));
    }

    #[test]
    fn a_picture_right_under_words_stands_on_its_own() {
        // As Insert puts one in: on the line under the words.
        let page = with_note("Words over.\n![A dot](dot.png)\nand words under.\n", |note| web::write(note, &look(), &PdfConfig::default())).expect("written");
        let at = |s: &str| page.find(s).unwrap_or_else(|| panic!("{s}"));
        let (over, dot, under) = (at("<p>Words over.</p>"), at("data:image/png"), at("<p>and words under.</p>"));
        assert!(over < dot && dot < under);
    }

    #[test]
    fn a_name_without_its_extension_gets_it() {
        let dir = tempfile::tempdir().expect("a temp folder");
        let chosen = dir.path().join("Notes");
        assert_eq!(docx::output_path(&chosen), dir.path().join("Notes.docx"));
        std::fs::write(dir.path().join("Notes.html"), "").expect("written");
        assert_eq!(web::output_path(&chosen), dir.path().join("Notes 1.html"));
        assert_eq!(web::output_path(Path::new("/x/Asked.html")), Path::new("/x/Asked.html"));
    }
}

// -- the files a note names, set after it ---------------------------------

mod attached {
    use std::path::Path;

    use onyx_core::attach::{self, Body};
    use onyx_core::config::PdfConfig;
    use onyx_core::pdf::{self, Look, Note};
    use onyx_core::{docx, web};

    fn carried() {
        static FACES: &[&[u8]] = &[
            include_bytes!("../../onyx-app/assets/fonts/Inter-Regular.ttf"),
            include_bytes!("../../onyx-app/assets/fonts/Inter-Bold.ttf"),
            include_bytes!("../../onyx-app/assets/fonts/Inter-SemiBold.ttf"),
            include_bytes!("../../onyx-app/assets/fonts/JetBrainsMono-Regular.ttf"),
        ];
        pdf::carry(FACES);
    }

    fn look() -> Look {
        Look { words: vec!["Inter".into()], code: vec!["JetBrains Mono".into()], fallbacks: vec![], accent: "#277580".into(), link: "#1F6F79".into() }
    }

    const MAIN: &str = "# Main\n\nSee [[Other]] and ![](files/two.pdf).\n\n![](files/dot.png)\n\nThe [code](files/run.py), [[Other|again]], a [gone](Gone.md) one, ![](files/song.mp3), and [me](Main.md).\n";

    /// A vault: the note, another note, a PDF of two pages, a picture,
    /// code and a sound.
    fn vault(dir: &Path) {
        carried();
        std::fs::create_dir_all(dir.join("files")).expect("made");
        let text = format!("Page one.\n\n{}\n\nPage two.\n", "Filler.\n\n".repeat(60));
        let two = pdf::lay_out(&Note { text: &text, title: "Two", path: &dir.join("Two.md"), vault: Some(dir) }, &look(), &PdfConfig { name: false, ..PdfConfig::default() }, "a4").expect("set");
        assert_eq!(two.pages(), 2);
        std::fs::write(dir.join("files/two.pdf"), two.pdf().expect("written")).expect("written");
        std::fs::write(dir.join("files/dot.png"), include_bytes!("../../onyx-app/assets/icon/icon-128.png")).expect("written");
        std::fs::write(dir.join("files/run.py"), "print('hi')\n").expect("written");
        std::fs::write(dir.join("files/song.mp3"), b"ID3").expect("written");
        std::fs::write(dir.join("Other.md"), "# Other\n\nIt names the [PDF](files/two.pdf) and [[Main]].\n").expect("written");
        std::fs::write(dir.join("Main.md"), MAIN).expect("written");
    }

    fn with_main<T>(f: impl FnOnce(&Note) -> T) -> T {
        let dir = tempfile::tempdir().expect("a temp folder");
        vault(dir.path());
        let path = dir.path().join("Main.md");
        f(&Note { text: MAIN, title: "Main", path: &path, vault: Some(dir.path()) })
    }

    #[test]
    fn the_files_named_come_once_in_order() {
        with_main(|note| {
            let got = attach::gather(note);
            let names: Vec<&str> = got.iter().map(|a| a.name.as_str()).collect();
            // No picture, sound, missing file or the note itself; Other once.
            assert_eq!(names, ["Other.md", "two.pdf", "run.py"]);
            assert!(matches!(got[0].body, Body::Note(_)) && got[0].title == "Other");
            assert!(matches!(got[1].body, Body::Pdf { pages: 2, .. }));
            assert!(matches!(&got[2].body, Body::File(t) if t.contains("print('hi')")));
        });
        // A note that names no file reads nothing.
        let dir = tempfile::tempdir().expect("a temp folder");
        let path = dir.path().join("Plain.md");
        assert!(attach::gather(&Note { text: "Words and [a site](https://example.com).", title: "Plain", path: &path, vault: Some(dir.path()) }).is_empty());
    }

    #[test]
    fn a_pdf_sets_them_after_the_note_with_ways_there_and_back() {
        with_main(|note| {
            let off = pdf::lay_out(note, &look(), &PdfConfig { attached: false, ..PdfConfig::default() }, "a4").expect("set");
            let on = pdf::lay_out(note, &look(), &PdfConfig::default(), "a4").expect("set");
            // The note, Other, the PDF's two pages, the code.
            assert_eq!(off.pages(), 1);
            assert_eq!(on.pages(), 5);
            let jumps = |bytes: &[u8]| bytes.windows(4).filter(|w| w == b"/XYZ").count();
            let (off, on) = (off.pdf().expect("written"), on.pdf().expect("written"));
            // A place for each part to begin and for each way back to
            // return to.
            assert!(jumps(&on) >= jumps(&off) + 6, "{} against {}", jumps(&on), jumps(&off));
            // A long page holds them all too.
            let long = pdf::lay_out(note, &look(), &PdfConfig { format: "image".into(), ..PdfConfig::default() }, "a4").expect("set");
            assert_eq!(long.pages(), 1);
        });
    }

    #[test]
    fn word_and_the_web_set_them_too() {
        with_main(|note| {
            let bytes = docx::write(note, &look(), &PdfConfig::default()).expect("written");
            let mut zip = zip::ZipArchive::new(std::io::Cursor::new(&bytes)).expect("a zip");
            let mut document = String::new();
            std::io::Read::read_to_string(&mut zip.by_name("word/document.xml").expect("the document"), &mut document).expect("read");
            for n in 0..3 {
                assert!(document.contains(&format!("w:name=\"_OnyxPart{n}\"")) && document.contains(&format!("w:anchor=\"_OnyxPart{n}\"")));
                assert!(document.contains(&format!("w:name=\"_OnyxFrom{n}\"")) && document.contains(&format!("w:anchor=\"_OnyxFrom{n}\"")));
            }
            // The PDF's two pages are pictures, after the dot.
            assert_eq!(document.matches("<w:drawing>").count(), 3);
            assert!(zip.by_name("word/media/image3.png").is_ok());

            let page = web::write(note, &look(), &PdfConfig::default()).expect("written");
            for n in 0..3 {
                assert!(page.contains(&format!("id=\"part-{n}\"")) && page.contains(&format!("href=\"#part-{n}\"")));
                assert!(page.contains(&format!("id=\"from-{n}\"")) && page.contains(&format!("href=\"#from-{n}\"")));
            }
            assert_eq!(page.matches("class=\"leaf\"").count(), 2);
            assert!(page.contains("print(&#39;hi&#39;)") || page.contains("print('hi')"));
            // Off, nothing is set after the note.
            let page = web::write(note, &look(), &PdfConfig { attached: false, ..PdfConfig::default() }).expect("written");
            assert!(!page.contains("class=\"part\""));
        });
    }
}

#[test]
fn every_folder_at_the_top_of_the_container_is_a_vault() {
    let dir = tempfile::tempdir().unwrap();
    for name in ["travel", "Books", ".hidden"] {
        std::fs::create_dir(dir.path().join(name)).unwrap();
    }
    std::fs::write(dir.path().join("loose.md"), "a note at the top").unwrap();
    let found: Vec<String> = vault::vaults_in(dir.path()).iter().map(|p| p.file_name().unwrap().to_string_lossy().to_string()).collect();
    assert_eq!(found, ["Books", "travel"]);
    // Reading them makes nothing in them: no assets folder until an asset comes.
    assert!(!vault::assets(&dir.path().join("travel")).exists());
}

#[test]
fn a_file_removed_is_held_and_comes_back_where_it_was() {
    use onyx_core::fsops::{self, Journal, Kind, Op};
    let dir = tempfile::tempdir().unwrap();
    let (vault, hold) = (dir.path().join("vault"), dir.path().join("held"));
    std::fs::create_dir_all(vault.join("trips")).unwrap();
    let note = vault.join("trips/Kyoto.md");
    std::fs::write(&note, "temples").unwrap();
    let mut journal = Journal::new(hold.clone());

    // Removed: out of the vault and in the holding folder, nothing thrown away.
    let slot = journal.slot(&note);
    fsops::move_path(&note, &slot).unwrap();
    assert!(journal.record(Op { kind: Kind::Removed, moves: vec![(note.clone(), slot.clone())] }).is_empty());
    assert!(!note.exists() && journal.holds(&slot) && std::fs::read_to_string(&slot).unwrap() == "temples");

    // Taken back: the same move the other way.
    let op = journal.take(false).unwrap();
    fsops::run(&op.run_as(false)).unwrap();
    journal.took(op, false);
    assert_eq!(std::fs::read_to_string(&note).unwrap(), "temples");
    assert!(journal.peek(false).is_none());

    // Done again, then something new done: the removal can no longer be
    // reached by ⌘⇧Z, and stays held until it falls off the list.
    let op = journal.take(true).unwrap();
    fsops::run(&op.run_as(true)).unwrap();
    journal.took(op, true);
    assert!(!note.exists());
    let op = journal.take(false).unwrap();
    fsops::run(&op.run_as(false)).unwrap();
    journal.took(op, false);
    let other = vault.join("Other.md");
    std::fs::write(&other, "").unwrap();
    let renamed = vault.join("Else.md");
    fsops::move_path(&other, &renamed).unwrap();
    assert!(journal.record(Op { kind: Kind::Renamed, moves: vec![(other, renamed)] }).is_empty());
    assert!(journal.peek(true).is_none() && note.exists());

    // A removal dropped while it holds its file hands the file over for the trash.
    let slot = journal.slot(&note);
    fsops::move_path(&note, &slot).unwrap();
    journal.record(Op { kind: Kind::Removed, moves: vec![(note.clone(), slot.clone())] });
    let op = journal.take(false).unwrap();
    fsops::run(&op.run_as(false)).unwrap();
    journal.took(op, false);
    let op = journal.take(true).unwrap();
    fsops::run(&op.run_as(true)).unwrap();
    journal.took(op, true);
    assert_eq!(journal.close(), vec![slot]);
}

#[test]
fn a_step_that_cannot_be_run_whole_leaves_everything_where_it_was() {
    use onyx_core::fsops;
    let dir = tempfile::tempdir().unwrap();
    let (a, b, taken) = (dir.path().join("a.md"), dir.path().join("b.md"), dir.path().join("taken.md"));
    for f in [&a, &b, &taken] {
        std::fs::write(f, "").unwrap();
    }
    let moves = vec![(a.clone(), dir.path().join("in/a.md")), (b.clone(), taken.clone())];
    assert!(fsops::run(&moves).is_err());
    assert!(a.exists() && b.exists() && !dir.path().join("in/a.md").exists());
}

// -- files: where they are used, and on their way in ---------------------------

fn put(root: &std::path::Path, files: &[(&str, &str)]) {
    for (name, text) in files {
        let path = root.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
}

fn rels(root: &std::path::Path, paths: impl IntoIterator<Item = std::path::PathBuf>) -> Vec<String> {
    let mut out: Vec<String> = paths.into_iter().map(|p| p.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/")).collect();
    out.sort();
    out
}

#[test]
fn every_place_a_file_is_used_is_found() {
    use onyx_core::uses::uses;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    put(
        root,
        &[
            (".onyx/assets/my map.png", "x"),
            (".onyx/assets/sub/plan.pdf", "x"),
            (".onyx/assets/alone.csv", "x"),
            ("A.md", "# A\n\n![map](.onyx/assets/my%20map.png)\n\nwords [the map](.onyx/assets/my%20map.png) here\n"),
            ("trip/B.md", "![[my map.png|300]]\n\n<img src=\"../.onyx/assets/my%20map.png\" width=\"200\">\n# under it\n\n[p](../.onyx/assets/sub/plan.pdf#page=2)\n"),
            ("C.md", "`![map](.onyx/assets/my%20map.png)`\n\n```\n![[my map.png]]\n```\n[a web one](https://x.org/my%20map.png)\n"),
            ("D.md", "by name ![[plan.pdf]]\n"),
        ],
    );
    let none = std::collections::HashMap::new();
    let map = uses(root, &root.join(".onyx/assets/my map.png"), &none);
    let at: Vec<(String, usize)> = map.places.iter().map(|u| (u.note.file_name().unwrap().to_string_lossy().to_string(), u.line)).collect();
    assert_eq!(at, [("B.md".into(), 1), ("B.md".into(), 3), ("A.md".into(), 3), ("A.md".into(), 5)]);
    // The place is the link whole.
    let b = std::fs::read_to_string(root.join("trip/B.md")).unwrap();
    assert_eq!(&b[map.places[0].at.clone()], "![[my map.png|300]]");
    assert!(b[map.places[1].at.clone()].starts_with("<img "));
    // In a folder of the assets, by its path and by its name.
    assert_eq!(uses(root, &root.join(".onyx/assets/sub/plan.pdf"), &none).places.len(), 2);
    assert!(uses(root, &root.join(".onyx/assets/alone.csv"), &none).places.is_empty());
    // A note open with changes is read as its window has it.
    let held = [(root.join("D.md"), "now [c](.onyx/assets/alone.csv)".to_string())].into_iter().collect();
    assert_eq!(uses(root, &root.join(".onyx/assets/alone.csv"), &held).places.len(), 1);
}

/// The assets of a vault, by their paths in the folder.
fn shelved(root: &std::path::Path) -> Vec<String> {
    let top = vault::assets(root);
    let mut out: Vec<String> = vault::asset_files(root).iter().map(|p| p.strip_prefix(&top).unwrap().to_string_lossy().replace('\\', "/")).collect();
    out.sort();
    out
}

/// The assets put in their places with no wait; how many were moved.
fn arrange(root: &std::path::Path, linked: &mut onyx_core::uses::Linked) -> usize {
    let (done, _) = onyx_core::shelves::arrange_closed(root, linked, &Default::default(), std::time::Duration::ZERO).unwrap();
    assert_eq!(done.failed, []);
    done.moves.len()
}

#[test]
fn the_assets_stand_in_the_folders_of_their_categories() {
    use onyx_core::uses::{uses, Linked};
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    put(
        root,
        &[
            (".onyx/assets/my map.png", "map"),
            (".onyx/assets/Trip/cover.png", "trip's"),
            (".onyx/assets/cover.png", "the top's"),
            (".onyx/assets/Scans/plan.PDF", "x"),
            (".onyx/assets/data/a.csv", "x"),
            (".onyx/assets/alone.zip", "x"),
            (".onyx/assets/in code.png", "x"),
            ("A.md", "![map](.onyx/assets/my%20map.png)\n\n`![c](.onyx/assets/in%20code.png)`\n![[cover.png]]\n"),
            ("trip/B.md", "![c](../.onyx/assets/Trip/cover.png) [p](<../.onyx/assets/Scans/plan.PDF#page=2>)\n<img src=\"../.onyx/assets/my%20map.png\" width=\"20\">\n\n| a |\n|---|\n| ![[.onyx/assets/data/a.csv\\|x]] |\n"),
        ],
    );
    let read = |p: &str| std::fs::read_to_string(root.join(p)).unwrap();
    let mut linked = Linked::default();
    assert_eq!(arrange(root, &mut linked), 7);
    assert_eq!(shelved(root), ["pdf/plan.PDF", "pictures/cover 1.png", "pictures/cover.png", "pictures/my map.png", "tables/a.csv", "unused/alone.zip", "unused/in code.png"]);
    // Every link leads where it led, and is written as it was.
    let (first, second) = if read(".onyx/assets/pictures/cover.png") == "trip's" { ("cover.png", "cover 1.png") } else { ("cover 1.png", "cover.png") };
    assert_eq!(read(&format!(".onyx/assets/pictures/{second}")), "the top's");
    assert_eq!(read("A.md"), format!("![map](.onyx/assets/pictures/my%20map.png)\n\n`![c](.onyx/assets/in%20code.png)`\n![[{second}]]\n"));
    let first = first.replace(' ', "%20");
    assert_eq!(
        read("trip/B.md"),
        format!("![c](../.onyx/assets/pictures/{first}) [p](<../.onyx/assets/pdf/plan.PDF#page=2>)\n<img src=\"../.onyx/assets/pictures/my%20map.png\" width=\"20\">\n\n| a |\n|---|\n| ![[.onyx/assets/tables/a.csv\\|x]] |\n")
    );
    // The folders they left are gone, and nothing is out of place now.
    let mut folders: Vec<String> = std::fs::read_dir(root.join(".onyx/assets")).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().to_string()).collect();
    folders.sort();
    assert_eq!(folders, ["pdf", "pictures", "tables", "unused"]);
    assert_eq!(arrange(root, &mut linked), 0);

    // A folder someone makes there is emptied into those and goes, and so
    // does one with nothing in it, in a category's folder too.
    put(root, &[(".onyx/assets/nonsense/deep/b.pdf", "x"), (".onyx/assets/pictures/mine/c.png", "x"), ("D.md", "[b](.onyx/assets/nonsense/deep/b.pdf) ![c](.onyx/assets/pictures/mine/c.png)")]);
    std::fs::create_dir_all(root.join(".onyx/assets/untitled folder/in it")).unwrap();
    std::fs::write(root.join(".onyx/assets/untitled folder/.DS_Store"), "").unwrap();
    assert!(onyx_core::shelves::prune(root, &[], onyx_core::shelves::EMPTY_STILL), "one just made is left for now");
    assert!(root.join(".onyx/assets/untitled folder").is_dir());
    assert_eq!(arrange(root, &mut linked), 2);
    assert_eq!(read("D.md"), "[b](.onyx/assets/pdf/b.pdf) ![c](.onyx/assets/pictures/c.png)");
    let dirs = |p: &str| std::fs::read_dir(root.join(p)).unwrap().flatten().filter(|e| e.path().is_dir()).count();
    assert_eq!((dirs(".onyx/assets"), dirs(".onyx/assets/pictures")), (4, 0));

    // One a note begins to use goes to its type's folder, the link with it;
    // one no note uses any more goes to the unused.
    std::fs::write(root.join("A.md"), "now [z](.onyx/assets/unused/alone.zip) and nothing else\n").unwrap();
    assert!(linked.changed(&[root.join("A.md")]) && !linked.changed(&[root.join("A.md")]));
    assert_eq!(arrange(root, &mut linked), 2);
    assert_eq!(read("A.md"), "now [z](.onyx/assets/archives/alone.zip) and nothing else\n");
    assert!(shelved(root).contains(&"archives/alone.zip".into()) && shelved(root).contains(&format!("unused/{second}")));
    // The link to it, put back, finds it there, and it goes back.
    std::fs::write(root.join("C.md"), format!("![[{second}]]\n")).unwrap();
    assert_eq!(uses(root, &root.join(".onyx/assets/unused").join(second), &Default::default()).places.len(), 1);
    assert_eq!(arrange(root, &mut linked), 1);
    assert!(shelved(root).contains(&format!("pictures/{second}")));
}

#[test]
fn a_page_and_what_it_draws_stay_together() {
    use onyx_core::uses::Linked;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    put(
        root,
        &[
            (".onyx/assets/site/index.html", "<link href=\"css/a.css\"><img src=\"img/fig%201.png\"><p>data.png</p>"),
            (".onyx/assets/site/css/a.css", "body{background:url(../img/back.png)}"),
            (".onyx/assets/site/img/fig 1.png", "1"),
            (".onyx/assets/site/img/back.png", "2"),
            (".onyx/assets/site/metadata.png", "not named"),
            (".onyx/assets/paper/main.tex", "\\includegraphics{figures/plot}"),
            (".onyx/assets/paper/figures/plot.pdf", "3"),
            (".onyx/assets/run.py", "open('table.csv')"),
            (".onyx/assets/table.csv", "4"),
            (".onyx/assets/Board.canvas", "{\"file\":\"old/place/pinned.png\"}"),
            (".onyx/assets/pinned.png", "5"),
            ("N.md", "[s](.onyx/assets/site/index.html) [r](.onyx/assets/run.py)\n"),
        ],
    );
    let mut linked = Linked::default();
    arrange(root, &mut linked);
    let tex = onyx_core::shelves::Shelf::of_type(std::path::Path::new("main.tex")).folder();
    assert_ne!(tex, "unused");
    assert_eq!(
        shelved(root),
        [
            "code/run.py",
            "html/site/css/a.css",
            "html/site/img/back.png",
            "html/site/img/fig 1.png",
            "html/site/index.html",
            // What a canvas or a script names is in use, in its own place.
            "pictures/pinned.png",
            "tables/table.csv",
            "unused/Board.canvas",
            "unused/metadata.png",
            "unused/paper/figures/plot.pdf",
            "unused/paper/main.tex",
        ]
    );
    assert_eq!(std::fs::read_to_string(root.join("N.md")).unwrap(), "[s](.onyx/assets/html/site/index.html) [r](.onyx/assets/code/run.py)\n");
    assert_eq!(arrange(root, &mut linked), 0);
    // Out of use it goes whole, and comes back whole.
    std::fs::write(root.join("N.md"), "nothing\n").unwrap();
    arrange(root, &mut linked);
    assert!(shelved(root).contains(&"unused/site/img/fig 1.png".into()) && shelved(root).contains(&"unused/site/index.html".into()));
    std::fs::write(root.join("N.md"), "![[index.html]]\n").unwrap();
    arrange(root, &mut linked);
    assert!(shelved(root).contains(&"html/site/img/fig 1.png".into()) && shelved(root).contains(&"html/site/css/a.css".into()));
    assert_eq!(arrange(root, &mut linked), 0);
}

#[test]
fn an_asset_is_put_in_its_place_with_care() {
    use onyx_core::shelves::{plan, STILL};
    use onyx_core::uses::{uses, Linked};
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    put(root, &[(".onyx/assets/a.png", "x"), (".onyx/assets/b.png", "x"), (".onyx/assets/Loud.PNG", "x"), (".onyx/assets/Pictures/c.png", "x"), ("A.md", "![l](.onyx/assets/loud.png) ![c](.onyx/assets/pictures/c.png)\n")]);
    // Changed a moment ago: waited for.
    let mut linked = Linked::default();
    let none = std::collections::HashMap::new();
    let first = plan(root, &none, &mut linked, &Default::default(), STILL).unwrap();
    assert!(first.soon && first.done.moves.is_empty());
    // What is typed and not written yet counts, and one that could not be
    // moved is left alone.
    let held = [(root.join("A.md"), "![a](.onyx/assets/a.png)".to_string())].into_iter().collect();
    let skip = [root.join(".onyx/assets/b.png")].into_iter().collect();
    let found = plan(root, &held, &mut linked, &skip, std::time::Duration::ZERO).unwrap().done;
    let of = |name: &str| found.moves.iter().find(|(from, _)| from.ends_with(name)).map(|(_, to)| to.strip_prefix(vault::assets(root)).unwrap().to_string_lossy().replace('\\', "/"));
    assert_eq!((of("a.png").as_deref(), of("b.png")), (Some("pictures/a.png"), None));
    for (_, to) in &found.moves {
        std::fs::remove_file(to).unwrap();
    }
    // Where the disk finds a name in other capitals, the note draws it: it
    // is used, and the link follows. A folder of a category's name is it.
    let drawn = root.join(".onyx/assets/loud.png").is_file();
    assert_eq!(uses(root, &root.join(".onyx/assets/Loud.PNG"), &none).places.len(), drawn as usize);
    arrange(root, &mut linked);
    if drawn {
        assert_eq!(shelved(root), ["pictures/Loud.PNG", "pictures/c.png", "unused/a.png", "unused/b.png"]);
        assert_eq!(std::fs::read_to_string(root.join("A.md")).unwrap(), "![l](.onyx/assets/pictures/Loud.PNG) ![c](.onyx/assets/pictures/c.png)\n");
    }
    assert_eq!(arrange(root, &mut linked), 0);
    // One no note used, put in a note, goes back among its type first, so
    // its link is written to where it stays.
    assert_eq!(vault::copy_asset(root, &root.join(".onyx/assets/unused/a.png")).unwrap(), root.join(".onyx/assets/pictures/a.png"));
}

/// The assets are looked over for a file that came, went or was renamed and
/// for a link, and for nothing else that is written.
#[test]
fn only_what_can_move_an_asset_has_them_looked_over() {
    use onyx_core::shelves::stirred;
    use onyx_core::uses::Linked;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    put(root, &[(".onyx/assets/a.png", "x"), (".onyx/assets/b.csv", "1"), (".onyx/assets/p.html", "<p>"), ("A.md", "![a](.onyx/assets/a.png) words\n"), ("B.md", "words\n")]);
    let at = |p: &str| vec![root.join(p)];
    let mut linked = Linked::default();
    arrange(root, &mut linked);
    arrange(root, &mut linked);
    let mut asks = |p: &str| stirred(root, &at(p), &mut linked);
    // Nothing new, words alone, a file written over, and what is never listed.
    assert!(!asks("A.md") && !asks("B.md") && !asks(".onyx/assets/pictures/a.png"));
    put(root, &[("A.md", "![a](.onyx/assets/pictures/a.png) other words\n"), ("B.md", "more words\n"), (".onyx/assets/unused/b.csv", "2"), ("New.md", "a new note\n")]);
    assert!(!asks("A.md") && !asks("B.md") && !asks("New.md") && !asks(".onyx/assets/unused/b.csv"));
    assert!(!asks(".onyx/assets/unused/.DS_Store") && !asks(".onyx/folders.json") && !asks(".onyx"));
    // A link, a page, a file that came, one that went, and a folder.
    put(root, &[("B.md", "[b](.onyx/assets/unused/b.csv)\n"), (".onyx/assets/new.png", "x"), ("trip/C.md", "words\n")]);
    assert!(asks("B.md") && !asks("B.md"));
    assert!(asks(".onyx/assets/unused/p.html") && asks(".onyx/assets/new.png") && asks("trip"));
    std::fs::remove_file(root.join(".onyx/assets/unused/b.csv")).unwrap();
    std::fs::remove_file(root.join("B.md")).unwrap();
    assert!(asks(".onyx/assets/unused/b.csv") && asks("B.md"));
}

/// Move All to Trash takes what nothing uses as it is asked, a page with what
/// it draws as one, and leaves a file whose link was written a moment ago.
#[test]
fn the_unused_thrown_away_are_the_ones_nothing_uses() {
    use onyx_core::shelves::unused;
    use onyx_core::uses::Linked;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    put(root, &[(".onyx/assets/a.png", "x"), (".onyx/assets/b.csv", "1"), (".onyx/assets/site/p.html", "<img src=\"img/q.png\">"), (".onyx/assets/site/img/q.png", "x"), (".onyx/assets/z.zip", "x"), ("A.md", "![a](.onyx/assets/a.png)\n")]);
    let mut linked = Linked::default();
    arrange(root, &mut linked);
    let none = Default::default();
    let names = |found: Vec<std::path::PathBuf>| found.iter().map(|p| p.strip_prefix(root.join(".onyx/assets/unused")).unwrap().to_string_lossy().to_string()).collect::<Vec<_>>();
    assert_eq!(names(unused(root, &none, &mut linked).unwrap()), ["b.csv", "site", "z.zip"]);
    // Written in a note on the disk, and typed in one not written yet.
    put(root, &[("B.md", "[b](.onyx/assets/unused/b.csv)\n")]);
    let held = [(root.join("A.md"), "![[q.png]]".to_string())].into_iter().collect();
    assert_eq!(names(unused(root, &held, &mut linked).unwrap()), ["z.zip"]);
}

#[test]
fn what_is_loose_in_a_vault_is_told_from_what_is_not() {
    use onyx_core::intake::loose;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    put(
        root,
        &[
            ("Note.md", ""),
            ("old.markdown", ""),
            (".onyx/assets/a.png", ""),
            (".obsidian/app.json", ""),
            (".DS_Store", ""),
            ("photo.png", ""),
            ("trip/list.txt", ""),
            ("trip/paper.qmd", ""),
            ("README", ""),
            ("big.zip.crdownload", ""),
            ("~$Letter.docx", ""),
            ("Talk.key/data", ""),
            ("project/.git/HEAD", ""),
            ("project/main.rs", ""),
            ("site/node_modules/x/index.js", ""),
        ],
    );
    assert_eq!(rels(root, loose(root)), ["README", "photo.png", "trip/list.txt", "trip/paper.qmd"]);
}

#[test]
fn loose_files_go_to_their_place_and_the_links_follow() {
    use onyx_core::intake::{loose, tidy_closed};
    use onyx_core::vault::find_file;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    put(
        root,
        &[
            (".onyx/assets/photo.png", "the old one"),
            ("photo.png", "the new one"),
            ("trip/maps/a map.png", "map"),
            ("trip/list.txt", "one\ntwo"),
            ("trip/Plan.md", "![m](maps/a%20map.png) ![[photo.png]] [l](list.txt)"),
            ("Top.md", "![new](photo.png)\n![old](.onyx/assets/photo.png)\n<img src=\"trip/maps/a%20map.png\">"),
        ],
    );
    let wide: Vec<u8> = [0xFF, 0xFE].into_iter().chain("宽".encode_utf16().flat_map(u16::to_le_bytes)).collect();
    std::fs::write(root.join("wide.txt"), wide).unwrap();
    std::fs::write(root.join("odd.txt"), [0xC4, 0xE3, 0x00, 0xFF]).unwrap();
    let done = tidy_closed(root, &loose(root));
    assert!(done.failed.is_empty(), "{:?}", done.failed);
    assert_eq!(rels(root, done.notes().cloned()), ["trip/list.md", "wide.md"]);
    assert_eq!(rels(root, done.files().cloned()), [".onyx/assets/odd.txt", ".onyx/assets/photo 1.png", ".onyx/assets/trip/maps/a map.png"]);
    assert!(loose(root).is_empty(), "nothing is left loose, so nothing is moved twice");
    let read = |p: &str| std::fs::read_to_string(root.join(p)).unwrap();
    assert_eq!(read("wide.md"), "宽");
    assert_eq!(read("trip/list.md"), "one\ntwo");
    assert_eq!(read(".onyx/assets/photo.png"), "the old one", "a file there already is never written over");
    assert_eq!(read(".onyx/assets/photo 1.png"), "the new one");
    assert_eq!(read("Top.md"), "![new](.onyx/assets/photo%201.png)\n![old](.onyx/assets/photo.png)\n<img src=\".onyx/assets/trip/maps/a%20map.png\">");
    assert_eq!(read("trip/Plan.md"), "![m](../.onyx/assets/trip/maps/a%20map.png) ![[photo 1.png]] [l](list.md)");
    // A bare name still finds a file that went under a folder.
    assert_eq!(find_file(Some(root), &root.join("Top.md"), "a map.png"), Some(root.join(".onyx/assets/trip/maps/a map.png")));
}

#[test]
fn files_brought_in_are_copied_to_their_places() {
    use onyx_core::intake::bring_in;
    let (outside, dir) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (from, root) = (outside.path(), dir.path());
    put(root, &[("Welcome.md", "mine"), ("trip/x.md", "")]);
    put(
        from,
        &[
            ("Welcome.md", "theirs"),
            ("todo.txt", "a\nb"),
            ("report.pdf", "pdf"),
            ("paper.qmd", "---\n"),
            ("export/Day.md", "![p](img/p%201.png) and [other](sub/Other.md)"),
            ("export/sub/Other.md", "![p](../img/p%201.png)"),
            ("export/img/p 1.png", "png"),
            ("export/.git/HEAD", "x"),
            ("pictures/one.png", "1"),
        ],
    );
    let old = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_600_000_000);
    std::fs::File::options().write(true).open(from.join("todo.txt")).unwrap().set_modified(old).unwrap();
    let items: Vec<_> = ["Welcome.md", "todo.txt", "report.pdf", "paper.qmd", "export", "pictures"].iter().map(|n| from.join(n)).collect();
    let done = bring_in(root, &items, &root.join("trip")).unwrap();
    assert!(done.failed.is_empty(), "{:?}", done.failed);
    assert_eq!(rels(root, done.notes().cloned()), ["trip/Welcome.md", "trip/export/Day.md", "trip/export/sub/Other.md", "trip/todo.md"]);
    assert_eq!(rels(root, done.files().cloned()), [".onyx/assets/export/img/p 1.png", ".onyx/assets/paper.qmd", ".onyx/assets/pictures/one.png", ".onyx/assets/report.pdf"]);
    assert!(!root.join("trip/pictures").exists(), "a folder with no notes in it makes none among the notes");
    let read = |p: &str| std::fs::read_to_string(root.join(p)).unwrap();
    assert_eq!(read("trip/export/Day.md"), "![p](../../.onyx/assets/export/img/p%201.png) and [other](sub/Other.md)");
    assert_eq!(read("trip/export/sub/Other.md"), "![p](../../../.onyx/assets/export/img/p%201.png)");
    assert_eq!(std::fs::metadata(root.join("trip/todo.md")).unwrap().modified().unwrap(), old, "the day it was written is kept");
    assert_eq!(std::fs::read_to_string(from.join("export/Day.md")).unwrap(), "![p](img/p%201.png) and [other](sub/Other.md)", "what is outside is left as it was");
    // Again: the second is beside the first, and nothing is written over.
    bring_in(root, &[from.join("Welcome.md")], root).unwrap();
    assert_eq!((read("Welcome.md"), read("Welcome 1.md")), ("mine".into(), "theirs".into()));
    // The vault itself, or what is in it, is not brought into it.
    assert_eq!(bring_in(root, &[root.join("trip"), root.to_path_buf()], root).unwrap().moves, []);
}

// -- from Obsidian ---------------------------------------------------------------

/// Every file of a folder with its words and the day it was written, to
/// tell that nothing in it changed.
fn as_it_stands(root: &std::path::Path) -> Vec<(std::path::PathBuf, Vec<u8>, std::time::SystemTime)> {
    let mut all: Vec<_> = onyx_core::vault::every_file(root).into_iter().map(|p| (p.clone(), std::fs::read(&p).unwrap(), std::fs::metadata(&p).unwrap().modified().unwrap())).collect();
    all.sort();
    all
}

#[test]
fn an_obsidian_container_becomes_an_onyx_one() {
    use onyx_core::{intake, obsidian, uses, vault};
    let (from, to) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let from = from.path();
    put(
        from,
        &[
            ("CLAUDE.md", "beside the vaults, in none of them"),
            ("Photos/not a vault.png", "x"),
            // Attachments in a folder beside each note.
            ("Daily/.obsidian/app.json", r#"{"attachmentFolderPath":"./附件"}"#),
            ("Daily/.obsidian/workspace.json", "{}"),
            ("Daily/.trash/old.md", "gone"),
            ("Daily/.DS_Store", "x"),
            ("Daily/附件/cover.png", "top cover"),
            ("Daily/Trip/附件/cover.png", "trip cover"),
            ("Daily/Trip/附件/plan (1).pdf", "pdf"),
            ("Daily/Trip/Plan.md", "![[cover.png|300]]\n![[plan (1).pdf#page=2]]\n[p](附件/plan%20(1).pdf)\n[p](<附件/plan (1).pdf>)\n![[附件/cover.png]]\n[[Home#Top|home]] [[gone.docx]] [web](https://x.org/cover.png) [me](mailto:a@b.c)\n\n`![[cover.png]]`\n"),
            ("Daily/Home.md", "---\ntitle: x\n---\n![[cover.png]]\n[[plan]] [[Trip/Plan]]\n[[trip/plan.md|it]]\n[rel](Trip/Plan.md) [bare](Plan)\n\n| a | b |\n|---|---|\n| ![[plan (1).pdf\\|100]] | ![[Trip/附件/cover.png\\|100]] |\n\n[see][ref]\n\n[ref]: Trip/附件/cover.png \"t\"\n"),
            ("Daily/Other/Plan.md", "its twin: [[Trip/Plan]] [[Plan]]\n"),
            ("Daily/Lists/todo.txt", "milk"),
            ("Daily/Lists/todo.md", "[[todo.txt]]"),
            ("Daily/Scans/a.jpeg", "in a folder of files alone"),
            ("Daily/Board.canvas", "{}"),
            // In one folder at the top, with links as paths.
            ("Work/.obsidian/app.json", r#"{"attachmentFolderPath":"Files/Attached","useMarkdownLinks":true,"newLinkFormat":"absolute"}"#),
            ("Work/Files/Attached/My Map.PNG", "map"),
            ("Work/Files/Attached/sub/data.csv", "1,2"),
            ("Work/Files/Note here.md", "![m](Files/Attached/My%20Map.PNG) [d](Attached/sub/data.csv)"),
            ("Work/Deep/er/Note.md", "![m](Files/Attached/my%20map.png)\n<img src=\"../../Files/Attached/My%20Map.PNG\" width=\"200\">\n[n](Files/Note%20here.md) ![[My Map.PNG]]"),
            ("Work/code/.git/HEAD", "ref"),
            ("Work/code/main.rs", "fn main() {}"),
            ("Work/code/shot.png", "its own"),
            ("Work/README.md", "[run](code/main.rs) ![[shot.png]]"),
            // Settings that say nothing: the vault's top.
            ("Plain/.obsidian/app.json", "{}"),
            ("Plain/photo.png", "p"),
            ("Plain/Note.md", "![[photo.png]]"),
        ],
    );
    for empty in ["Daily/Ideas", "Daily/Ideas/附件", "Daily/Other/附件"] {
        std::fs::create_dir_all(from.join(empty)).unwrap();
    }
    let long_ago = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_500_000_000);
    std::fs::File::options().write(true).open(from.join("Daily/Home.md")).unwrap().set_modified(long_ago).unwrap();
    let before = as_it_stands(from);

    let found = obsidian::look(from).unwrap();
    assert_eq!(rels(from, found.vaults().map(|p| p.to_path_buf())), ["Daily", "Plain", "Work"]);
    assert_eq!((found.notes, found.files), (9, 9));
    let progress = obsidian::Progress::default();
    let container = to.path().join("onyx");
    let report = obsidian::convert(&found, &container, Default::default(), "Before", &progress).unwrap();
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    assert_eq!((report.notes, report.files, report.vaults.len()), (9, 9, 3));
    assert!(progress.part() > 0.999, "{}", progress.part());
    assert!(as_it_stands(from) == before, "the container it comes from is as it was");
    assert_eq!(std::fs::read_dir(&container).unwrap().count(), 3, "the vaults and nothing else");

    let daily = container.join("Daily");
    assert_eq!(
        rels(&daily, vault::every_file(&daily)),
        [".onyx/assets/Board.canvas", ".onyx/assets/Scans/a.jpeg", ".onyx/assets/Trip/cover.png", ".onyx/assets/Trip/plan (1).pdf", ".onyx/assets/cover.png", "Home.md", "Lists/todo 1.md", "Lists/todo.md", "Other/Plan.md", "Trip/Plan.md"]
    );
    // A folder of attachments alone is none of the sidebar's; one the
    // person left empty is.
    assert!(daily.join("Ideas").is_dir() && !daily.join("Scans").exists() && !daily.join("Ideas/附件").exists() && !daily.join("附件").exists());
    let read = |root: &std::path::Path, p: &str| std::fs::read_to_string(root.join(p)).unwrap();
    // The one beside the note, which the name alone would not find now; and
    // a path that is one from the vault's top, which Obsidian takes first.
    assert_eq!(read(&daily, "Trip/Plan.md"), "![[.onyx/assets/Trip/cover.png|300]]\n![[plan (1).pdf#page=2]]\n[p](../.onyx/assets/Trip/plan%20%281%29.pdf)\n[p](<../.onyx/assets/Trip/plan (1).pdf>)\n![[cover.png]]\n[[Home#Top|home]] gone.docx [web](https://x.org/cover.png) [me](mailto:a@b.c)\n\n`![[cover.png]]`\n");
    assert_eq!(
        read(&daily, "Home.md"),
        "---\ntitle: x\n---\n![[cover.png]]\n[[Trip/Plan|plan]] [[Trip/Plan]]\n[[Trip/Plan.md|it]]\n[rel](Trip/Plan.md) [bare](Trip/Plan.md)\n\n| a | b |\n|---|---|\n| ![[plan (1).pdf\\|100]] | ![[.onyx/assets/Trip/cover.png\\|100]] |\n\n[see][ref]\n\n[ref]: .onyx/assets/Trip/cover.png \"t\"\n"
    );
    assert_eq!(read(&daily, "Lists/todo.md"), "[[todo 1]]");
    assert_eq!(std::fs::metadata(daily.join("Home.md")).unwrap().modified().unwrap(), long_ago);
    let none = std::collections::HashMap::new();
    assert_eq!(uses::uses(&daily, &daily.join(".onyx/assets/Trip/cover.png"), &none).places.len(), 3);
    assert_eq!(uses::uses(&daily, &daily.join(".onyx/assets/cover.png"), &none).places.len(), 2);

    let work = container.join("Work");
    assert_eq!(read(&work, "Files/Note here.md"), "![m](../.onyx/assets/My%20Map.PNG) [d](../.onyx/assets/sub/data.csv)");
    assert_eq!(read(&work, "Deep/er/Note.md"), "![m](../../.onyx/assets/My%20Map.PNG)\n<img src=\"../../.onyx/assets/My%20Map.PNG\" width=\"200\">\n[n](Files/Note%20here.md) ![[My Map.PNG]]");
    // A project with a history of its own comes whole, and stays so.
    assert_eq!(read(&work, "code/.git/HEAD"), "ref");
    assert_eq!(read(&work, "README.md"), "[run](code/main.rs) ![[shot.png]]");

    for v in &report.vaults {
        assert!(intake::loose(v).is_empty(), "nothing is left for Onyx to put in its place");
        assert!(!v.join(".obsidian").exists());
    }

    // Again: every file finds its own, and nothing is written.
    let made = as_it_stands(&container);
    assert!(found.coming(&container, Default::default()).iter().all(|c| c.meets && c.new == 0 && c.newer == 0));
    let again = obsidian::convert(&found, &container, Default::default(), "Before", &Default::default()).unwrap();
    assert_eq!(rels(&container, again.vaults), ["Daily", "Plain", "Work"]);
    assert_eq!((again.notes, again.files, again.older, again.links, again.aside), (0, 0, 0, 0, None));
    assert!(again.failed.is_empty() && again.mended.is_empty());
    assert!(as_it_stands(&container) == made);
}

#[test]
fn links_that_led_nowhere_are_mended() {
    use onyx_core::obsidian::{convert, look, How};
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    put(
        root,
        &[
            ("from/A/.obsidian/app.json", "{}"),
            ("from/A/new/map.png", "map"),
            ("from/A/one/twin.png", "1"),
            ("from/A/two/twin.png", "2"),
            ("from/A/.trash/old/deleted.pdf", "pdf"),
            ("from/B/.obsidian/app.json", "{}"),
            ("from/B/files/shared.csv", "1,2"),
            ("from/B/both.jpg", "b"),
            ("from/C/.obsidian/app.json", "{}"),
            ("from/C/both.jpg", "c"),
            ("from/B/same.mp3", "la"),
            ("from/C/same.mp3", "la"),
            ("beside.docx", "doc"),
            (
                "from/A/Note.md",
                "![[old/map.png|200]]\n![d](gone/deleted.pdf) and ![[deleted.pdf]]\n[s](shared.csv)\n[b](../../beside.docx)\n\n![[2. my_plan.docx]]\n[[plan.docx|the *plan*]] and [the plan](plan.docx \"t\") and ![](plan.docx) and ![a map|300](no.png)\n[![in](inner.png) words](plan.docx)\n| a |\n|---|\n| [[plan.docx\\|it]] |\n\n<img src=\"no.png\" width=\"10\"> <a href=\"no.pdf\">kept</a>\n![[both.jpg]] ![[same.mp3]] ![[old/twin.png]]\n",
            ),
            // None of these is a file that is missing.
            ("from/A/Left.md", "[[Not made yet]] [[sub/Not made]] ![[Not made]] [[Node.js]] [[a.b]] ![[{{title}}.png]] [x](https://a.org/no.png) [[#Here]] `![[no.png]]`\n\n[r]: no.png\n"),
        ],
    );
    let before = as_it_stands(&root.join("from"));
    let to = root.join("to");
    let report = convert(&look(&root.join("from")).unwrap(), &to, Default::default(), "Before", &Default::default()).unwrap();
    assert!(as_it_stands(&root.join("from")) == before);
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    let read = |p: &str| std::fs::read_to_string(to.join(p)).unwrap();
    assert_eq!(
        read("A/Note.md"),
        "![[map.png|200]]\n![d](.onyx/assets/deleted.pdf) and ![[deleted.pdf]]\n[s](.onyx/assets/shared.csv)\n[b](.onyx/assets/beside.docx)\n\n2\\. my\\_plan.docx\nthe *plan* and the plan and plan.docx and a map\nin words\n| a |\n|---|\n| it |\n\nno.png <a href=\"no.pdf\">kept</a>\nboth.jpg ![[same.mp3]] ![[.onyx/assets/one/twin.png]]\n"
    );
    assert_eq!(read("A/Left.md"), std::fs::read_to_string(root.join("from/A/Left.md")).unwrap());
    assert_eq!((read("A/.onyx/assets/deleted.pdf"), read("A/.onyx/assets/shared.csv"), read("A/.onyx/assets/beside.docx")), ("pdf".into(), "1,2".into(), "doc".into()));
    let told: Vec<(usize, &str, &How)> = report.mended.iter().map(|m| (m.line, m.name.as_str(), &m.how)).collect();
    let b = How::Vault("B".into());
    assert_eq!(
        told,
        [
            (1, "map.png", &How::Moved),
            (2, "deleted.pdf", &How::Trash),
            (2, "deleted.pdf", &How::Trash),
            (3, "shared.csv", &b),
            (4, "beside.docx", &How::Moved),
            (6, "2. my_plan.docx", &How::Gone),
            (7, "plan.docx", &How::Gone),
            (7, "plan.docx", &How::Gone),
            (7, "plan.docx", &How::Gone),
            (7, "no.png", &How::Gone),
            (8, "plan.docx", &How::Gone),
            (8, "inner.png", &How::Gone),
            (11, "plan.docx", &How::Gone),
            (13, "no.png", &How::Gone),
            (14, "both.jpg", &How::Gone),
            (14, "same.mp3", &b),
            (14, "twin.png", &How::Moved),
        ]
    );
    assert!(report.mended.iter().all(|m| m.note == to.join("A/Note.md")));
}

#[test]
fn what_is_and_is_not_an_obsidian_container() {
    use onyx_core::obsidian::{look, vaults_of};
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    put(
        root,
        &[
            ("plain/Note.md", ""),
            ("one/.obsidian/app.json", "{}"),
            ("one/Note.md", ""),
            // Settings by a name the person gave.
            ("named/.phone/app.json", "{}"),
            ("named/.phone/appearance.json", "{}"),
            ("named/Note.md", ""),
            ("dotted/.vscode/settings.json", "{}"),
            // A container once opened as a vault, with nothing of its own.
            ("both/.obsidian/app.json", "{}"),
            ("both/A/.obsidian/app.json", "{}"),
            ("both/B/.obsidian/app.json", "{}"),
            // And one with notes outside the vaults in it.
            ("mixed/.obsidian/app.json", "{}"),
            ("mixed/Inbox.md", ""),
            ("mixed/A/.obsidian/app.json", "{}"),
        ],
    );
    assert!(look(&root.join("plain")).is_none() && look(&root.join("dotted")).is_none() && look(&root.join("gone")).is_none());
    assert_eq!(rels(root, vaults_of(&root.join("one"))), ["one"], "a vault picked by itself");
    assert_eq!(rels(root, vaults_of(&root.join("named"))), ["named"]);
    assert_eq!(rels(root, vaults_of(&root.join("both"))), ["both/A", "both/B"]);
    assert_eq!(rels(root, vaults_of(&root.join("mixed"))), ["mixed"]);
}

#[test]
fn where_a_converted_container_goes() {
    use onyx_core::obsidian::{place, Place};
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    put(
        root,
        &[
            ("from/A/.obsidian/app.json", ""),
            ("other/B/.obsidian/app.json", ""),
            ("other/B/deep/x.md", ""),
            ("empty/.DS_Store", ""),
            ("docs/taxes/2024.pdf", ""),
            ("again/taxes/2024.pdf", ""),
            ("again/Onyx/Notes/.onyx/assets/a.png", ""),
            ("taken/onyx/src/main.rs", ""),
            ("mine/Notes/Hello.md", ""),
        ],
    );
    let at = |p: &str| root.join(p);
    let go = |p: &str, current: Option<&str>| place(&at(p), &at("from"), current.map(&at).as_deref());
    assert_eq!(go("empty", None), Place::In(at("empty"), 0));
    assert_eq!(go("new", None), Place::In(at("new"), 0));
    assert_eq!(go("docs", None), Place::In(at("docs/onyx"), 0));
    assert_eq!(go("again", None), Place::In(at("again/Onyx"), 1), "one made there before takes them in");
    assert_eq!(go("again/Onyx", None), Place::In(at("again/Onyx"), 1));
    assert_eq!(go("taken", None), Place::In(at("taken/onyx 1"), 0), "a folder of that name with other things in it");
    assert_eq!(go("again/Onyx/Notes", None), Place::In(at("again/Onyx"), 1), "a vault is the container it is in");
    assert_eq!(go("mine", None), Place::In(at("mine/onyx"), 0));
    assert_eq!(go("mine", Some("mine")), Place::In(at("mine"), 1), "Onyx's own container");
    assert_eq!(go("from", None), Place::Obsidians);
    assert_eq!(go("from/A", None), Place::Obsidians);
    assert_eq!(go("other/B/deep", None), Place::Obsidians, "nor in any vault of Obsidian's");
}

#[test]
fn a_folder_of_obsidians_is_found_in_the_one_chosen() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    put(root, &[("cloud/Obsidian/A/.obsidian/app.json", "{}"), ("cloud/Obsidian/A/Note.md", ""), ("cloud/Photos/a.png", ""), ("none/Obsidian/x.md", "")]);
    assert_eq!(onyx_core::obsidian::look(&root.join("cloud")).unwrap().folder, root.join("cloud/Obsidian"));
    assert!(onyx_core::obsidian::look(&root.join("none")).is_none());
}

/// A file's day, in days since 1970.
fn written_on(path: &std::path::Path, day: u64) {
    let at = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(day * 86_400);
    std::fs::File::options().write(true).open(path).unwrap().set_modified(at).unwrap();
}

/// An Obsidian vault and an Onyx one of its name, with files of their own,
/// and files both have, the one or the other written last.
fn two_that_meet(root: &std::path::Path) {
    put(
        root,
        &[
            ("from/Daily/.obsidian/app.json", r#"{"attachmentFolderPath":"./pics"}"#),
            ("from/Daily/Newer.md", "obsidian's, later: ![[map.png]]"),
            ("from/Daily/Older.md", "obsidian's, earlier ![[gone.png]]"),
            ("from/Daily/Alike.md", "the same"),
            ("from/Daily/Trip/Only here.md", "[[Newer]] ![[map.png]] ![[kept.png]]"),
            // Nearer to a note of Onyx's than the one its link leads to.
            ("from/Daily/Deep.md", "a twin"),
            ("from/Daily/Trip/pics/map.png", "map 2"),
            ("from/Daily/Trip/pics/legend.png", "legend"),
            ("from/Daily/code/.git/HEAD", "ref 2"),
            ("from/Daily/code/main.rs", "2"),
            ("from/Work/.obsidian/app.json", "{}"),
            ("from/Work/Plan.md", "plan"),
            ("to/daily/Newer.md", "onyx's, earlier"),
            ("to/daily/Older.md", "onyx's, later"),
            ("to/daily/Alike.md", "the same"),
            ("to/daily/Mine.md", "[[Deep]] ![[map.png]] [[Older]]"),
            ("to/daily/a/b/Deep.md", "the one meant"),
            ("to/daily/.onyx/assets/Trip/map.png", "map 1"),
            ("to/daily/.onyx/assets/kept.png", "kept"),
            ("to/daily/code/.git/HEAD", "ref 1"),
            ("to/daily/code/old.rs", "1"),
            ("to/Own/Note.md", "in no vault of Obsidian's"),
        ],
    );
    for (path, day) in [("from/Daily/Newer.md", 200), ("to/daily/Newer.md", 100), ("from/Daily/Older.md", 100), ("to/daily/Older.md", 200), ("from/Daily/Alike.md", 200), ("to/daily/Alike.md", 100), ("from/Daily/Trip/pics/map.png", 200), ("to/daily/.onyx/assets/Trip/map.png", 100), ("to/daily/Mine.md", 100), ("from/Daily/code/main.rs", 200), ("from/Daily/code/.git/HEAD", 200), ("to/daily/code/.git/HEAD", 100), ("to/daily/code/old.rs", 100)] {
        written_on(&root.join(path), day);
    }
}

#[test]
fn obsidians_vaults_are_merged_with_the_ones_there() {
    use onyx_core::{obsidian::{convert, look, Coming, Meet, Progress}, vault};
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    two_that_meet(root);
    let (from, to) = (root.join("from"), root.join("to"));
    let before = as_it_stands(&from);
    let found = look(&from).unwrap();
    // `Alike` is later by its day, and told to be the same when it is read.
    assert_eq!(found.coming(&to, Meet::Merge), [Coming { name: "daily".into(), meets: true, new: 3, newer: 4 }, Coming { name: "Work".into(), meets: false, new: 0, newer: 0 }]);
    let progress = Progress::default();
    let report = convert(&found, &to, Meet::Merge, "Before", &progress).unwrap();
    assert!(progress.part() > 0.999, "{}", progress.part());
    assert!(as_it_stands(&from) == before, "nothing is written where it comes from");
    assert!(report.failed.is_empty() && report.mended.is_empty(), "{:?} {:?}", report.failed, report.mended);
    assert_eq!((report.met, report.notes, report.files, report.older), (2, 4, 3, 3));
    assert_eq!(rels(&to, report.vaults), ["Work", "daily"]);
    let read = |p: &str| std::fs::read_to_string(to.join(p)).unwrap();
    assert_eq!(read("daily/Newer.md"), "obsidian's, later: ![[map.png]]");
    assert_eq!(read("daily/Older.md"), "onyx's, later");
    assert_eq!(read("daily/.onyx/assets/Trip/map.png"), "map 2");
    assert_eq!(read("daily/Trip/Only here.md"), "[[Newer]] ![[map.png]] ![[kept.png]]", "a file of Onyx's is found, and no link of it is mended away");
    // Onyx's own note still leads where it led, and is as old as it was.
    assert_eq!(read("daily/Mine.md"), "[[a/b/Deep|Deep]] ![[map.png]] [[Older]]");
    assert_eq!(std::fs::metadata(to.join("daily/Mine.md")).unwrap().modified().unwrap(), std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(100 * 86_400));
    // A project with a history is the one or the other, never some of each.
    assert_eq!(rels(&to, vault::every_file(&to.join("daily/code"))), ["daily/code/.git/HEAD", "daily/code/main.rs"]);
    assert_eq!(read("Own/Note.md"), "in no vault of Obsidian's");
    // What gave way is in one folder, and nothing else was left.
    assert_eq!(report.aside, Some(to.join("Before")));
    assert_eq!(rels(&to, vault::every_file(&to.join("Before"))), ["Before/daily/.onyx/assets/Trip/map.png", "Before/daily/Newer.md", "Before/daily/code/.git/HEAD", "Before/daily/code/old.rs"]);
    assert_eq!(read("Before/daily/Newer.md"), "onyx's, earlier");
    assert_eq!(std::fs::read_dir(&to).unwrap().count(), 4);
}

#[test]
fn a_note_written_while_the_rest_is_copied_stays() {
    use onyx_core::obsidian::{look, prepare, Meet, Progress};
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    two_that_meet(root);
    let to = root.join("to");
    let staged = prepare(&look(&root.join("from")).unwrap(), &to, Meet::Merge, &Progress::default()).unwrap();
    std::fs::write(to.join("daily/Newer.md"), "written just now").unwrap();
    std::fs::write(to.join("daily/Mine.md"), "this too").unwrap();
    let report = staged.settle("Before").unwrap();
    assert_eq!((report.notes, report.older), (3, 2));
    assert_eq!(std::fs::read_to_string(to.join("daily/Newer.md")).unwrap(), "written just now");
    assert_eq!(std::fs::read_to_string(to.join("daily/Mine.md")).unwrap(), "this too");
    // Let go of before it is settled, it leaves the container as it was.
    let was = as_it_stands(&to);
    drop(prepare(&look(&root.join("from")).unwrap(), &to, Meet::Replace, &Progress::default()).unwrap());
    assert!(as_it_stands(&to) == was);
}

#[test]
fn obsidians_vaults_take_the_place_of_the_ones_there() {
    use onyx_core::{obsidian::{convert, look, place, prepare, Meet, Place, Progress}, vault};
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    two_that_meet(root);
    let to = root.join("to");
    let was = as_it_stands(&to);
    let found = look(&root.join("from")).unwrap();
    assert_eq!(found.coming(&to, Meet::Replace).iter().map(|c| (c.name.as_str(), c.meets)).collect::<Vec<_>>(), [("Daily", false), ("Work", false)]);
    let report = convert(&found, &to, Meet::Replace, "Before", &Progress::default()).unwrap();
    assert_eq!((report.met, report.notes, report.files), (2, 6, 3));
    assert_eq!(rels(&to, report.vaults), ["Daily", "Work"]);
    assert!(!to.join("Own").exists() && !to.join("Daily/Mine.md").exists());
    let aside = report.aside.unwrap();
    assert!(as_it_stands(&aside).into_iter().map(|(p, bytes, day)| (to.join(p.strip_prefix(&aside).unwrap()), bytes, day)).collect::<Vec<_>>() == was, "all that was there is in one folder");
    std::fs::remove_dir_all(&aside).unwrap();
    assert_eq!(std::fs::read_dir(&to).unwrap().count(), 2);

    // Vaults that are in the container already are never met with
    // themselves, nor thrown away.
    put(root, &[("both/A/.obsidian/app.json", "{}"), ("both/A/.onyx/looks.json", "{}"), ("both/A/Note.md", "x")]);
    let both = root.join("both");
    for from in [both.join("A"), both.clone()] {
        assert_eq!(place(&both, &from, Some(&both)), Place::Obsidians);
        for meet in [Meet::Merge, Meet::Replace] {
            assert!(prepare(&look(&from).unwrap(), &both, meet, &Progress::default()).is_err());
        }
    }
    assert_eq!(rels(root, vault::every_file(&both)), ["both/A/.obsidian/app.json", "both/A/.onyx/looks.json", "both/A/Note.md"]);
}

#[test]
fn a_conversion_stopped_leaves_nothing() {
    use onyx_core::obsidian::{convert, look, Halt, Progress, STAGE};
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    put(root, &[("from/A/.obsidian/app.json", "{}"), ("from/A/Note.md", "x"), ("there/keep.txt", "mine"), (&format!("there/{STAGE}/0/half.md"), "left by a crash")]);
    let found = look(&root.join("from")).unwrap();
    let stopped = Progress::default();
    stopped.stop();
    assert_eq!(convert(&found, &root.join("docs/onyx"), Default::default(), "Before", &stopped).unwrap_err(), Halt::Stopped);
    assert!(!root.join("docs/onyx").exists());
    assert_eq!(convert(&found, &root.join("there"), Default::default(), "Before", &stopped).unwrap_err(), Halt::Stopped);
    assert_eq!(rels(root, onyx_core::vault::every_file(&root.join("there"))), ["there/keep.txt"]);
    // A locked file is copied, and its copy is not locked.
    #[cfg(target_os = "macos")]
    {
        let lock = |on: &str| assert!(std::process::Command::new("chflags").args([on]).arg(root.join("from/A/Note.md")).status().unwrap().success());
        lock("uchg");
        let done = convert(&found, &root.join("there"), Default::default(), "Before", &Progress::default()).unwrap();
        lock("nouchg");
        assert!(done.failed.is_empty(), "{:?}", done.failed);
        std::fs::write(done.vaults[0].join("Note.md"), "y").unwrap();
    }
}
