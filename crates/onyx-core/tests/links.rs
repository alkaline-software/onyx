//! The links of a vault's notes as files and folders in it are renamed and
//! moved, by Onyx (`links`) and by another app (`names`). Each test has a vault
//! of its own in a temp folder; the lists of names go to one `ONYX_HOME`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use onyx_core::links::{self, Links};
use onyx_core::names::Names;
use onyx_core::vault;

fn a_vault(files: &[(&str, &str)]) -> tempfile::TempDir {
    static HOME: OnceLock<tempfile::TempDir> = OnceLock::new();
    HOME.get_or_init(|| {
        let home = tempfile::tempdir().unwrap();
        std::env::set_var("ONYX_HOME", home.path());
        home
    });
    let dir = tempfile::tempdir().unwrap();
    for (path, text) in files {
        put(dir.path(), path, text);
    }
    dir
}

fn put(root: &Path, path: &str, text: &str) {
    let at = root.join(path);
    std::fs::create_dir_all(at.parent().unwrap()).unwrap();
    std::fs::write(at, text).unwrap();
}

fn read(root: &Path, path: &str) -> String {
    std::fs::read_to_string(root.join(path)).unwrap()
}

/// Renamed as a person does it in the window, by its name alone.
fn rename(root: &Path, path: &str, name: &str) -> PathBuf {
    let from = root.join(path);
    let to = vault::renamed(&from, name).unwrap();
    links::carry(root, &[(from, to.clone())], &links::folders(root), &[]).unwrap();
    links::written();
    to
}

#[test]
fn every_form_of_link_follows_a_note_renamed() {
    let text = "\
[[Old]] [[Trips/Old]] [[Old#Part one]] [[Old|the plan]] [[Old.md]] [[old]]
![[Old]] ![[Old#Part one|300]]
[Old](Trips/Old.md) [the plan](Trips/Old.md#part \"a title\") [a](<Trips/Old.md>) ![Old](Trips/Old.md)
[ref][one]

<a href=\"Trips/Old.md\">there</a> <img src='Trips/Old.md'>

| a | b |
|---|---|
| [[Old]] | [[Old\\|here]] |

`[[Old]]` and [[Older]] and [[Bold]] and https://a.b/Old.md

```
[[Old]] [Old](Trips/Old.md)
```

[one]: Trips/Old.md
";
    let dir = a_vault(&[("Trips/Old.md", "# Old\n\n[[#Part one]] [[Old#Part one]] [me](Old.md)\n"), ("Index.md", text), ("Trips/Beside.md", "[Old](Old.md) [[Old]]\n"), ("Older.md", "")]);
    let r = dir.path();
    rename(r, "Trips/Old.md", "New plan");
    let want = "\
[[New plan]] [[Trips/New plan]] [[New plan#Part one]] [[New plan|the plan]] [[New plan.md]] [[New plan]]
![[New plan]] ![[New plan#Part one|300]]
[New plan](Trips/New%20plan.md) [the plan](Trips/New%20plan.md#part \"a title\") [a](<Trips/New plan.md>) ![New plan](Trips/New%20plan.md)
[ref][one]

<a href=\"Trips/New%20plan.md\">there</a> <img src='Trips/New%20plan.md'>

| a | b |
|---|---|
| [[New plan]] | [[New plan\\|here]] |

`[[Old]]` and [[Older]] and [[Bold]] and https://a.b/Old.md

```
[[Old]] [Old](Trips/Old.md)
```

[one]: Trips/New%20plan.md
";
    assert_eq!(read(r, "Index.md"), want);
    assert_eq!(read(r, "Trips/New plan.md"), "# Old\n\n[[#Part one]] [[New plan#Part one]] [me](New%20plan.md)\n");
    assert_eq!(read(r, "Trips/Beside.md"), "[New plan](New%20plan.md) [[New plan]]\n");
}

#[test]
fn paths_through_a_folder_renamed_follow_in_and_out_of_it() {
    let dir = a_vault(&[
        ("Trips/Japan/Kyoto.md", "[[Trips/Japan/Osaka]] [[Osaka]] [o](Osaka.md) [home](../../Home.md) [[Home]] ![m](../../.onyx/assets/pictures/map.png)\n"),
        ("Trips/Japan/Osaka.md", ""),
        ("Home.md", "[[Trips/Japan/Kyoto]] [[Kyoto]] [Kyoto](Trips/Japan/Kyoto.md) <a href=\"Trips/Japan/Kyoto.md\">k</a> [n](Notes/Trips.md)\n"),
        ("Notes/Trips.md", "[up](../Trips/Japan/Kyoto.md)\n"),
        (".onyx/assets/pictures/map.png", "png"),
    ]);
    let r = dir.path();
    rename(r, "Trips", "Travel log");
    assert_eq!(read(r, "Home.md"), "[[Travel log/Japan/Kyoto]] [[Kyoto]] [Kyoto](Travel%20log/Japan/Kyoto.md) <a href=\"Travel%20log/Japan/Kyoto.md\">k</a> [n](Notes/Trips.md)\n");
    assert_eq!(read(r, "Notes/Trips.md"), "[up](../Travel%20log/Japan/Kyoto.md)\n");
    assert_eq!(read(r, "Travel log/Japan/Kyoto.md"), "[[Travel log/Japan/Osaka]] [[Osaka]] [o](Osaka.md) [home](../../Home.md) [[Home]] ![m](../../.onyx/assets/pictures/map.png)\n");
}

// Windows has no name with a quote in it.
#[cfg(not(windows))]
#[test]
fn a_link_in_a_notes_properties_follows() {
    let text = "---\ntitle: it's [[Old]]\nrelated: \"[[Old]]\"\nup: '[[Trips/Old|Old]]'\nall:\n  - \"[[Old#Part|part]]\"\n  - [[Home]]\n# [[Old]]\n---\n\n[[Old]]\n";
    let dir = a_vault(&[("Trips/Old.md", ""), ("Home.md", text)]);
    let r = dir.path();
    rename(r, "Trips/Old.md", "It's \"new\"");
    assert_eq!(read(r, "Home.md"), "---\ntitle: it's [[It's \"new\"]]\nrelated: \"[[It's \\\"new\\\"]]\"\nup: '[[Trips/It''s \"new\"|It''s \"new\"]]'\nall:\n  - \"[[It's \\\"new\\\"#Part|part]]\"\n  - [[Home]]\n# [[Old]]\n---\n\n[[It's \"new\"]]\n");
    // What was escaped is read as it is meant, and written plain again.
    rename(r, "Trips/It's \"new\".md", "Plain");
    assert_eq!(read(r, "Home.md"), "---\ntitle: it's [[Plain]]\nrelated: \"[[Plain]]\"\nup: '[[Trips/Plain|Plain]]'\nall:\n  - \"[[Plain#Part|part]]\"\n  - [[Home]]\n# [[Old]]\n---\n\n[[Plain]]\n");
}

#[test]
fn a_bare_name_another_note_has_is_written_with_its_path() {
    let dir = a_vault(&[
        ("A/Plan.md", ""),
        ("Work/Deep/Old.md", ""),
        ("Home.md", "[[Old]]\n[[Old|mine]] [[Plan]] ![[Old]]\n\n| a |\n|---|\n| [[Old]] |\n"),
        ("Work/Deep/Beside.md", "[[Old]] [[Plan]]\n"),
    ]);
    let r = dir.path();
    let to = rename(r, "Work/Deep/Old.md", "Plan");
    // The other Plan is nearer the top, so a bare name would lead to it.
    assert_eq!(read(r, "Home.md"), "[[Work/Deep/Plan|Plan]]\n[[Work/Deep/Plan|mine]] [[Plan]] ![[Work/Deep/Plan]]\n\n| a |\n|---|\n| [[Work/Deep/Plan]] |\n");
    // Beside it a bare name leads to it, so the link to the other is the one
    // that needs its path now.
    assert_eq!(read(r, "Work/Deep/Beside.md"), "[[Plan]] [[A/Plan|Plan]]\n");
    // Taken back, every link leads where it did and reads as it did.
    rename(r, "Work/Deep/Plan.md", "Old");
    assert_eq!(read(r, "Home.md"), "[[Work/Deep/Old|Old]]\n[[Work/Deep/Old|mine]] [[Plan]] ![[Work/Deep/Old]]\n\n| a |\n|---|\n| [[Work/Deep/Old]] |\n");
    assert!(!to.exists());
}

#[test]
fn a_note_at_the_top_takes_a_name_and_the_others_links_keep_going_where_they_went() {
    let dir = a_vault(&[("A/Plan.md", ""), ("Old.md", ""), ("B/Note.md", "[[Plan]] [[Old]]\n"), ("A/Note.md", "[[Plan]] [[Old]] [[Nowhere]]\n")]);
    let r = dir.path();
    rename(r, "Old.md", "Plan");
    assert_eq!(read(r, "B/Note.md"), "[[A/Plan|Plan]] [[Plan]]\n");
    // From beside the other, the one at the top is told by the top.
    assert_eq!(read(r, "A/Note.md"), "[[Plan]] [[/Plan|Plan]] [[Nowhere]]\n");
    assert_eq!(vault::resolve_link(r, &r.join("A/Note.md"), "/Plan"), Some(r.join("Plan.md")));
}

#[test]
fn a_name_no_wikilink_can_hold_makes_a_markdown_link() {
    let dir = a_vault(&[("Old.md", ""), ("Home.md", "[[Old]] [[Old#Part one|part]] ![[Old|300]] [x](Old.md)\n")]);
    let r = dir.path();
    rename(r, "Old.md", "C# [notes]");
    assert_eq!(read(r, "Home.md"), "[C# \\[notes\\]](C%23%20%5Bnotes%5D.md) [part](C%23%20%5Bnotes%5D.md#Part%20one) ![C# \\[notes\\]|300](C%23%20%5Bnotes%5D.md) [x](C%23%20%5Bnotes%5D.md)\n");
    // Windows has no name with a question mark in it.
    if cfg!(windows) {
        return;
    }
    // A dot in a name is no extension, and a question mark no end of it.
    let dir = a_vault(&[("v1.2.md", ""), ("Home.md", "[[v1.2]]\n")]);
    rename(dir.path(), "v1.2.md", "Why v1.3?");
    assert_eq!(read(dir.path(), "Home.md"), "[[Why v1.3?]]\n");
    rename(dir.path(), "Why v1.3?.md", "v2.0");
    assert_eq!(read(dir.path(), "Home.md"), "[[v2.0]]\n");
}

#[test]
fn a_rename_taken_back_and_done_again_takes_the_links_along() {
    let home = "[[Old]] [[Trips/Old]] [Old](Trips/Old.md) [[Old|Old]]\n";
    let dir = a_vault(&[("Trips/Old.md", ""), ("Home.md", home)]);
    let r = dir.path();
    let (old, new) = (r.join("Trips/Old.md"), r.join("Trips/New.md"));
    let go = |from: &Path, to: &Path| links::carry(r, &[(from.to_path_buf(), to.to_path_buf())], &links::folders(r), &[]).unwrap();
    go(&old, &new);
    links::written();
    let after = "[[New]] [[Trips/New]] [New](Trips/New.md) [[New|New]]\n";
    assert_eq!(read(r, "Home.md"), after);
    go(&new, &old);
    links::written();
    assert_eq!(read(r, "Home.md"), home);
    // Several before any note is written: a note goes from the first to the last.
    go(&old, &new);
    go(&r.join("Trips"), &r.join("Travel"));
    go(&r.join("Travel/New.md"), &r.join("Travel/Newer.md"));
    put(r, "Travel/Later.md", "");
    links::written();
    assert_eq!(read(r, "Home.md"), "[[Newer]] [[Travel/Newer]] [Newer](Travel/Newer.md) [[Newer|Newer]]\n");
    // Done and taken back before that, a note is not written at all.
    let stands = || std::fs::metadata(r.join("Home.md")).unwrap().modified().unwrap();
    let was = stands();
    go(&r.join("Travel"), &r.join("Trips"));
    go(&r.join("Trips"), &r.join("Travel"));
    links::written();
    assert_eq!(stands(), was);
}

#[test]
fn a_note_open_in_a_window_is_left_to_it_and_one_opened_meanwhile_is_brought_along() {
    let dir = a_vault(&[("Old.md", ""), ("Open.md", "[[Old]]\n"), ("Shut.md", "[[Old]]\n")]);
    let r = dir.path();
    let (old, new, open) = (r.join("Old.md"), r.join("New.md"), r.join("Open.md"));
    let moves = [(old, new)];
    links::carry(r, &moves, &links::folders(r), &[open.clone()]).unwrap();
    // Asked for before the rest are written.
    links::settle(&r.join("Shut.md"));
    assert_eq!(read(r, "Shut.md"), "[[New]]\n");
    links::written();
    assert_eq!(read(r, "Open.md"), "[[Old]]\n");
    // From what the window holds, and the notes it knows.
    let held = "typed [[Old]] and [[Shut]]\n";
    let known = vec![r.join("New.md"), open.clone(), r.join("Shut.md")];
    let edits = Links::knowing(r, &moves, known).edits(&open, &open, held);
    assert_eq!(vault::apply_edits(held, &edits), "typed [[New]] and [[Shut]]\n");
}

#[test]
fn a_moved_notes_bare_link_keeps_its_note() {
    let dir = a_vault(&[("A/Plan.md", ""), ("A/Note.md", "[[Plan]] [p](Plan.md) [[Far]]\n"), ("B/Plan.md", ""), ("C/D/Far.md", "")]);
    let r = dir.path();
    links::carry(r, &[(r.join("A/Note.md"), r.join("B/Note.md"))], &links::folders(r), &[]).unwrap();
    links::written();
    assert_eq!(read(r, "B/Note.md"), "[[A/Plan|Plan]] [p](../A/Plan.md) [[Far]]\n");
}

#[cfg(any(target_os = "macos", windows))]
#[test]
fn a_name_in_other_letters_is_the_same_name() {
    let dir = a_vault(&[("plan.md", ""), ("Cafe\u{301}.md", ""), ("Home.md", "[[Plan]] [p](PLAN.md) [[Caf\u{e9}]] [c](Caf\u{e9}.md)\n")]);
    let r = dir.path();
    rename(r, "Cafe\u{301}.md", "Bar");
    rename(r, "plan.md", "Plan");
    assert_eq!(read(r, "Home.md"), "[[Plan]] [p](Plan.md) [[Bar]] [c](Bar.md)\n");
}

#[cfg(unix)]
#[test]
fn a_folder_that_cannot_be_written_in_is_said_before_anything_moves() {
    use std::os::unix::fs::PermissionsExt as _;
    let dir = a_vault(&[("Old.md", ""), ("Other.md", ""), ("Shut/Note.md", "[[Old]]\n"), ("Home.md", "[[Old]] [[Other]]\n")]);
    let r = dir.path();
    let may = |mode| std::fs::set_permissions(r.join("Shut"), std::fs::Permissions::from_mode(mode)).unwrap();
    may(0o555);
    let refused = links::carry(r, &[(r.join("Old.md"), r.join("New.md"))], &links::folders(r), &[]);
    // One that no note there links to is renamed all the same.
    let other = links::carry(r, &[(r.join("Other.md"), r.join("Another.md"))], &links::folders(r), &[]);
    links::written();
    may(0o755);
    assert!(refused.is_err() && other.is_ok());
    assert!(r.join("Old.md").is_file() && !r.join("New.md").exists());
    assert_eq!(read(r, "Home.md"), "[[Old]] [[Another]]\n");
}

// -- by another app -----------------------------------------------------------

#[cfg(unix)]
#[test]
fn a_name_given_by_another_app_is_known_and_its_links_are_mended() {
    let dir = a_vault(&[
        ("Old.md", ""),
        ("Trips/Kyoto.md", ""),
        ("Trips/Osaka.md", ""),
        ("Home.md", "[[Old]] [Old](Old.md) [[Trips/Kyoto]] [[Kyoto]] ![m](.onyx/assets/pictures/map.png)\n"),
        (".onyx/assets/pictures/map.png", "png"),
    ]);
    let r = dir.path();
    let mut names = Names::read(r);
    assert!(!names.fresh() && names.renamed().is_empty());
    let mv = |a: &str, b: &str| std::fs::rename(r.join(a), r.join(b)).unwrap();
    mv("Old.md", "New.md");
    mv("Trips", "Travel");
    mv("Travel/Osaka.md", "Travel/Nara.md");
    mv(".onyx/assets/pictures/map.png", ".onyx/assets/pictures/plan.png");
    names.heard(&[r.join("Old.md"), r.join("New.md")]);
    assert!(names.fresh() && !names.fresh());
    let moves = names.renamed();
    let pair = |a: &str, b: &str| (r.join(a), r.join(b));
    assert_eq!(moves, vec![pair(".onyx/assets/pictures/map.png", ".onyx/assets/pictures/plan.png"), pair("Old.md", "New.md"), pair("Trips", "Travel"), pair("Trips/Osaka.md", "Travel/Nara.md")]);
    let held = HashMap::new();
    // The bare name of a note whose folder has another name still finds it.
    assert_eq!(Links::after(r, &moves).broken(&held), 4);
    links::follow(r, &moves, &[]);
    links::written();
    assert_eq!(read(r, "Home.md"), "[[New]] [New](New.md) [[Travel/Kyoto]] [[Kyoto]] ![m](.onyx/assets/pictures/plan.png)\n");
    assert_eq!(Links::after(r, &moves).broken(&held), 0);
    names.settled(&moves);
    assert!(names.renamed().is_empty() && !names.waiting());
}

#[cfg(unix)]
#[test]
fn what_is_no_rename_is_not_taken_for_one() {
    let dir = a_vault(&[("A.md", "a"), ("B.md", "b"), ("C.md", "c")]);
    let r = dir.path();
    let mut names = Names::read(r);
    // Written whole, as Onyx does: another file by the same name.
    vault::write(&r.join("A.md"), "more").unwrap();
    names.heard(&[r.join("A.md")]);
    assert!(!names.fresh());
    // Written by an app that keeps the one before beside it.
    std::fs::rename(r.join("B.md"), r.join("B old.md")).unwrap();
    std::fs::write(r.join("B.md"), "more").unwrap();
    names.heard(&[r.join("B.md"), r.join("B old.md")]);
    assert!(!names.fresh());
    // Onyx's own, told as it is made.
    std::fs::rename(r.join("C.md"), r.join("D.md")).unwrap();
    names.moved(&[(r.join("C.md"), r.join("D.md"))]);
    names.heard(&[r.join("C.md"), r.join("D.md")]);
    assert!(!names.fresh());
    // The one written whole has its new number, and is known by it.
    std::fs::rename(r.join("A.md"), r.join("E.md")).unwrap();
    names.heard(&[r.join("A.md"), r.join("E.md")]);
    assert!(names.fresh());
    // Taken back by the same hand, it is as it was.
    std::fs::rename(r.join("E.md"), r.join("A.md")).unwrap();
    names.heard(&[r.join("A.md"), r.join("E.md")]);
    assert!(names.renamed().is_empty());
}

#[cfg(unix)]
#[test]
fn a_name_given_while_onyx_did_not_run_is_known_at_the_next_launch() {
    let dir = a_vault(&[("Old.md", ""), ("Home.md", "[[Old]]\n")]);
    let r = dir.path();
    let mut names = Names::read(r);
    vault::write(&r.join("Old.md"), "written since").unwrap();
    names.keep();
    drop(names);
    std::fs::rename(r.join("Old.md"), r.join("New.md")).unwrap();
    let mut names = Names::read(r);
    assert!(names.fresh());
    assert_eq!(names.renamed(), vec![(r.join("Old.md"), r.join("New.md"))]);
    // Left before it was asked about, it is found once more; after, no more.
    names.keep();
    assert!(Names::read(r).fresh());
    names.settled(&[(r.join("Old.md"), r.join("New.md"))]);
    names.keep();
    assert!(!Names::read(r).fresh());
    // Nothing of it stands in the vault.
    assert_eq!(std::fs::read_dir(r).unwrap().count(), 2);
}

/// Many notes heard at once are looked for among each other's numbers: written
/// anew each is itself, and one that took another's name is seen.
#[cfg(unix)]
#[test]
fn many_written_at_once_are_themselves_and_one_renamed_among_them_is_seen() {
    let notes: Vec<(String, String)> = (0..40).map(|i| (format!("Note {i}.md"), format!("words {i}"))).collect();
    let dir = a_vault(&notes.iter().map(|(p, t)| (p.as_str(), t.as_str())).collect::<Vec<_>>());
    let r = dir.path();
    let mut names = Names::read(r);
    let all: Vec<PathBuf> = notes.iter().map(|(p, _)| r.join(p)).collect();
    for note in &all {
        vault::write(note, "written whole").unwrap();
    }
    names.heard(&all);
    assert!(!names.fresh() && !names.waiting());
    for note in &all[..20] {
        vault::write(note, "and again").unwrap();
    }
    std::fs::rename(&all[30], r.join("Other.md")).unwrap();
    let mut heard = all.clone();
    heard.push(r.join("Other.md"));
    names.heard(&heard);
    assert!(names.fresh());
    assert_eq!(names.renamed(), [(all[30].clone(), r.join("Other.md"))]);
}

/// The list left for the next launch is written where it says something new.
#[cfg(unix)]
#[test]
fn a_list_that_says_the_same_is_not_written_again() {
    use std::os::unix::fs::MetadataExt as _;
    let dir = a_vault(&[("A.md", "a"), ("B.md", "b")]);
    let r = dir.path();
    let lists = || {
        let mut all: Vec<(PathBuf, u64)> = std::fs::read_dir(onyx_core::paths::state_dir().join("names")).unwrap().flatten().filter(|e| std::fs::read_to_string(e.path()).is_ok_and(|t| t.starts_with(&*r.to_string_lossy()))).map(|e| (e.path(), e.metadata().unwrap().ino())).collect();
        all.sort();
        all
    };
    let mut names = Names::read(r);
    names.keep();
    let was = lists();
    assert_eq!(was.len(), 1);
    names.keep();
    assert_eq!(lists(), was);
    put(r, "C.md", "c");
    names.keep();
    assert_ne!(lists(), was);
}
