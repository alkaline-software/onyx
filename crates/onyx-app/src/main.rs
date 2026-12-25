// A release build on Windows has no console window beside it.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod ambient;
mod assets;
mod card;
mod csd;
mod editor;
mod embed;
mod emaki;
#[cfg(not(target_os = "ios"))]
mod export;
// Share in its place on an iPhone and an iPad.
#[cfg(target_os = "ios")]
#[path = "export_touch.rs"]
mod export;
mod file_undo;
#[allow(dead_code)]
mod file_icons;
mod folder_look;
mod glass;
mod fonts;
mod i18n;
mod insert;
mod langs;
mod layout;
mod licenses;
mod lines;
mod look;
mod markdown;
mod media;
mod menu;
mod menubar;
mod note_menu;
mod panel;
mod pictures;
mod scroll;
mod settings;
mod shell;
mod tabs;
mod source;
mod sublime;
mod sys;
mod tables;
mod ui_state;
mod viewer;
mod widgets;

use gpui::*;
use gpui_component::Root;

use i18n::t;
use onyx_core::config::Config;
use shell::{GoHome, ZoomIn, ZoomOut, ZoomReset, CloseTab, Escape, ExportPdf, PrintNote, FindInNote, FindNext, FindPrev, NewFolder, NewNote, NewVault, ReopenTab, Tab1, Tab2, Tab3, Tab4, Tab5, Tab6, Tab7, Tab8, Tab9, OpenSettings, ChooseContainer, FromObsidian, Shell, ToggleSearch, ToggleSidebar, ToggleSource, ToggleEmaki, KEY_CONTEXT, MIN_W};

actions!(onyx_app, [Quit, CloseWindow, Hide, HideOthers, ShowAll, Minimize, Zoom, ToggleFullScreen]);

/// A shortcut is named as the Mac has it and bound as `secondary-<key>`,
/// which gpui makes ⌘ on a Mac and Ctrl elsewhere. The editor's own keys
/// are in `editor::key_bindings`.
fn key_bindings(cx: &App) -> Vec<KeyBinding> {
    let mut keys = vec![
        crate::sys::key("secondary-shift-b", ToggleSidebar, None, cx),
        crate::sys::key("secondary-shift-h", GoHome, None, cx),
        crate::sys::key("secondary-shift-p", menubar::TogglePin, Some(menubar::CONTEXT), cx),
        // Over the main window's Open Vault…, in the note alone.
        crate::sys::key("secondary-shift-o", menubar::OpenInOnyx, Some(menubar::CONTEXT), cx),
        // The files' keys in the menu bar note, as the main window's
        // (`shell::tree_keys`): for the file chosen, in no words.
        crate::sys::key("secondary-backspace", menubar::TrashNote, Some(menubar::CONTEXT), cx),
        crate::sys::key("secondary-z", gpui_component::input::Undo, Some(menubar::CONTEXT), cx),
        crate::sys::key("secondary-shift-z", gpui_component::input::Redo, Some(menubar::CONTEXT), cx),
        crate::sys::key("secondary-n", NewNote, None, cx),
        crate::sys::key("secondary-shift-n", NewFolder, None, cx),
        crate::sys::key("secondary-shift-o", ChooseContainer, None, cx),
        crate::sys::key("secondary-shift-e", ExportPdf, None, cx),
        crate::sys::key("secondary-p", PrintNote, None, cx),
        crate::sys::key("secondary-=", ZoomIn, None, cx),
        crate::sys::key("secondary-+", ZoomIn, None, cx),
        crate::sys::key("secondary--", ZoomOut, None, cx),
        crate::sys::key("secondary-0", ZoomReset, None, cx),
        crate::sys::key("enter", export::ExportNow, Some(shell::EXPORT_CONTEXT), cx),
        crate::sys::key("left", export::PagePrev, Some(shell::EXPORT_CONTEXT), cx),
        crate::sys::key("right", export::PageNext, Some(shell::EXPORT_CONTEXT), cx),
        crate::sys::key("escape", Escape, Some(shell::EXPORT_CONTEXT), cx),
        crate::sys::key("escape", viewer::ViewerClose, Some(viewer::VIEWER_CONTEXT), cx),
        crate::sys::key("space", viewer::ViewerClose, Some(viewer::VIEWER_CONTEXT), cx),
        crate::sys::key("left", viewer::ViewerPrev, Some(viewer::VIEWER_CONTEXT), cx),
        crate::sys::key("right", viewer::ViewerNext, Some(viewer::VIEWER_CONTEXT), cx),
        crate::sys::key("secondary-k", ToggleSearch, None, cx),
        crate::sys::key("secondary-f", FindInNote, None, cx),
        crate::sys::key("secondary-g", FindNext, None, cx),
        crate::sys::key("secondary-shift-g", FindPrev, None, cx),
        crate::sys::key("escape", Escape, Some(shell::SEARCH_CONTEXT), cx),
        crate::sys::key("escape", Escape, Some(shell::FIND_CONTEXT), cx),
        crate::sys::key("escape", Escape, Some(shell::TITLE_CONTEXT), cx),
        crate::sys::key("escape", Escape, Some(KEY_CONTEXT), cx),
        crate::sys::key("escape", Escape, Some(settings::SETTINGS_CONTEXT), cx),
        crate::sys::key("escape", Escape, Some(editor::EDITOR_CONTEXT), cx),
        crate::sys::key("escape", Escape, Some("Sheet"), cx),
        crate::sys::key("secondary-,", OpenSettings, None, cx),
        crate::sys::key("secondary-w", CloseTab, None, cx),
        crate::sys::key("secondary-shift-w", CloseWindow, None, cx),
        crate::sys::key("secondary-shift-t", ReopenTab, None, cx),
        crate::sys::key("secondary-1", Tab1, None, cx),
        crate::sys::key("secondary-2", Tab2, None, cx),
        crate::sys::key("secondary-3", Tab3, None, cx),
        crate::sys::key("secondary-4", Tab4, None, cx),
        crate::sys::key("secondary-5", Tab5, None, cx),
        crate::sys::key("secondary-6", Tab6, None, cx),
        crate::sys::key("secondary-7", Tab7, None, cx),
        crate::sys::key("secondary-8", Tab8, None, cx),
        crate::sys::key("secondary-9", Tab9, None, cx),
        crate::sys::key("secondary-shift-m", ToggleSource, None, cx),
        crate::sys::key("secondary-shift-a", ToggleEmaki, None, cx),
        crate::sys::key("secondary-q", Quit, None, cx),
    ];
    keys.extend(editor::key_bindings(cx));
    keys.extend(sublime::bindings(cx));
    keys.extend(embed::key_bindings(cx));
    keys.extend(shell::tree_keys(cx));
    if cfg!(target_os = "macos") {
        keys.extend([crate::sys::key("secondary-h", Hide, None, cx), crate::sys::key("secondary-alt-h", HideOthers, None, cx), crate::sys::key("secondary-m", Minimize, None, cx), crate::sys::key("ctrl-secondary-f", ToggleFullScreen, None, cx)]);
    }
    keys
}

/// The menus, made again when the window's language changes.
pub(crate) fn app_menus() -> Vec<Menu> {
    let mac = cfg!(target_os = "macos");
    let mut app_items = vec![MenuItem::action(t("Settings…"), OpenSettings), MenuItem::separator()];
    if mac {
        app_items.extend([MenuItem::action(t("Hide Onyx"), Hide), MenuItem::action(t("Hide Others"), HideOthers), MenuItem::action(t("Show All"), ShowAll), MenuItem::separator()]);
    }
    app_items.push(MenuItem::action(t("Quit Onyx"), Quit));
    let mut menus = vec![
        Menu { name: "Onyx".into(), items: app_items, disabled: false },
        Menu {
            name: t("File").into(),
            disabled: false,
            items: vec![
                MenuItem::action(t("New Note"), NewNote),
                MenuItem::action(t("New Folder"), NewFolder),
                MenuItem::separator(),
                MenuItem::action(t("New Vault…"), NewVault),
                MenuItem::separator(),
                MenuItem::action(t("Choose Container…"), ChooseContainer),
                MenuItem::action(t("From Obsidian…"), FromObsidian),
                MenuItem::separator(),
                MenuItem::action(t("Export…"), ExportPdf),
                MenuItem::action(t("Print…"), PrintNote),
                MenuItem::separator(),
                MenuItem::action(t("Close Tab"), CloseTab),
                MenuItem::action(t("Reopen Closed Tab"), ReopenTab),
                MenuItem::action(t("Close Window"), CloseWindow),
            ],
        },
    ];
    if mac {
        menus.push(Menu {
            name: t("Edit").into(),
            disabled: false,
            items: vec![
                MenuItem::os_action(t("Undo"), gpui_component::input::Undo, OsAction::Undo),
                MenuItem::os_action(t("Redo"), gpui_component::input::Redo, OsAction::Redo),
                MenuItem::separator(),
                MenuItem::os_action(t("Cut"), gpui_component::input::Cut, OsAction::Cut),
                MenuItem::os_action(t("Copy"), gpui_component::input::Copy, OsAction::Copy),
                MenuItem::os_action(t("Paste"), gpui_component::input::Paste, OsAction::Paste),
                MenuItem::os_action(t("Select All"), gpui_component::input::SelectAll, OsAction::SelectAll),
                MenuItem::separator(),
                MenuItem::action(t("Bold"), editor::Bold),
                MenuItem::action(t("Italic"), editor::Italic),
                MenuItem::action(t("Underline"), editor::MakeUnderline),
                MenuItem::action(t("Strikethrough"), editor::MakeStrike),
                MenuItem::action(t("Code"), editor::MakeCode),
                MenuItem::action(t("Toggle Task"), editor::ToggleTask),
                MenuItem::separator(),
                MenuItem::action(t("Find…"), FindInNote),
                MenuItem::action(t("Find Next"), FindNext),
                MenuItem::action(t("Find Previous"), FindPrev),
            ],
        });
    }
    menus.push(Menu {
        name: t("View").into(),
        disabled: false,
        items: vec![MenuItem::action(t("Home"), GoHome), MenuItem::separator(), MenuItem::action(t("Markdown Source"), ToggleSource), MenuItem::action("Emaki", ToggleEmaki), MenuItem::separator(), MenuItem::action(t("Zoom In"), ZoomIn), MenuItem::action(t("Zoom Out"), ZoomOut), MenuItem::action(t("Reset Zoom"), ZoomReset), MenuItem::separator(), MenuItem::action(t("Search…"), ToggleSearch), MenuItem::separator(), MenuItem::action(t("Toggle Sidebar"), ToggleSidebar)],
    });
    menus.push(Menu { name: t("Window").into(), disabled: false, items: vec![MenuItem::action(t("Minimize"), Minimize), MenuItem::action(t("Zoom"), Zoom), MenuItem::action(t("Toggle Full Screen"), ToggleFullScreen)] });
    menus
}

/// The main window's view, for an action that reaches no view.
pub(crate) struct MainShell(pub(crate) WeakEntity<Shell>, pub(crate) AnyWindowHandle);

impl Global for MainShell {}

fn with_active_window(cx: &mut App, f: impl FnOnce(&mut Window) + 'static) {
    let Some(w) = cx.active_window() else { return };
    cx.defer(move |cx| {
        w.update(cx, |_, window, _| f(window)).ok();
    });
}

/// The remembered bounds, when their center is still on a screen, with an
/// edge within two points of the screen's usable area taken to it: a
/// window a point short of the screen showed the window behind it there.
fn remembered_bounds(cx: &App) -> Option<Bounds<Pixels>> {
    let r = ui_state::UiState::load().window?;
    let b = Bounds { origin: point(px(r.x), px(r.y)), size: size(px(r.w).max(MIN_W), px(r.h.max(480.))) };
    let center = point(b.origin.x + b.size.width / 2., b.origin.y + b.size.height / 2.);
    let display = cx.displays().into_iter().find(|d| d.bounds().contains(&center))?;
    let area = display.visible_bounds();
    let near = |a: Pixels, to: Pixels| a != to && (a - to).abs() <= px(2.);
    let (mut l, mut tp, mut r2, mut bt) = (b.left(), b.top(), b.right(), b.bottom());
    if near(l, area.left()) {
        l = area.left();
    }
    if near(tp, area.top()) {
        tp = area.top();
    }
    if near(r2, area.right()) {
        r2 = area.right();
    }
    if near(bt, area.bottom()) {
        bt = area.bottom();
    }
    Some(Bounds::from_corners(point(l, tp), point(r2, bt)))
}

pub(crate) fn open_main_window(cx: &mut App) -> anyhow::Result<WindowHandle<Root>> {
    let bounds = remembered_bounds(cx).unwrap_or_else(|| Bounds::centered(None, size(px(1080.), px(720.)), cx));
    let titlebar = if cfg!(target_os = "macos") {
        TitlebarOptions { title: None, appears_transparent: true, traffic_light_position: Some(point(px(sys::LIGHTS_ROW.0), px(sys::LIGHTS_ROW.1))) }
    } else {
        TitlebarOptions { title: Some("Onyx".into()), appears_transparent: false, traffic_light_position: None }
    };
    cx.open_window(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(titlebar),
            window_min_size: Some(size(MIN_W, px(480.))),
            // The desktop file's name, or a Linux shell shows a blank icon.
            app_id: Some("Onyx".into()),
            app_owns_titlebar_drag: true,
            ..Default::default()
        },
        |window, cx| {
            window
                .observe_window_appearance(|window, cx| {
                    let appearance = Config::load().app.appearance;
                    look::apply(&appearance, Some(window), cx);
                })
                .detach();
            look::apply(&Config::load().app.appearance, Some(window), cx);
            sys::opening(window);
            let shell = cx.new(|cx| Shell::new(window, cx));
            let focus = shell.read(cx).focus_handle().clone();
            window.focus(&focus, cx);
            // What the window remembers is written as its close button
            // closes it: on Windows and Linux that ends the app with no
            // quit to save at.
            let asked = shell.downgrade();
            window.on_window_should_close(cx, move |window, cx| {
                let _ = asked.update(cx, |s, cx| {
                    s.save_all(cx);
                    s.save_ui_now(window)
                });
                true
            });
            cx.set_global(MainShell(shell.downgrade(), window.window_handle()));
            // For a script: steps, a section of the settings, a picture.
            let go = std::env::var("ONYX_GO").ok();
            let section = std::env::var("ONYX_SETTINGS").ok();
            let shot = std::env::var_os("ONYX_SHOT").filter(|p| !p.is_empty());
            shell.update(cx, |s, cx| {
                if let Some(steps) = go.as_deref() {
                    sys::keep_on_top(window);
                    s.go(steps, window, cx);
                }
                if let Some(section) = section.as_deref() {
                    s.open_settings(Some(settings::section_named(section)), window, cx);
                }
                if let Some(path) = shot {
                    s.shoot_later(path.into(), window, cx);
                }
            });
            cx.new(|cx| Root::new(shell, window, cx))
        },
    )
}

/// The main window, opened when it is shut, with Onyx in front.
fn main_window(cx: &mut App) -> Option<(Entity<Shell>, AnyWindowHandle)> {
    let open = cx.try_global::<MainShell>().and_then(|m| Some((m.0.upgrade()?, m.1))).filter(|(_, h)| cx.windows().contains(h));
    let found = match open {
        Some(found) => Some(found),
        None => {
            if let Err(e) = open_main_window(cx) {
                eprintln!("onyx: could not open a window: {e}");
            }
            cx.try_global::<MainShell>().and_then(|m| Some((m.0.upgrade()?, m.1)))
        }
    };
    cx.activate(true);
    found
}

/// Onyx's main window in front, from the menu bar: with a note of the
/// menu bar note's in a tab (`Shell::show_from_menu`), and a link of it
/// followed.
pub(crate) fn show_in_main(note: Option<std::path::PathBuf>, link: Option<menubar::Link>, cx: &mut App) {
    let Some((shell, handle)) = main_window(cx) else { return };
    let _ = handle.update(cx, |_, window, cx| {
        window.activate_window();
        if let Some(note) = note {
            shell.update(cx, |s, cx| s.show_from_menu(note, link, window, cx));
        }
    });
}

/// The settings, from the menu bar: they are the main window's, which
/// opens first when it is shut; `about` opens them on About and looks for
/// a newer version.
fn settings_from_menu(about: bool, cx: &mut App) {
    let Some((shell, _)) = main_window(cx) else { return };
    let weak = shell.downgrade();
    shell.update(cx, |s, cx| {
        if about {
            s.settings_section = settings::section_named("about");
            s.check_updates(true, cx);
        }
    });
    cx.defer(move |cx| settings::open(weak, cx));
}

/// The menu bar item's menu, in the window's language: named again when
/// the language changes (`settings.rs`).
pub(crate) fn menu_bar_lines() {
    use sys::ItemLine;
    let line = |key: &str, title: String, icon: &'static [u8], keys: (&str, u64)| ItemLine::Item { key: key.into(), title, icon, keys: (keys.0.into(), keys.1) };
    const CMD: u64 = onyx_core::shortcut::CMD;
    sys::set_menu_bar_lines(vec![
        line("open", t("Open Onyx").to_string(), include_bytes!("../assets/icons/app-window.svg"), ("", 0)),
        ItemLine::Gap,
        line("settings", t("Settings…").to_string(), include_bytes!("../assets/icons/settings.svg"), (",", CMD)),
        line("updates", t("Check for Updates…").to_string(), include_bytes!("../assets/icons/refresh.svg"), ("", 0)),
        ItemLine::Gap,
        line("quit", t("Quit Onyx").to_string(), include_bytes!("../assets/icons/close.svg"), ("q", CMD)),
    ]);
}

/// The shortcut that opens and closes the menu bar note from any app, as
/// the settings have it; none when it is empty or cannot be read. Whether
/// the system took it.
pub(crate) fn hold_menu_bar_shortcut(cfg: &onyx_core::config::MenuBarConfig) -> bool {
    match onyx_core::shortcut::Shortcut::from_config(&cfg.shortcut) {
        Some(s) => sys::set_hot_keys(&[(1, s)]).is_empty(),
        None => {
            sys::set_hot_keys(&[]);
            true
        }
    }
}

/// The note in the menu bar, its item, its shortcut, and what the item's
/// menu does.
fn install_menu_bar(cx: &mut App) {
    let cfg = Config::load();
    let note = cx.new(menubar::MenuNote::new);
    let held = note.read(cx).held_paths.clone();
    cx.set_global(menubar::MenuBarNote(note.clone(), held));
    if let Some(mut picks) = sys::install_menu_bar(cfg.menu_bar.shown) {
        menu_bar_lines();
        let note = note.clone();
        cx.spawn(async move |cx| {
            use futures::StreamExt as _;
            while let Some(pick) = picks.next().await {
                let note = note.clone();
                let _ = cx.update(|cx| match pick {
                    sys::ItemPick::Note => note.update(cx, |n, cx| n.toggle(true, cx)),
                    sys::ItemPick::Menu => note.update(cx, |n, cx| n.close(cx)),
                    sys::ItemPick::Away => note.update(cx, |n, cx| n.pressed_away(cx)),
                    sys::ItemPick::Line(key) => match key.as_str() {
                        "open" => show_in_main(None, None, cx),
                        "settings" => settings_from_menu(false, cx),
                        "updates" => settings_from_menu(true, cx),
                        "quit" => cx.quit(),
                        _ => {}
                    },
                });
            }
        })
        .detach();
        // A menu bar manager may have left the item out of sight: once the
        // bar has settled, it is put back.
        cx.spawn(async move |cx| {
            cx.background_executor().timer(std::time::Duration::from_secs(2)).await;
            let _ = cx.update(|_| sys::heal_menu_bar());
        })
        .detach();
    }
    // The keys pressed while Settings, Menu Bar records the shortcut.
    if let Some(mut pressed) = sys::install_key_recorder() {
        cx.spawn(async move |cx| {
            use futures::StreamExt as _;
            while let Some((flags, key)) = pressed.next().await {
                let _ = cx.update(|cx| {
                    if let Some(shell) = cx.try_global::<MainShell>().and_then(|m| m.0.upgrade()) {
                        shell.update(cx, |s, cx| s.recorded(flags, key, cx));
                    }
                });
            }
        })
        .detach();
    }
    if let Some(mut presses) = sys::install_hot_keys() {
        hold_menu_bar_shortcut(&cfg.menu_bar);
        cx.spawn(async move |cx| {
            use futures::StreamExt as _;
            while presses.next().await.is_some() {
                let note = note.clone();
                let _ = cx.update(|cx| note.update(cx, |n, cx| n.toggle(false, cx)));
            }
        })
        .detach();
    }
}

fn main() {
    // Velopack's installer runs the app with a hook to answer before
    // anything else.
    #[cfg(windows)]
    velopack::VelopackApp::build().run();
    // A probe's trace to a file it names (`ONYX_TRACE=/path`, or `~/` and
    // a path in the app's home, as on a device): an app a UI test starts in
    // a simulator has no console to print to, and one on a device none a
    // probe can keep.
    #[cfg(unix)]
    if let Some(path) = onyx_core::paths::from_env("ONYX_TRACE").filter(|p| p.is_absolute()) {
        use std::os::fd::AsRawFd as _;
        unsafe extern "C" {
            fn dup2(from: i32, to: i32) -> i32;
        }
        if let Ok(file) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
            // SAFETY: the file's descriptor put in the place of the standard error's, once, before anything prints.
            unsafe { dup2(file.as_raw_fd(), 2) };
            std::mem::forget(file);
        }
    }
    let app = gpui_platform::application().with_assets(assets::Assets);
    // The app stays running with no window; a Dock click opens one.
    app.on_reopen(|cx| {
        // Opened again while running: also the way back to an item a menu
        // bar manager hid.
        sys::heal_menu_bar();
        let main = cx.try_global::<MainShell>().map(|m| m.1);
        if !main.is_some_and(|h| cx.windows().contains(&h)) {
            if let Err(e) = open_main_window(cx) {
                eprintln!("onyx: could not open a window: {e}");
            }
        }
        cx.activate(true);
    });
    app.run(move |cx: &mut App| {
        gpui_component::init(cx);
        gpui_component::tooltip::set_label(|text, window, cx| widgets::tip(text, window, cx));
        // The source's find bar speaks as the note's does.
        gpui_component::input::set_find_words(|words| match words {
            gpui_component::input::FindWords::Field => i18n::t("Find in this note").into(),
            gpui_component::input::FindWords::None => i18n::t("no matches").into(),
            gpui_component::input::FindWords::Place(n, total) => i18n::tf("{n} of {total}", &[("n", &n), ("total", &total)]).into(),
        });
        sys::install_dock_icon();
        sys::warm_icloud();
        // An iPhone's and an iPad's container is the first thing drawn.
        if cfg!(target_os = "ios") {
            sys::await_icloud(std::time::Duration::from_millis(1500));
            sys::status_bar(true);
        }
        // Link cards not shown for two months let go of, off the window's thread.
        let _ = std::thread::Builder::new().name("link cards".into()).spawn(onyx_core::link_card::prune);
        let cfg = Config::load();
        i18n::set(&i18n::chosen(&cfg.app.language));
        fonts::install(cx);
        look::install_languages();
        look::install(&cfg.app.accent, cx);
        look::apply(&cfg.app.appearance, None, cx);

        cx.on_action(|_: &Quit, cx| cx.quit());
        cx.on_action(|_: &CloseWindow, cx| with_active_window(cx, |w| w.remove_window()));
        // ⌘W in a window with no tabs to close (the settings) closes it;
        // the main window answers it first, above.
        cx.on_action(|_: &CloseTab, cx| with_active_window(cx, |w| w.remove_window()));
        cx.on_action(|_: &Minimize, cx| with_active_window(cx, |w| w.minimize_window()));
        cx.on_action(|_: &Zoom, cx| with_active_window(cx, |w| w.zoom_window()));
        cx.on_action(|_: &ToggleFullScreen, cx| with_active_window(cx, |w| w.toggle_fullscreen()));
        cx.on_action(|_: &Hide, cx| cx.hide());
        cx.on_action(|_: &HideOthers, cx| cx.hide_other_apps());
        cx.on_action(|_: &ShowAll, cx| cx.unhide_other_apps());
        cx.on_action(|_: &OpenSettings, cx| {
            let Some(shell) = cx.try_global::<MainShell>().map(|m| m.0.clone()) else { return };
            cx.defer(move |cx| settings::open(shell, cx));
        });

        let keys = key_bindings(cx);
        cx.bind_keys(keys);
        cx.set_menus(app_menus());
        file_undo::start(cx);
        panel::start(cx);

        // Opened by the system at login: in the menu bar alone, as
        // MiniNotes was; the Dock or the item's menu opens the window.
        let at_login = sys::launched_at_login() && std::env::var_os("ONYX_GO").is_none();
        install_menu_bar(cx);
        if !at_login {
            if let Err(e) = open_main_window(cx) {
                eprintln!("onyx: could not open a window: {e}");
                std::process::exit(1);
            }
            cx.activate(true);
        }
    });
}
