//! Translations. Each language is a JSON file in `locales/`, built into the program.

use std::collections::HashMap;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};

pub struct Language {
    pub code: &'static str,
    pub name: &'static str,
    source: &'static str,
}

macro_rules! languages {
    ($($code:literal $name:literal),* $(,)?) => {
        pub const LANGUAGES: &[Language] = &[$(Language {
            code: $code,
            name: $name,
            source: include_str!(concat!("../locales/", $code, ".json")),
        }),*];
    };
}

// English is first, since it's the fallback.
languages! {
    "en" "English",
    "es" "Español",
    "pt-BR" "Português (Brasil)",
    "fr" "Français",
    "de" "Deutsch",
    "it" "Italiano",
    "ru" "Русский",
    "ja" "日本語",
    "ko" "한국어",
    "zh-CN" "简体中文",
}

type Table = HashMap<&'static str, String>;

static CURRENT: AtomicUsize = AtomicUsize::new(0);

fn tables() -> &'static Vec<Table> {
    static TABLES: OnceLock<Vec<Table>> = OnceLock::new();
    TABLES.get_or_init(|| LANGUAGES.iter().map(|l| serde_json::from_str(l.source).expect(l.code)).collect())
}

/// Chooses a language by its code, or by the system's if `None`.
pub fn set_language(code: Option<&str>) {
    let index = code.map_or_else(|| find(&crate::platform::locale()), find);
    CURRENT.store(index, Ordering::Relaxed);
}

/// The best match for a locale such as `es-MX`, `pt_BR.UTF-8` or `zh-TW`.
fn find(locale: &str) -> usize {
    let locale = locale.replace('_', "-").to_lowercase();
    let short = |s: &str| s.split(['-', '.']).next().unwrap_or_default().to_lowercase();
    LANGUAGES
        .iter()
        .position(|l| locale.starts_with(&l.code.to_lowercase()))
        .or_else(|| LANGUAGES.iter().position(|l| short(l.code) == short(&locale)))
        .unwrap_or(0)
}

/// The text for `key` in the current language, or else in English.
pub fn t(key: &'static str) -> &'static str {
    let tables = tables();
    tables[CURRENT.load(Ordering::Relaxed)].get(key).or_else(|| tables[0].get(key)).map_or(key, |s| s)
}

/// `t` with `{}` replaced by `value`.
pub fn tf(key: &'static str, value: impl std::fmt::Display) -> String {
    t(key).replacen("{}", &value.to_string(), 1)
}

/// "1 item" or "5 items".
pub fn items(n: usize) -> String {
    if n == 1 { t("ui.items_one").to_string() } else { tf("ui.items", n) }
}

/// "1 selected" or "5 selected".
pub fn selected(n: usize) -> String {
    if n == 1 { t("ui.selected_one").to_string() } else { tf("ui.selected", n) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_language_is_complete() {
        let english = &tables()[0];
        for (language, table) in LANGUAGES.iter().zip(tables()) {
            for (key, text) in english {
                let translated = table.get(key).unwrap_or_else(|| panic!("{} lacks {key}", language.code));
                assert!(!translated.trim().is_empty(), "{} {key}", language.code);
                let holes = |s: &str| s.matches("{}").count();
                assert_eq!(holes(text), holes(translated), "{} {key}", language.code);
            }
            assert_eq!(table.len(), english.len(), "{} has unknown keys", language.code);
        }
    }

    #[test]
    fn every_key_in_the_source_exists() {
        let sources = [
            include_str!("model.rs"),
            include_str!("ops.rs"),
            include_str!("ui/mod.rs"),
            include_str!("ui/files.rs"),
            include_str!("ui/chrome.rs"),
            include_str!("ui/dialogs.rs"),
            include_str!("ui/details.rs"),
            include_str!("ui/tools.rs"),
            include_str!("ui/commands.rs"),
            include_str!("ui/bin.rs"),
            include_str!("ui/compare.rs"),
            include_str!("ui/forms.rs"),
            include_str!("ui/goto.rs"),
            include_str!("ui/quick.rs"),
            include_str!("ui/setup.rs"),
        ];
        let prefixes = [
            "kind.", "op.", "err.", "ui.", "menu.", "set.", "tool.", "key.", "col.", "bin.", "cmp.", "goto.", "img.",
            "setup.", "sum.", "tag.", "zip.",
        ];
        for literal in sources.iter().flat_map(|s| s.split('"')) {
            if prefixes.iter().any(|p| literal.starts_with(p)) && !literal.contains([' ', '\n']) {
                assert!(tables()[0].contains_key(literal), "no text for {literal}");
            }
        }
    }

    #[test]
    fn locales() {
        let code = |l| LANGUAGES[find(l)].code;
        assert_eq!(code("es-MX"), "es");
        assert_eq!(code("pt_BR.UTF-8"), "pt-BR");
        assert_eq!(code("pt-PT"), "pt-BR");
        assert_eq!(code("zh-Hans-CN"), "zh-CN");
        assert_eq!(code("xx"), "en");
        assert_eq!(code(""), "en");
    }
}
