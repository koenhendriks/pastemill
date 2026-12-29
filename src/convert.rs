//! The conversions: text in, text out, no state, so they run on any thread.

use std::time::{SystemTime, UNIX_EPOCH};

use base64::Engine;
use base64::alphabet;
use base64::engine::general_purpose::{GeneralPurpose, GeneralPurposeConfig, STANDARD};
use chrono::{DateTime, Local, NaiveDate, NaiveDateTime, SecondsFormat, TimeZone, Utc};
use serde::{Deserialize, Serialize};
use sha2::Digest;
use uuid::Uuid;

use crate::format::{self, Lang};
use crate::i18n::{Arg, Msg, key, msg};
use crate::json;

pub const MAX_AMOUNT: usize = 1000;
pub const DEFAULT_AMOUNT: usize = 4;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tool {
    #[default]
    Format,
    Base64,
    Url,
    Jwt,
    Time,
    Hash,
    Uuid,
}

impl Tool {
    pub const ALL: [Tool; 7] =
        [Tool::Format, Tool::Base64, Tool::Url, Tool::Jwt, Tool::Time, Tool::Hash, Tool::Uuid];

    pub fn name(self) -> &'static str {
        match self {
            Tool::Format => key("Format"),
            Tool::Base64 => "Base64",
            Tool::Url => "URL",
            Tool::Jwt => "JWT",
            Tool::Time => key("Time"),
            Tool::Hash => key("Hash"),
            Tool::Uuid => "UUID",
        }
    }

    pub fn modes(self) -> &'static [&'static str] {
        const TIDY: &[&str] = &[key("Tidy"), key("Minify")];
        const CODE: &[&str] = &[key("Encode"), key("Decode")];
        const UUID: &[&str] = &[key("Random"), key("Time-ordered")];
        match self {
            Tool::Format => TIDY,
            Tool::Base64 | Tool::Url => CODE,
            Tool::Uuid => UUID,
            Tool::Jwt | Tool::Time | Tool::Hash => &[],
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            Tool::Format => key("Paste JSON, YAML, TOML, XML, HTML, CSS, SQL, or code"),
            Tool::Base64 => key("Paste text or Base64"),
            Tool::Url => key("Paste text or an encoded URL"),
            Tool::Jwt => key("Paste a token"),
            Tool::Time => key("Paste a Unix time or a date, or type now"),
            Tool::Hash => key("Paste the text to hash"),
            Tool::Uuid => "",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    /// Empty for none.
    pub label: &'static str,
    pub value: String,
}

/// One text, or a list of rows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Output {
    pub text: String,
    pub rows: Vec<Row>,
    pub note: Option<Msg>,
}

pub type Outcome = Result<Output, Msg>;

fn text(text: String) -> Outcome {
    Ok(Output { text, ..Output::default() })
}

#[derive(Clone, Debug)]
pub struct Request {
    pub tool: Tool,
    /// The second of the tool's modes, rather than the first.
    pub second: bool,
    pub lang: Lang,
    pub input: String,
    pub amount: usize,
}

pub fn run(request: &Request) -> Outcome {
    let Request { tool, second, lang, input, amount } = request;
    if *tool == Tool::Uuid {
        return Ok(uuids(*second, *amount));
    }
    if input.is_empty() {
        return Ok(Output::default());
    }
    match tool {
        Tool::Base64 => base64(input, *second),
        Tool::Url => url(input, *second),
        Tool::Hash => Ok(hash(input)),
        _ if input.trim().is_empty() => Ok(Output::default()),
        Tool::Format => format::format(input, *lang, *second),
        Tool::Jwt => jwt(input),
        Tool::Time => time(input),
        Tool::Uuid => unreachable!(),
    }
}

fn decoded(bytes: Vec<u8>) -> Outcome {
    String::from_utf8(bytes).map_or_else(|_| Err(msg("This decodes to binary data, not text", [])), text)
}

/// Standard and URL-safe alphabets, with or without padding.
fn from_base64(input: &str) -> Option<Vec<u8>> {
    let text: String = input
        .chars()
        .filter(|c| !c.is_whitespace())
        .map(|c| match c {
            '-' => '+',
            '_' => '/',
            c => c,
        })
        .collect();
    let bare = text.trim_end_matches('=');
    let padding = text.len() - bare.len();
    if padding > 2 || (padding > 0 && !text.len().is_multiple_of(4)) {
        return None;
    }
    GeneralPurpose::new(
        &alphabet::STANDARD,
        GeneralPurposeConfig::new()
            .with_decode_allow_trailing_bits(true)
            .with_decode_padding_mode(base64::engine::DecodePaddingMode::RequireNone),
    )
    .decode(bare)
    .ok()
}

pub fn base64(input: &str, decode: bool) -> Outcome {
    if !decode {
        return text(STANDARD.encode(input));
    }
    decoded(from_base64(input).ok_or_else(|| msg("Not valid Base64", []))?)
}

pub fn url(input: &str, decode: bool) -> Outcome {
    if !decode {
        let mut out = String::with_capacity(input.len());
        for byte in input.bytes() {
            if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
                out.push(byte.into());
            } else {
                out.push_str(&format!("%{byte:02X}"));
            }
        }
        return text(out);
    }
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] != b'%' {
            out.push(bytes[i]);
            i += 1;
            continue;
        }
        let digit = |at: usize| bytes.get(at).and_then(|b| char::from(*b).to_digit(16));
        let (Some(high), Some(low)) = (digit(i + 1), digit(i + 2)) else {
            return Err(msg("A % must be followed by two hexadecimal digits", []));
        };
        out.push((high * 16 + low) as u8);
        i += 3;
    }
    decoded(out)
}

pub fn jwt(input: &str) -> Outcome {
    let bearer = format::regex(r"(?i)^\s*(Authorization:\s*)?Bearer\s+");
    let token = bearer.replace(input, "");
    let parts: Vec<&str> = token.trim().split('.').collect();
    match parts.len() {
        3 => {}
        5 => return Err(msg("This token is encrypted, so it can't be read without its key", [])),
        _ => return Err(msg("Not a JWT: it needs three parts separated by dots", [])),
    }

    let mut texts = Vec::new();
    for part in &parts[..2] {
        let bytes = Some(part)
            .filter(|part| !part.is_empty())
            .and_then(|part| from_base64(part))
            .ok_or_else(|| msg("Not a JWT: a part isn't valid Base64", []))?;
        let chars: Vec<char> = String::from_utf8_lossy(&bytes).chars().collect();
        texts.push(json::lay_out(&chars, false).map_err(|_| msg("Not a JWT: a part isn't valid JSON", []))?);
    }

    let expiry = serde_json::from_str::<serde_json::Value>(&texts[1])
        .ok()
        .and_then(|payload| payload.get("exp")?.as_f64())
        .and_then(|seconds| DateTime::from_timestamp_millis((seconds * 1000.0) as i64));
    let note = match expiry {
        Some(when) => Msg {
            key: if when <= Utc::now() {
                key("Expired %1. The signature is not checked.")
            } else {
                key("Expires %1. The signature is not checked.")
            },
            args: vec![Arg::Date(when)],
        },
        None => msg("The signature is not checked", []),
    };
    Ok(Output { text: texts.join("\n\n"), note: Some(note), ..Output::default() })
}

pub fn time(input: &str) -> Outcome {
    let input = input.trim();
    let unsigned = input.strip_prefix(['+', '-']).unwrap_or(input);
    let digits = |text: &str| !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
    let invalid = || msg("Not a Unix time or an ISO 8601 date", []);

    let (when, note) = if input.eq_ignore_ascii_case("now") {
        (DateTime::from_timestamp_millis(now_millis()), None)
    } else if digits(unsigned) && unsigned.len() <= 19 {
        let number: i64 = input.parse().map_err(|_| msg("This number is too large to be a time", []))?;
        // Today is 10 digits in seconds, 13 in milliseconds, 16 in
        // microseconds, and 19 in nanoseconds.
        let (millis, unit) = match number.unsigned_abs() {
            0..100_000_000_000 => (number * 1000, key("Read as seconds")),
            100_000_000_000..100_000_000_000_000 => (number, key("Read as milliseconds")),
            100_000_000_000_000..100_000_000_000_000_000 => (number.div_euclid(1000), key("Read as microseconds")),
            _ => (number.div_euclid(1_000_000), key("Read as nanoseconds")),
        };
        (DateTime::from_timestamp_millis(millis), Some(unit))
    } else if let Some((whole, fraction)) = unsigned.split_once('.')
        && digits(whole)
        && whole.len() <= 11
        && digits(fraction)
    {
        let seconds: f64 = input.parse().map_err(|_| invalid())?;
        (DateTime::from_timestamp_millis((seconds * 1000.0 + 0.5).floor() as i64), Some(key("Read as seconds")))
    } else if let Some((when, local)) = iso_8601(input) {
        (Some(when), local.then_some(key("Read as local time")))
    } else {
        (DateTime::parse_from_rfc2822(input).ok().map(|when| when.to_utc()), None)
    };
    let when = when.ok_or_else(invalid)?;

    let precision = if when.timestamp_subsec_millis() == 0 { SecondsFormat::Secs } else { SecondsFormat::Millis };
    let row = |label, value| Row { label, value };
    Ok(Output {
        rows: vec![
            row(key("UTC"), when.to_rfc3339_opts(precision, true)),
            row(key("Local"), when.with_timezone(&Local).to_rfc3339_opts(precision, false)),
            row(key("Unix seconds"), when.timestamp().to_string()),
            row(key("Unix milliseconds"), when.timestamp_millis().to_string()),
        ],
        note: note.map(|note| msg(note, [])),
        ..Output::default()
    })
}

fn now_millis() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| since.as_millis() as i64)
}

/// The time, and whether it named no zone and was read as local.
fn iso_8601(input: &str) -> Option<(DateTime<Utc>, bool)> {
    let pattern = format::regex(
        r"(?i)^(\d{4})-(\d\d)-(\d\d)(?:[T ](\d\d):(\d\d)(?::(\d\d)(?:[.,](\d+))?)?\s*(?:(Z)|([+-])(\d\d)(?::?(\d\d))?)?)?$",
    );
    let found = pattern.captures(input).ok()??;
    let number = |group: usize| found.get(group).map_or(Some(0), |m| m.as_str().parse::<u32>().ok());
    let millis = found.get(7).map_or(0, |m| format!("{:0<3}", m.as_str())[..3].parse().unwrap_or(0));
    let naive: NaiveDateTime = NaiveDate::from_ymd_opt(number(1)? as i32, number(2)?, number(3)?)?
        .and_hms_milli_opt(number(4)?, number(5)?, number(6)?, millis)?;

    if found.get(8).is_some() {
        return Some((naive.and_utc(), false));
    }
    if let Some(sign) = found.get(9) {
        let minutes = i64::from(number(10)? * 60 + number(11)?);
        let offset = chrono::Duration::minutes(if sign.as_str() == "-" { -minutes } else { minutes });
        return Some(((naive - offset).and_utc(), false));
    }
    // An hour that a switch to summer time skips is read as the one after it.
    let local = Local
        .from_local_datetime(&naive)
        .earliest()
        .or_else(|| Local.from_local_datetime(&(naive + chrono::Duration::hours(1))).earliest())?;
    Some((local.to_utc(), true))
}

pub fn hash(input: &str) -> Output {
    let hex = |bytes: &[u8]| bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    Output {
        rows: vec![
            Row { label: "MD5", value: hex(&md5::Md5::digest(input)) },
            Row { label: "SHA-1", value: hex(&sha1::Sha1::digest(input)) },
            Row { label: "SHA-256", value: hex(&sha2::Sha256::digest(input)) },
            Row { label: "SHA-512", value: hex(&sha2::Sha512::digest(input)) },
        ],
        ..Output::default()
    }
}

pub fn uuids(time_ordered: bool, amount: usize) -> Output {
    let make = || if time_ordered { Uuid::now_v7() } else { Uuid::new_v4() };
    Output {
        rows: (0..amount).map(|_| Row { label: "", value: make().to_string() }).collect(),
        ..Output::default()
    }
}
