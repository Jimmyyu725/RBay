//! Language selection is shared by the UI, native menus and background diagnostics.
//! 0 means system selection; explicit locales use their 1-based catalog index.
use objc2_foundation::NSLocale;
use std::{
    fs, io,
    path::PathBuf,
    sync::{
        LazyLock,
        atomic::{AtomicUsize, Ordering},
    },
};

include!(concat!(env!("OUT_DIR"), "/messages.rs"));

static CHOICE: AtomicUsize = AtomicUsize::new(0);
static SYSTEM: LazyLock<usize> = LazyLock::new(|| {
    NSLocale::preferredLanguages()
        .to_vec()
        .iter()
        .find_map(|name| resolve(&name.to_string()))
        .unwrap_or(0)
});

fn resolve(raw: &str) -> Option<usize> {
    let normalized = raw.trim().replace('_', "-").to_ascii_lowercase();
    let language = normalized.split('-').next()?;
    let code = match language {
        "zh" => {
            let has = |x| normalized.split('-').any(|part| part == x);
            if has("hant") || (!has("hans") && (has("tw") || has("hk") || has("mo"))) {
                "zh-Hant"
            } else {
                "zh-Hans"
            }
        }
        "pt" => "pt-BR",
        other => other,
    };
    LANGUAGES.iter().position(|(k, _)| *k == code)
}

pub fn choice() -> Option<usize> {
    CHOICE.load(Ordering::Relaxed).checked_sub(1)
}
pub fn active() -> usize {
    choice().unwrap_or_else(|| *SYSTEM)
}
pub fn code() -> &'static str {
    LANGUAGES[active()].0
}
pub fn native_name() -> &'static str {
    LANGUAGES[active()].1
}
fn path() -> io::Result<PathBuf> {
    crate::config::path()
        .map(|p| p.with_file_name("language"))
        .map_err(io::Error::other)
}
fn set(choice: Option<usize>) {
    CHOICE.store(choice.map_or(0, |n| n + 1), Ordering::Relaxed);
}
pub fn init() {
    let _ = *SYSTEM;
    let tag = path().and_then(fs::read_to_string).unwrap_or_default();
    set(resolve(&tag));
}
pub fn override_language(raw: &str) -> Result<(), String> {
    if raw == "system" {
        set(None);
        return Ok(());
    }
    let Some(id) = resolve(raw) else {
        let tags = LANGUAGES.iter().map(|l| l.0).collect::<Vec<_>>().join(", ");
        return Err(format!("--lang: system, {tags}"));
    };
    set(Some(id));
    Ok(())
}

pub fn select(choice: Option<usize>) -> io::Result<()> {
    set(choice);
    let file = path()?;
    let tag = choice.map_or("system", |i| LANGUAGES[i].0);
    let dir = file.parent().ok_or(io::ErrorKind::InvalidInput)?;
    use std::os::unix::fs::DirBuilderExt;
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)?;
    let tmp = file.with_extension(format!("{}.tmp", std::process::id()));
    let mut output = fs::File::create_new(&tmp)?;
    use std::io::Write;
    writeln!(output, "{tag}")?;
    fs::rename(tmp, file)
}

pub fn system_name() -> &'static str {
    LANGUAGES[*SYSTEM].1
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn aliases_follow_scripts_and_regions() {
        for (tag, code) in [
            ("zh-Hans-TW", "zh-Hans"),
            ("zh_HK", "zh-Hant"),
            ("zh-Hant-CN", "zh-Hant"),
            ("zh-TW", "zh-Hant"),
            ("zh", "zh-Hans"),
            ("en-GB", "en"),
            ("es-MX", "es"),
            ("pt-PT", "pt-BR"),
            ("ja-JP", "ja"),
        ] {
            assert_eq!(LANGUAGES[resolve(tag).unwrap()].0, code);
        }
        for bad in ["", "system", "xx", "not-a-locale"] {
            assert!(resolve(bad).is_none());
        }
    }
    #[test]
    fn distinct_supported_languages() {
        assert!(
            LANGUAGES
                .iter()
                .map(|v| v.0.split('-').next().unwrap())
                .collect::<std::collections::HashSet<_>>()
                .len()
                >= 12
        );
        for (i, (code, name)) in LANGUAGES.iter().enumerate() {
            assert_eq!(resolve(code), Some(i));
            assert!(!name.is_empty());
        }
    }
}
