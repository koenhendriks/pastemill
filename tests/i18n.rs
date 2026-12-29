use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use fancy_regex::Regex;
use pastemill::i18n::{Language, msg};

type Catalog = BTreeMap<String, String>;

fn root(folder: &str) -> Vec<std::path::PathBuf> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join(folder);
    fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().path()).collect()
}

fn catalog(path: &Path) -> Catalog {
    serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
}

fn english() -> Catalog {
    catalog(&Path::new(env!("CARGO_MANIFEST_DIR")).join("i18n/en.json"))
}

fn placeholders(text: &str) -> BTreeSet<String> {
    Regex::new("%[1-9]").unwrap().find_iter(text).map(|found| found.unwrap().as_str().to_string()).collect()
}

/// en.json is what translators work from, so it has every text the sources
/// mark, and nothing else.
#[test]
fn the_english_catalog_lists_every_text() {
    let marked = Regex::new(r#"\b(?:key|msg)\(\s*"((?:[^"\\]|\\.)*)""#).unwrap();
    let mut used = BTreeSet::new();
    for file in root("src") {
        let code = fs::read_to_string(&file).unwrap();
        used.extend(marked.captures_iter(&code).map(|found| found.unwrap().get(1).unwrap().as_str().replace("\\\"", "\"")));
    }
    let english = english();
    assert_eq!(used, english.keys().cloned().collect());
    for (key, text) in &english {
        assert_eq!(key, text);
    }
}

#[test]
fn the_other_catalogs_match_it() {
    let english = english();
    for file in root("i18n") {
        for (key, text) in catalog(&file) {
            assert!(english.contains_key(&key), "{file:?} translates what nothing uses: {key}");
            assert!(!text.is_empty(), "{file:?}: {key}");
            assert_eq!(placeholders(&key), placeholders(&text), "{file:?}: {key}");
        }
    }
}

#[test]
fn a_language_falls_back() {
    assert_eq!(Language::new("nl").tr("Copy all"), "Alles kopiëren");
    assert_eq!(Language::new("nl-BE").tr("Copy all"), "Alles kopiëren");
    assert_eq!(Language::new("xx").tr("Copy all"), "Copy all");
    assert_eq!(Language::new("").tr("Copy all"), "Copy all");
}

#[test]
fn an_argument_is_never_filled_in() {
    let text = Language::new("en").msg(&msg("Not valid %1: %2", ["%2", "a %1 b"]));
    assert_eq!(text, "Not valid %2: a %1 b");
}
