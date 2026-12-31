//! The native app and embedded console share translation catalogs.
use serde_json::{Map, Value, json};
use std::{env, fs, path::PathBuf};

fn main() {
    println!("cargo:rerun-if-changed=../locales");
    let base = PathBuf::from("../locales");
    let languages: Vec<(String, String)> =
        serde_json::from_slice(&fs::read(base.join("languages.json")).unwrap()).unwrap();
    let mut labels = Map::new();
    for (tag, _) in &languages {
        let table: Value =
            serde_json::from_slice(&fs::read(base.join(format!("{tag}.json"))).unwrap()).unwrap();
        labels.insert(tag.clone(), table);
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    fs::write(
        out.join("locales.json"),
        serde_json::to_vec(&json!({"languages":languages,"labels":labels})).unwrap(),
    )
    .unwrap();
}
