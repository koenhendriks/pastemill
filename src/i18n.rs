//! Omarchy's language, and the catalogs in i18n/. English texts are the keys,
//! and one a catalog lacks is shown in English.

use std::collections::HashMap;
use std::path::Path;

use jiff::Timestamp;
use jiff::tz::TimeZone;

const CATALOGS: [(&str, &str); 3] = [
    ("en", include_str!("../i18n/en.json")),
    ("da", include_str!("../i18n/da.json")),
    ("nl", include_str!("../i18n/nl.json")),
];

/// Marks a text that is translated later, where it is shown, so the tests find
/// it in the sources.
pub const fn key(text: &'static str) -> &'static str {
    text
}

/// A text for the user, translated only when it is shown, so a result made
/// before a language switch still follows it.
#[derive(Clone, Debug, PartialEq)]
pub struct Msg {
    pub key: &'static str,
    pub args: Vec<Arg>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Arg {
    Text(String),
    Date(Timestamp),
}

pub fn msg<const N: usize>(key: &'static str, args: [&str; N]) -> Msg {
    Msg { key, args: args.iter().map(|arg| Arg::Text(arg.to_string())).collect() }
}

#[derive(Clone, Default)]
pub struct Language {
    code: String,
    texts: HashMap<String, String>,
}

impl Language {
    pub fn new(code: &str) -> Self {
        // "pt-BR" falls back to "pt", and that to the English in the sources.
        let base = code.split('-').next().unwrap_or_default();
        let texts = [code, base]
            .iter()
            .find_map(|wanted| CATALOGS.iter().find(|(name, _)| name == wanted))
            .and_then(|(_, json)| serde_json::from_str(json).ok())
            .unwrap_or_default();
        Self { code: if code.is_empty() { "en".into() } else { code.into() }, texts }
    }

    pub fn read(file: &Path) -> Self {
        Self::new(std::fs::read_to_string(file).unwrap_or_default().trim())
    }

    pub fn tr<'a>(&'a self, key: &'a str) -> &'a str {
        self.texts.get(key).map_or(key, String::as_str)
    }

    pub fn msg(&self, msg: &Msg) -> String {
        let template = self.tr(msg.key);
        let mut text = String::new();
        let mut rest = template;
        // One pass, so a "%1" inside an argument stays as it is.
        while let Some(at) = rest.find('%') {
            text.push_str(&rest[..at]);
            rest = &rest[at + 1..];
            let number = rest.chars().next().and_then(|c| c.to_digit(10)).unwrap_or(0) as usize;
            match number.checked_sub(1).and_then(|index| msg.args.get(index)) {
                Some(arg) => {
                    match arg {
                        Arg::Text(value) => text.push_str(value),
                        Arg::Date(when) => text.push_str(&self.short_date(*when)),
                    }
                    rest = &rest[1..];
                }
                None => text.push('%'),
            }
        }
        text + rest
    }

    fn short_date(&self, when: Timestamp) -> String {
        let format = match self.code.split('-').next().unwrap_or_default() {
            "en" => "%-m/%-d/%y, %-I:%M %p",
            "da" => "%d.%m.%Y %H.%M",
            "nl" => "%d-%m-%Y %H:%M",
            _ => "%Y-%m-%d %H:%M",
        };
        when.to_zoned_datetime(TimeZone::system()).strftime(format).to_string()
    }
}
