//! Compile the UI catalogs into a static lookup and Rust-checked format strings.
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use serde::Deserialize;

type Messages = BTreeMap<String, String>;

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Catalog {
    text: Messages,
    context: BTreeMap<String, Messages>,
    format: Messages,
}

fn merge(all: &mut Messages, entries: Messages) {
    for (english, translated) in entries {
        assert!(
            !translated.trim().is_empty(),
            "empty translation for {english:?}"
        );
        if let Some(previous) = all.insert(english.clone(), translated.clone()) {
            assert_eq!(
                previous, translated,
                "conflicting translations for {english:?}"
            );
        }
    }
}

fn read_catalog(dir: &Path) -> Catalog {
    let mut catalog = Catalog::default();
    for entry in fs::read_dir(dir).unwrap() {
        let file = entry.unwrap().path();
        if file.extension().is_none_or(|ext| ext != "toml") {
            continue;
        }
        let source = fs::read_to_string(&file).unwrap();
        let part: Catalog = toml::from_str(&source)
            .unwrap_or_else(|e| panic!("invalid UI catalog {}: {e}", file.display()));
        merge(&mut catalog.text, part.text);
        merge(&mut catalog.format, part.format);
        for (name, entries) in part.context {
            merge(catalog.context.entry(name).or_default(), entries);
        }
    }
    catalog
}

fn main() {
    println!("cargo:rerun-if-changed=locales");
    let mut labels = String::from(
        "fn label<'a>(locale: &str, source: &'a str) -> &'a str { match (locale, source) {\n",
    );
    let mut contexts = String::from(
        "fn contextual_label<'a>(locale: &str, context: &str, source: &'a str) -> &'a str { match (locale, context, source) {\n",
    );
    let mut formats: BTreeMap<String, Messages> = BTreeMap::new();
    for entry in fs::read_dir("locales").unwrap() {
        let dir = entry.unwrap().path();
        if !dir.is_dir() {
            continue;
        }
        let locale = dir.file_name().unwrap().to_str().unwrap();
        let catalog = read_catalog(&dir);
        for (english, translated) in catalog.text {
            writeln!(labels, "({locale:?}, {english:?}) => {translated:?},").unwrap();
        }
        for (name, entries) in catalog.context {
            for (english, translated) in entries {
                writeln!(
                    contexts,
                    "({locale:?}, {name:?}, {english:?}) => {translated:?},"
                )
                .unwrap();
            }
        }
        for (english, translated) in catalog.format {
            formats
                .entry(english)
                .or_default()
                .insert(locale.into(), translated);
        }
    }

    let fallback = "_ => source,\n} }\n";
    let mut code = labels + fallback + &contexts + fallback;
    code.push_str(
        "/// Format a UI message. Pass arguments explicitly so translations can reorder them.\n",
    );
    code.push_str("#[macro_export]\nmacro_rules! ui_format {\n");
    for (english, translations) in formats {
        writeln!(
            code,
            "({english:?}, $($args:tt)+) => {{ match $crate::i18n::language().tag() {{"
        )
        .unwrap();
        for (locale, translated) in translations {
            writeln!(
                code,
                "{locale:?} => ::std::format!({translated:?}, $($args)+),"
            )
            .unwrap();
        }
        writeln!(code, "_ => ::std::format!({english:?}, $($args)+),\n}} }};").unwrap();
    }
    code.push_str("($key:literal, $($args:tt)+) => { compile_error!(concat!(\"missing format template in UI catalogs: \", $key)) };\n}\n");
    let out = PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    fs::write(out.join("ui_catalog.rs"), code).unwrap();
}
