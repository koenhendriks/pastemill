# Contributing

## Bugs

Say what you pasted, what you expected, and what came out, with the output of `pastemill --version`. Leave real tokens, keys, and customer data out of it: issues are public.

If it is a security problem, report it privately through the repository's Security tab instead of an issue.

## Code

```bash
cargo test
cargo clippy --all-targets
```

The tests run every formatter, so they need all the packages the README lists, Mago included. They never open a window.

- `src/convert.rs`, `src/format.rs`, and `src/json.rs` do the converting: text in, text out.
- `src/app.rs` is what a window does with keys, clicks, and pastes, `src/view.rs` how it looks, and `src/editor.rs` the text area.
- `src/daemon.rs` is the process behind the tray icon. It opens each window as a process of its own (`src/terminal.rs`), so closing one takes what was pasted along. `src/desktop.rs` places them.

Nothing that is pasted may be written to disk, logged, or sent anywhere.

## Languages

Copy `i18n/en.json` to the code of the language, such as `i18n/de.json`, translate the right-hand side, and keep placeholders such as `%1`. Then add it to `CATALOGS` in `src/i18n.rs`, and its short date format below that. The tests check the rest.
