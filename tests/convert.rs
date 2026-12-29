use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use pastemill::convert::{self, Outcome, Output, Request, Tool};
use pastemill::format::{Lang, format};
use pastemill::i18n::{Language, Msg};

fn say(msg: &Msg) -> String {
    Language::new("en").msg(msg)
}

fn note(output: &Output) -> String {
    output.note.as_ref().map(say).unwrap_or_default()
}

fn error(outcome: Outcome) -> String {
    say(&outcome.expect_err("it should fail"))
}

fn auto(input: &str) -> Outcome {
    format(input, Lang::Auto, false)
}

#[test]
fn json_keeps_what_it_is_given() {
    let input = r#"{"b":12345678901234567890,"a":[1.10,{}, []],"a":"\u00e9\"}"}"#;
    let tidy = auto(input).unwrap().text;
    assert_eq!(
        tidy,
        "{\n  \"b\": 12345678901234567890,\n  \"a\": [\n    1.10,\n    {},\n    []\n  ],\n  \"a\": \"\\u00e9\\\"}\"\n}"
    );
    let small = format(&tidy, Lang::Auto, true).unwrap().text;
    assert_eq!(small, r#"{"b":12345678901234567890,"a":[1.10,{},[]],"a":"\u00e9\"}"}"#);
}

#[test]
fn json_says_where_it_is_wrong() {
    for (input, place) in [
        ("{\n  \"a\": }", "line 2, column 8"),
        ("[1}", "line 1, column 3"),
        ("{\"a\": 1", "line 1, column 8"),
        ("[1 2]", "line 1, column 4"),
        (r#"["\x"]"#, "line 1, column 4"),
    ] {
        let error = error(auto(input));
        assert!(error.contains(place), "{input}: {error}");
    }
}

#[test]
fn formats_what_it_is_thrown() {
    let cases = [
        ("{a:1, // why\n b:[1,],}", "JSON5", "{\n  \"a\": 1, // why\n  \"b\": [1]\n}"),
        ("# why\na:   1\nb:\n    - x\n    -   y: 2", "YAML", "# why\na: 1\nb:\n  - x\n  - y: 2"),
        ("-   a\n-   b", "YAML", "- a\n- b"),
        ("on: {push:   1}\nx: [1,2]", "YAML", "on: { push: 1 }\nx: [1, 2]"),
        ("# why\na=1\n[x.y]\nb   = [1,2]", "TOML", "# why\na = 1\n[x.y]\nb = [1, 2]"),
        ("[package]\nname=\"x\"", "TOML", "[package]\nname = \"x\""),
        (
            "<?xml version=\"1.0\" encoding=\"ISO-8859-1\"?><a><b>é</b><!-- c --></a>",
            "XML",
            "<?xml version=\"1.0\" encoding=\"ISO-8859-1\"?>\n<a>\n  <b>é</b>\n  <!-- c -->\n</a>",
        ),
        ("<r><b>é</b></r>", "XML", "<r>\n  <b>é</b>\n</r>"),
        (
            "<!doctype html><html><body><p>hi<br></p></body></html>",
            "HTML",
            "<!doctype html>\n<html>\n  <body>\n    <p>hi<br /></p>\n  </body>\n</html>",
        ),
        ("a:hover, #b{color:red}", "CSS", "a:hover,\n#b {\n  color: red;\n}"),
        ("@media (max-width: 3px){a{b:c}}", "CSS", "@media (max-width: 3px) {\n  a {\n    b: c;\n  }\n}"),
        ("select a,b from t where x=1", "SQL", "select a,\n       b\nfrom t\nwhere x=1"),
        ("#!/bin/bash\nif true;then\necho hi;fi", "Shell", "#!/bin/bash\nif true; then\n  echo hi\nfi"),
        ("FOO=bar\nBAZ=qux", "Shell", "FOO=bar\nBAZ=qux"),
        ("export FOO=bar", "Shell", "export FOO=bar"),
        ("const a:number=1", "JavaScript", "const a: number = 1;"),
        (
            "<?php\n// why\nfunction b(int $x):?int{return $x;}",
            "PHP",
            "<?php\n\n// why\nfunction b(int $x): ?int\n{\n    return $x;\n}",
        ),
        ("$a=[1,2];$b=foo($a);", "PHP", "$a = [1, 2];\n$b = foo($a);"),
        (
            "/** Why. */\nfinal class A{public int $x=1;}",
            "PHP",
            "/** Why. */\nfinal class A\n{\n    public int $x = 1;\n}",
        ),
        ("<p><?=$a+1?></p>", "PHP", "<p><?= $a + 1 ?></p>"),
        ("class A{b(){return 1}}", "JavaScript", "class A {\n  b() {\n    return 1;\n  }\n}"),
        ("query Q{user{name}}", "GraphQL", "query Q {\n  user {\n    name\n  }\n}"),
        ("- [ ] a\n- [x]  b", "Markdown", "- [ ] a\n- [x] b"),
        ("# Title\n\n* a\n* b", "Markdown", "# Title\n\n- a\n- b"),
    ];
    std::thread::scope(|scope| {
        for (input, language, wanted) in cases {
            scope.spawn(move || {
                let output = auto(input).unwrap_or_else(|error| panic!("{input}: {}", say(&error)));
                assert_eq!((note(&output), output.text.as_str()), (format!("Read as {language}"), wanted));
            });
        }
    });
}

#[test]
fn format_explains_itself() {
    assert!(error(auto("a: [1\nb: 2")).starts_with("Not valid YAML at line 1"));
    assert!(error(auto("[x]\na=")).starts_with("Not valid TOML at line 2"));
    assert_eq!(error(format("<a><b></a>", Lang::Xml, false)), "Not valid XML at line 1");
    assert_eq!(note(&format("<a><b></a>", Lang::Yaml, false).unwrap()), "Read as YAML");
    assert!(error(auto("hello there")).starts_with("Can't tell"));
    assert_eq!(error(auto("<?php $a=;")), "Not valid PHP: Unexpected token `Semicolon`");
    assert_eq!(error(format("a: 1", Lang::Auto, true)), "Only plain JSON can be minified");
}

#[test]
fn base64_round_trips() {
    let decode = |input| convert::base64(input, true);
    assert_eq!(convert::base64("héllo", false).unwrap().text, "aMOpbGxv");
    assert_eq!(decode("aMOp\nbGxv").unwrap().text, "héllo");
    assert_eq!(decode("Pz8_").unwrap().text, "???");
    assert_eq!(decode("YQ").unwrap().text, "a");
    for wrong in ["YQ=", "a*b", "abcde", "YQ===", "w6nD"] {
        assert!(decode(wrong).is_err(), "{wrong}");
    }
    assert_eq!(error(decode("/w==")), "This decodes to binary data, not text");
}

#[test]
fn url_round_trips() {
    assert_eq!(convert::url("a b&c=é/", false).unwrap().text, "a%20b%26c%3D%C3%A9%2F");
    assert_eq!(convert::url("a%20b%26c%3D%C3%A9%2F+", true).unwrap().text, "a b&c=é/+");
    assert!(convert::url("100%", true).is_err());
    assert!(convert::url("%é", true).is_err());
}

#[test]
fn jwt_shows_its_parts() {
    let token = |payload: &str| {
        format!("{}.{}.c2ln", URL_SAFE_NO_PAD.encode(r#"{"alg":"HS256"}"#), URL_SAFE_NO_PAD.encode(payload))
    };
    for prefix in ["", "Bearer ", "Authorization: Bearer "] {
        let expired = convert::jwt(&(prefix.to_string() + &token(r#"{"sub":"ada","exp":126000}"#))).unwrap();
        assert_eq!(expired.text, "{\n  \"alg\": \"HS256\"\n}\n\n{\n  \"sub\": \"ada\",\n  \"exp\": 126000\n}");
        assert!(note(&expired).starts_with("Expired 1/2/70, "), "{}", note(&expired));
    }
    assert!(note(&convert::jwt(&token(r#"{"exp":99999999999}"#)).unwrap()).starts_with("Expires"));
    assert_eq!(note(&convert::jwt(&token("{}")).unwrap()), "The signature is not checked");
    assert!(convert::jwt("a.b").is_err());
    assert!(convert::jwt("a.b.c").is_err());
    assert!(error(convert::jwt("a.b.c.d.e")).contains("encrypted"));
}

#[test]
fn time_reads_every_unit() {
    for (input, utc, read_as) in [
        ("1700000000", "2023-11-14T22:13:20Z", "Read as seconds"),
        ("1700000000123", "2023-11-14T22:13:20.123Z", "Read as milliseconds"),
        ("1700000000123456", "2023-11-14T22:13:20.123Z", "Read as microseconds"),
        ("1700000000123456789", "2023-11-14T22:13:20.123Z", "Read as nanoseconds"),
        ("1700000000.5", "2023-11-14T22:13:20.500Z", "Read as seconds"),
        ("-1", "1969-12-31T23:59:59Z", "Read as seconds"),
        ("2023-11-14T23:13:20+01:00", "2023-11-14T22:13:20Z", ""),
        ("2023-11-14 22:13:20Z", "2023-11-14T22:13:20Z", ""),
        ("2023-11-14T22:13:20.5Z", "2023-11-14T22:13:20.500Z", ""),
        ("-0.5", "1969-12-31T23:59:59.500Z", "Read as seconds"),
        ("Tue, 14 Nov 2023 22:13:20 +0000", "2023-11-14T22:13:20Z", ""),
    ] {
        let output = convert::time(input).unwrap_or_else(|error| panic!("{input}: {}", say(&error)));
        assert_eq!((output.rows[0].value.as_str(), note(&output).as_str()), (utc, read_as), "{input}");
    }
}

#[test]
fn time_knows_what_is_local() {
    for input in ["2023-11-14", "2023-11-14T10:00:00", "2023-11-14 10:00"] {
        assert_eq!(note(&convert::time(input).unwrap()), "Read as local time");
    }
    assert!(convert::time("now").is_ok());
    // Half a second before 1970 is still in the second before it.
    assert_eq!(convert::time("-0.5").unwrap().rows[2].value, "-1");
    for wrong in ["yesterday", "9999999999999999999", "2023-13-01", "1.2.3", "-"] {
        assert!(convert::time(wrong).is_err(), "{wrong}");
    }
}

#[test]
fn hashes_the_bytes() {
    let rows = convert::hash("abc").rows;
    assert_eq!(rows[0].value, "900150983cd24fb0d6963f7d28e17f72");
    assert_eq!(rows[1].value, "a9993e364706816aba3e25717850c26c9cd0d89d");
    assert_eq!(rows[2].value, "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    assert_eq!(rows[3].value.len(), 128);
}

#[test]
fn nothing_gives_nothing() {
    for tool in Tool::ALL {
        for input in ["", "  \n "] {
            let request = Request { tool, second: false, lang: Lang::Auto, input: input.into(), amount: 1 };
            let output = convert::run(&request).unwrap();
            // Spaces are something to encode or hash.
            let empty = output.text.is_empty() && output.rows.is_empty();
            let expected = match tool {
                Tool::Uuid => false,
                Tool::Base64 | Tool::Url | Tool::Hash => input.is_empty(),
                _ => true,
            };
            assert_eq!(empty, expected, "{tool:?} {input:?}");
        }
    }
}
