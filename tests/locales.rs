//! Exercise the shipped command line, not just the source dictionaries.
use std::process::{Command, Output};
fn launch(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rbay"))
        .args(args)
        .env_remove("RBAY_TOKEN")
        .output()
        .unwrap()
}

#[test]
fn every_locale_renders_its_overview_and_usage() {
    let list: Vec<(String, String)> =
        serde_json::from_str(include_str!("../locales/languages.json")).unwrap();
    for (tag, _) in list {
        let catalog: serde_json::Value =
            serde_json::from_slice(&std::fs::read(format!("locales/{tag}.json")).unwrap()).unwrap();
        let result = launch(&["--lang", &tag, "--probe"]);
        assert!(result.status.success(), "{tag}");
        let text = String::from_utf8(result.stdout).unwrap();
        assert!(text.contains(&format!(
            "locale={tag} · {}",
            catalog["overview"].as_str().unwrap()
        )));
        assert!(text.contains("source=demo"));
        let invalid = launch(&["--lang", &tag, "--portal"]);
        assert_eq!(invalid.status.code(), Some(2));
        assert_eq!(
            String::from_utf8(invalid.stderr).unwrap().trim(),
            catalog["cli_portal_url"].as_str().unwrap()
        );
    }
}

#[test]
fn explicit_locale_is_session_only() {
    let home = std::env::current_dir()
        .unwrap()
        .join(format!("target/locale-{}", std::process::id()));
    let dir = home.join("Library/Application Support/RBay");
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("language");
    std::fs::write(&file, "zh-HK\n").unwrap();
    let run = |args: &[&str]| {
        let result = Command::new(env!("CARGO_BIN_EXE_rbay"))
            .args(args)
            .env("HOME", &home)
            .env_remove("RBAY_TOKEN")
            .output()
            .unwrap();
        assert!(result.status.success());
        String::from_utf8(result.stdout).unwrap()
    };
    assert!(run(&["--probe"]).starts_with("locale=zh-Hant"));
    assert!(run(&["--lang", "pt-PT", "--probe"]).starts_with("locale=pt-BR"));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "zh-HK\n");
    assert!(run(&["--probe"]).starts_with("locale=zh-Hant"));
    std::fs::remove_file(file).unwrap();
    for parent in dir.ancestors().take(4) {
        std::fs::remove_dir(parent).unwrap();
    }
}
