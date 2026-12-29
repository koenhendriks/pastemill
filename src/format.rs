//! Formatting. JSON is laid out here; every other language goes through its
//! own established formatter, which keeps comments and rejects what it can't
//! parse.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use fancy_regex::Regex;
use serde::{Deserialize, Serialize};

use crate::convert::{Outcome, Output};
use crate::i18n::{Msg, key, msg};
use crate::json;

const PATIENCE: Duration = Duration::from_secs(10);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Lang {
    #[default]
    Auto,
    Json,
    Json5,
    Yaml,
    Toml,
    Xml,
    Html,
    Css,
    Sql,
    Shell,
    Js,
    Php,
    Graphql,
    Markdown,
}

impl Lang {
    /// What the picker offers. JSON covers JSON5.
    pub const CHOICES: [Lang; 13] = [
        Lang::Auto,
        Lang::Json,
        Lang::Yaml,
        Lang::Toml,
        Lang::Xml,
        Lang::Html,
        Lang::Css,
        Lang::Sql,
        Lang::Shell,
        Lang::Js,
        Lang::Php,
        Lang::Graphql,
        Lang::Markdown,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Lang::Auto => key("Detect language"),
            Lang::Json => "JSON",
            Lang::Json5 => "JSON5",
            Lang::Yaml => "YAML",
            Lang::Toml => "TOML",
            Lang::Xml => "XML",
            Lang::Html => "HTML",
            Lang::Css => "CSS",
            Lang::Sql => "SQL",
            Lang::Shell => "Shell",
            Lang::Js => "JavaScript",
            Lang::Php => "PHP",
            Lang::Graphql => "GraphQL",
            Lang::Markdown => "Markdown",
        }
    }

    /// Other names the picker's search finds it by.
    pub fn also(self) -> &'static [&'static str] {
        match self {
            Lang::Auto => &["auto"],
            Lang::Json => &["json5", "jsonc"],
            Lang::Yaml => &["yml"],
            Lang::Xml => &["svg", "rss"],
            Lang::Html => &["htm"],
            Lang::Sql => &["mysql", "postgres", "sqlite"],
            Lang::Shell => &["sh", "bash", "env"],
            Lang::Js => &["js", "jsx", "ts", "tsx", "typescript"],
            Lang::Graphql => &["gql"],
            Lang::Markdown => &["md"],
            Lang::Json5 | Lang::Toml | Lang::Css | Lang::Php => &[],
        }
    }
}

struct Formatter {
    package: &'static str,
    program: &'static str,
    arguments: &'static [&'static str],
}

macro_rules! prettier {
    ($parser:literal) => {
        Formatter {
            package: "prettier",
            program: "prettier",
            arguments: &["--no-config", "--no-editorconfig", "--no-color", "--parser", $parser],
        }
    };
}

fn formatter(lang: Lang) -> Option<Formatter> {
    Some(match lang {
        Lang::Auto | Lang::Json => return None,
        Lang::Json5 => prettier!("json"),
        Lang::Yaml => prettier!("yaml"),
        Lang::Html => prettier!("html"),
        Lang::Css => prettier!("css"),
        Lang::Js => prettier!("babel-ts"),
        Lang::Graphql => prettier!("graphql"),
        Lang::Markdown => prettier!("markdown"),
        Lang::Toml => Formatter {
            package: "taplo-cli",
            program: "taplo",
            arguments: &["fmt", "--no-auto-config", "--colors", "never", "-"],
        },
        Lang::Xml => Formatter {
            package: "libxml2",
            program: "xmllint",
            arguments: &["--nonet", "--encode", "UTF-8", "--format", "-"],
        },
        Lang::Sql => Formatter {
            package: "python-sqlparse",
            program: "sqlformat",
            arguments: &["--reindent", "--encoding", "utf-8", "-"],
        },
        Lang::Php => Formatter {
            package: "mago",
            program: "mago",
            arguments: &["--colors", "never", "format", "--no-extensions", "--stdin-input"],
        },
        Lang::Shell => Formatter { package: "shfmt", program: "shfmt", arguments: &["-i", "2"] },
    })
}

pub(crate) fn regex(pattern: &str) -> Regex {
    Regex::new(pattern).expect("the patterns are fixed, and the tests compile each")
}

fn matches(text: &str, pattern: &str) -> bool {
    // An error is a pattern that gave up on a very long text: no match.
    regex(&format!("(?i){pattern}")).is_match(text).unwrap_or(false)
}

/// The languages the text could be in, the likeliest first.
pub fn guess(input: &str) -> &'static [Lang] {
    use Lang::*;
    let text = input.trim().trim_start_matches('\u{feff}').trim();

    if text.starts_with('<') {
        // A template may open with HTML and turn to PHP further down.
        if matches(text, r"<\?(php\b|=)") {
            return &[Php];
        }
        if matches(
            text,
            r"^(<!--.*?-->\s*)?<(!doctype html|html|head|body|div|span|p|a|ul|ol|table|form|section|main|nav|script|style|h[1-6])\b",
        ) {
            return &[Html, Xml];
        }
        return &[Xml, Html];
    }
    if matches(text, r"^#!.*sh\b") {
        return &[Shell];
    }
    if matches(text, r"^#!.*\b(node|deno|bun)\b") {
        return &[Js];
    }
    if matches(text, r"^#!.*\bphp") {
        return &[Php];
    }
    if text.starts_with('{') {
        return &[Json, Json5, Graphql];
    }

    // The first line that isn't a # comment says most about the rest.
    let code = regex(r"^(\s*#[^\n]*(\n|$))+\s*").replace(text, "");

    // PHP pasted without its opening tag, past any comments above it.
    if matches(
        &regex(r"(?s)^(\s*(//[^\n]*(\n|$)|/\*.*?\*/))+\s*").replace(&code, ""),
        concat!(
            r"^(\$\w+\s*(=|->|\[)|namespace\s+[\w\\]+\s*;|use\s+(function\s+)?\w+\\|declare\s*\(\s*strict_types|",
            r"((final|abstract|readonly)\s+)+class\s|(public|protected|private)\s+(static\s+)?function\s|",
            r"(class|interface|trait|enum|function)\s[^;]*\$\w)"
        ),
    ) {
        return &[Php, Js];
    }

    if matches(&code, r#"^\[{1,2}[\w."' -]+\]{1,2}[ \t]*(#[^\n]*)?\n"#) {
        return &[Toml, Json, Json5];
    }
    if code.starts_with('[') {
        return &[Json, Json5];
    }
    if matches(&code, r"^(//|/\*)") {
        return &[Json5, Css, Js];
    }
    if matches(
        &code,
        concat!(
            r"^(--\s|select\s|insert\s+into\s|update\s+\S+\s+set\s|delete\s+from\s|",
            r"(create|alter|drop)\s+(or|table|view|index|unique|database|schema|function|temporary|trigger|user|role)\s|",
            r"with\s+(recursive\s+)?\w+\s+as\s*\()"
        ),
    ) {
        return &[Sql];
    }
    if matches(&code, r"^(query|mutation|subscription|fragment|schema|input|scalar|union|extend|directive)\b[^:=]*\{") {
        return &[Graphql];
    }
    if matches(
        &code,
        concat!(
            r"^((import|export|const|let|var|function|class|async|interface|type|enum|declare|return|await|new)\s|",
            r#"\(|['"]use strict)"#
        ),
    ) {
        return &[Js, Graphql, Php, Shell];
    }
    if matches(&code, r#"^[\w."'-]+\s*=\s*\S"#) {
        return &[Toml, Shell, Js];
    }
    if matches(
        text,
        concat!(
            r"^(@(media|import|charset|font-face|keyframes|layer|supports|use|include|mixin|tailwind|container|property|theme)\b|",
            r"((?!:\s)[^{}=;()]|\([^{}]*\)(?!\s*\{\s*\w+\s))+\{\s*(/\*|[\w-]+\s*:|[.&@}]))"
        ),
    ) {
        return &[Css];
    }
    if matches(
        &code,
        r"^(if|for|while|case|echo|cd|sudo|set|source|test|exit|trap|mkdir|rm|cp|mv|curl|git|docker)\s|^[\w-]+\s*\(\)\s*\{",
    ) {
        return &[Shell];
    }
    if matches(&code, r"^(---\s|%YAML|\? |[^\s{}\[\],:*>`][^{}\n]*?:(\s|$))") {
        return &[Yaml];
    }
    let heading = matches(text, r"^#{1,6} [^\n]+\n\s*\n");
    if matches(&code, r"^-\s") && !heading && !matches(&code, r"^- \[[ x]\] ") {
        return &[Yaml];
    }
    if matches(text, r"^(#{1,6} |[-*+>] |```|\d+\. )") {
        return &[Markdown];
    }
    // A lone "text", 12, or true.
    if json::lay_out(&text.chars().collect::<Vec<_>>(), false).is_ok() {
        return &[Json];
    }
    &[]
}

/// In the language given, or the one the text looks like.
pub fn format(input: &str, lang: Lang, minify: bool) -> Outcome {
    let candidates = match lang {
        Lang::Auto => guess(input),
        Lang::Json => &[Lang::Json, Lang::Json5],
        _ => std::slice::from_ref(&lang),
    };
    let mut first: Option<Msg> = None;
    for candidate in candidates {
        let outcome = if *candidate == Lang::Json {
            format_json(input, minify)
        } else {
            format_with(input, *candidate).and_then(|output| {
                if minify { Err(msg("Only plain JSON can be minified", [])) } else { Ok(output) }
            })
        };
        match outcome {
            Ok(output) => return Ok(output),
            // It was read as this language, so no other one is worth trying.
            Err(error) if error.key == key("Only plain JSON can be minified") => return Err(error),
            Err(error) => first = first.or(Some(error)),
        }
    }
    Err(first.unwrap_or_else(|| msg("Can't tell what this is. Pick its language with Ctrl+E.", [])))
}

fn format_json(input: &str, minify: bool) -> Outcome {
    let chars: Vec<char> = input.chars().collect();
    match json::lay_out(&chars, minify) {
        Ok(text) => Ok(Output { text, note: Some(msg("Read as %1", ["JSON"])), ..Output::default() }),
        Err(wrong) => {
            let before = &chars[..wrong];
            let line = before.iter().filter(|c| **c == '\n').count() + 1;
            let column = wrong - before.iter().rposition(|c| *c == '\n').map_or(0, |at| at + 1) + 1;
            Err(msg("Not valid %1 at line %2, column %3", ["JSON", &line.to_string(), &column.to_string()]))
        }
    }
}

fn find_program(name: &str) -> Option<PathBuf> {
    // The system's copy first: a version manager's shim of the same name can
    // refuse to run outside a project.
    let path = std::env::var_os("PATH").unwrap_or_default();
    [Path::new("/usr/local/bin").into(), Path::new("/usr/bin").into()]
        .into_iter()
        .chain(std::env::split_paths(&path))
        .map(|folder: PathBuf| folder.join(name))
        .find(|file| file.is_file())
}

fn format_with(input: &str, lang: Lang) -> Outcome {
    let name = lang.name();
    let Some(tool) = formatter(lang) else {
        return Err(msg("Can't tell what this is. Pick its language with Ctrl+E.", []));
    };
    let program =
        find_program(tool.program).ok_or_else(|| msg("Install the package %1 to format %2", [tool.package, name]))?;

    let mut text = input.strip_prefix('\u{feff}').unwrap_or(input).to_string();
    // xmllint believes the encoding a declaration names, but it is handed
    // UTF-8. Blanked out, the lines it reports still count right.
    let mut declaration = None;
    if lang == Lang::Xml
        && let Ok(Some(found)) = regex(r"^\s*(<\?xml\s[^>]*\?>)").captures(&text)
    {
        declaration = found.get(1).map(|m| m.as_str().to_string());
        let end = found.get(0).map_or(0, |m| m.end());
        let blank: String = text[..end].chars().map(|c| if c == '\n' { c } else { ' ' }).collect();
        text = blank + &text[end..];
    }
    // Without an opening tag it is all plain text to PHP, and comes back as is.
    let untagged = lang == Lang::Php && !text.contains("<?");
    if untagged {
        text.insert_str(0, "<?php\n");
    }

    let (succeeded, stdout, stderr) =
        pipe(&program, tool.arguments, text).ok_or_else(|| msg("%1 did not finish", [tool.program]))?;
    if !succeeded {
        return Err(explain(lang, &stderr));
    }

    let mut text = stdout;
    if lang == Lang::Xml {
        // xmllint writes a declaration of its own.
        text = text.split_once('\n').map_or(String::new(), |(_, rest)| rest.to_string());
        if let Some(declaration) = declaration {
            text = format!("{declaration}\n{text}");
        }
    }
    if untagged {
        text = text.strip_prefix("<?php").unwrap_or(&text).trim_start().to_string();
    }
    text.truncate(text.trim_end_matches('\n').len());
    Ok(Output { text, note: Some(msg("Read as %1", [name])), ..Output::default() })
}

/// What a formatter's error comes down to, in the user's language.
fn explain(lang: Lang, message: &str) -> Msg {
    let name = lang.name();
    // Mago gives a reason but no place.
    if lang == Lang::Php
        && let Ok(Some(found)) = regex(r"Failed to parse [^:]*: ([^\n]+)").captures(message)
    {
        return msg("Not valid %1: %2", [name, found[1].trim()]);
    }
    // Each of the others names the place its own way: (3:7), -:3:7, or -:3:
    match regex(r"[(:]([0-9]+):([0-9]+)?").captures(message) {
        Ok(Some(found)) => match found.get(2) {
            Some(column) => msg("Not valid %1 at line %2, column %3", [name, &found[1], column.as_str()]),
            None => msg("Not valid %1 at line %2", [name, &found[1]]),
        },
        _ => msg("Not valid %1", [name]),
    }
}

/// Runs a program over the text. None when it can't start or takes too long.
fn pipe(program: &Path, arguments: &[&str], text: String) -> Option<(bool, String, String)> {
    let mut child = Command::new(program)
        .args(arguments)
        // Away from any project, whose settings would otherwise change the result.
        .current_dir("/")
        .env("LC_ALL", "C.UTF-8")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .ok()?;
    let mut stdin = child.stdin.take()?;
    // Written and read at the same time, or both sides wait on a full pipe.
    std::thread::spawn(move || {
        let _ = stdin.write_all(text.as_bytes());
    });
    let read = |mut from: Box<dyn Read + Send>| {
        let (sender, receiver) = mpsc::channel();
        std::thread::spawn(move || {
            let mut bytes = Vec::new();
            let _ = from.read_to_end(&mut bytes);
            let _ = sender.send(String::from_utf8_lossy(&bytes).into_owned());
        });
        receiver
    };
    let stdout = read(Box::new(child.stdout.take()?));
    let stderr = read(Box::new(child.stderr.take()?));
    let (Ok(stdout), Ok(stderr)) = (stdout.recv_timeout(PATIENCE), stderr.recv_timeout(PATIENCE)) else {
        let _ = child.kill();
        let _ = child.wait();
        return None;
    };
    Some((child.wait().ok()?.success(), stdout, stderr))
}
