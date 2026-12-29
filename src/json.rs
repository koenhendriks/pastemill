//! Lays JSON out a token at a time instead of parsing it into a tree, which
//! would drop duplicate keys and round numbers past 2^53.

#[derive(Clone, Copy, PartialEq)]
enum Expect {
    Value,
    ValueOrEnd,
    Key,
    KeyOrEnd,
    Colon,
    CommaOrEnd,
    Done,
}

/// The text laid out, or the index of the character where it stops being JSON.
pub fn lay_out(input: &[char], minify: bool) -> Result<String, usize> {
    use Expect::*;
    let mut out = String::with_capacity(input.len() * 2);
    let mut open: Vec<char> = Vec::new();
    let mut expect = Value;
    let newline = |out: &mut String, depth: usize| {
        if !minify {
            out.push('\n');
            out.extend(std::iter::repeat_n(' ', depth * 2));
        }
    };

    let mut i = usize::from(input.first() == Some(&'\u{feff}'));
    loop {
        while matches!(input.get(i), Some(' ' | '\t' | '\n' | '\r')) {
            i += 1;
        }
        let Some(&c) = input.get(i) else {
            return if expect == Done { Ok(out) } else { Err(i) };
        };

        if c == '}' || c == ']' {
            let (opener, just_opened) = if c == '}' { ('{', KeyOrEnd) } else { ('[', ValueOrEnd) };
            let empty = expect == just_opened;
            if (!empty && expect != CommaOrEnd) || open.last() != Some(&opener) {
                return Err(i);
            }
            open.pop();
            if !empty {
                newline(&mut out, open.len());
            }
            out.push(c);
            expect = if open.is_empty() { Done } else { CommaOrEnd };
            i += 1;
            continue;
        }
        match expect {
            Done => return Err(i),
            Colon => {
                if c != ':' {
                    return Err(i);
                }
                out.push_str(if minify { ":" } else { ": " });
                expect = Value;
                i += 1;
            }
            CommaOrEnd => {
                if c != ',' {
                    return Err(i);
                }
                out.push(c);
                newline(&mut out, open.len());
                expect = if open.last() == Some(&'{') { Key } else { Value };
                i += 1;
            }
            Value | ValueOrEnd | Key | KeyOrEnd => {
                let key = matches!(expect, Key | KeyOrEnd);
                if key && c != '"' {
                    return Err(i);
                }
                if matches!(expect, KeyOrEnd | ValueOrEnd) {
                    newline(&mut out, open.len());
                }
                if c == '{' || c == '[' {
                    out.push(c);
                    open.push(c);
                    expect = if c == '{' { KeyOrEnd } else { ValueOrEnd };
                    i += 1;
                    continue;
                }
                let end = scalar_end(input, i)?;
                out.extend(&input[i..end]);
                i = end;
                expect = if key {
                    Colon
                } else if open.is_empty() {
                    Done
                } else {
                    CommaOrEnd
                };
            }
        }
    }
}

/// Where the string, number, or literal at `i` ends, or the character in it
/// that is wrong.
fn scalar_end(input: &[char], mut i: usize) -> Result<usize, usize> {
    let at = |i: usize| input.get(i).copied();
    if at(i) == Some('"') {
        i += 1;
        while let Some(c) = at(i) {
            match c {
                '"' => return Ok(i + 1),
                '\\' => {
                    i += 1;
                    match at(i) {
                        Some('u') => {
                            for _ in 0..4 {
                                i += 1;
                                if !at(i).is_some_and(|c| c.is_ascii_hexdigit()) {
                                    return Err(i);
                                }
                            }
                        }
                        Some('"' | '\\' | '/' | 'b' | 'f' | 'n' | 'r' | 't') => {}
                        _ => return Err(i),
                    }
                }
                c if c < ' ' => return Err(i),
                _ => {}
            }
            i += 1;
        }
        return Err(i);
    }

    for word in ["true", "false", "null"] {
        if word.chars().enumerate().all(|(n, c)| at(i + n) == Some(c)) {
            return Ok(i + word.len());
        }
    }

    let digits = |i: &mut usize| {
        let start = *i;
        while at(*i).is_some_and(|c| c.is_ascii_digit()) {
            *i += 1;
        }
        if *i > start { Ok(()) } else { Err(*i) }
    };
    if at(i) == Some('-') {
        i += 1;
    }
    if at(i) == Some('0') {
        i += 1;
    } else {
        digits(&mut i)?;
    }
    if at(i) == Some('.') {
        i += 1;
        digits(&mut i)?;
    }
    if matches!(at(i), Some('e' | 'E')) {
        i += 1;
        if matches!(at(i), Some('+' | '-')) {
            i += 1;
        }
        digits(&mut i)?;
    }
    Ok(i)
}
