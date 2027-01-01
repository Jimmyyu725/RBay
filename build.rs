//! Compile the translation catalog. Keys, arity, and placeholders are checked before packaging.
use std::{collections::BTreeMap, env, fmt::Write, fs, path::PathBuf};

type Catalog = BTreeMap<String, String>;

fn slots(text: &str) -> Vec<usize> {
    let mut slots = Vec::new();
    let mut rest = text;
    while let Some((before, after)) = rest.split_once('{') {
        assert!(!before.contains('}'), "Stray closing brace: {text}");
        let (slot, next) = after.split_once('}').expect("Unclosed placeholder");
        slots.push(slot.parse().expect("Use positional placeholders, e.g. {0}"));
        rest = next;
    }
    assert!(!rest.contains('}'), "Stray closing brace: {text}");
    slots.sort_unstable();
    slots
}

fn main() {
    println!("cargo:rerun-if-changed=locales");
    let languages: Vec<(String, String)> =
        serde_json::from_slice(&fs::read("locales/languages.json").unwrap()).unwrap();
    assert_eq!(languages[0].0, "en", "First locale must be the fallback");
    let tables: Vec<Catalog> = languages
        .iter()
        .map(|(code, _)| {
            let path = format!("locales/{code}.json");
            let bytes = fs::read(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
            serde_json::from_slice(&bytes).unwrap_or_else(|e| panic!("{path}: {e}"))
        })
        .collect();
    for (i, table) in tables.iter().enumerate() {
        assert!(
            table.keys().eq(tables[0].keys()),
            "Mismatched keys: {}",
            languages[i].0
        );
    }
    let mut generated =
        format!("pub const LANGUAGES: &[(&str,&str)] = &{languages:?};\npub mod msg {{\n");
    for (key, source) in &tables[0] {
        let arity = slots(source).len();
        let expected = (0..arity).collect::<Vec<_>>();
        let args = (0..arity)
            .map(|i| format!("a{i}:impl std::fmt::Display"))
            .collect::<Vec<_>>()
            .join(",");
        let names = (0..arity)
            .map(|i| format!("a{i}"))
            .collect::<Vec<_>>()
            .join(",");
        let values: Vec<_> = tables
            .iter()
            .enumerate()
            .map(|(i, table)| {
                let value = &table[key];
                assert!(
                    !value.trim().is_empty(),
                    "Empty string {}:{key}",
                    languages[i].0
                );
                assert_eq!(
                    slots(value),
                    expected,
                    "Placeholders {}:{key}",
                    languages[i].0
                );
                value
            })
            .collect();
        if key == "local_network"
            || (key.starts_with("web_")
                && !matches!(key.as_str(), "web_console" | "web_members" | "web_sharing"))
        {
            continue;
        } // macOS permission text and web-only labels are packaged separately.
        if arity == 0 {
            writeln!(
                generated,
                "pub fn {key}()->&'static str {{ {values:?}[super::active()] }}"
            )
            .unwrap();
        } else {
            writeln!(
                generated,
                "pub fn {key}({args})->String {{ match super::active() {{"
            )
            .unwrap();
            for (i, value) in values.iter().enumerate() {
                writeln!(generated, "{i} => format!({value:?}, {names}),").unwrap();
            }
            generated.push_str("_=>unreachable!() } }\n");
        }
    }
    generated.push_str("}\n");
    let dir = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    fs::write(dir.join("messages.rs"), generated).unwrap();
}
