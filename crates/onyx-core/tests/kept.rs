//! What a file of settings keeps through an update, and what Onyx kept of
//! the person going to the studio's folder. One test, since both read the
//! environment.

use onyx_core::config::Config;
use onyx_core::you;

#[test]
fn settings_and_the_person_outlive_an_update() {
    let dir = tempfile::tempdir().unwrap();
    std::env::set_var("ONYX_HOME", dir.path());
    std::env::set_var("ALKALINE_YOU", dir.path().join("you"));
    let file = dir.path().join("config.json");
    let container = dir.path().join("container");
    std::fs::create_dir_all(&container).unwrap();
    std::fs::create_dir_all(dir.path().join("avatar")).unwrap();

    // One value of a shape this version cannot take leaves the rest.
    std::fs::write(&file, serde_json::json!({ "app": { "container": container, "check_updates": { "every": "day" }, "user_name": "Ada", "appearance": "dark" }, "editor": { "mono_face": "geist-mono", "check_writing": 3 } }).to_string()).unwrap();
    let cfg = Config::load();
    assert_eq!((cfg.app.appearance.as_str(), cfg.editor.mono_face.as_str()), ("dark", "geist-mono"));
    assert_eq!(cfg.app.container, container.to_string_lossy());
    assert_eq!((cfg.app.check_updates, cfg.editor.check_writing), (Config::default().app.check_updates, true));

    // The name goes to where every app of the studio reads it, once.
    Config::person_moved(|p| p);
    assert_eq!(you::read().name, "Ada");
    assert!(Config::load().app.user_name.is_empty());
    assert!(!dir.path().join("avatar").exists());
    assert_eq!(Config::load().app.appearance, "dark");
    you::set_name("Grace").unwrap();
    Config::person_moved(|p| p);
    assert_eq!(you::read().name, "Grace");
}
