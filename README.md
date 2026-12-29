# Recast

Paste text, get it converted. A small developer toolbox for [Omarchy](https://omarchy.org) that lives in the terminal, driven from the keyboard or the mouse.

![Recast tidying a YAML file](docs/screenshot.png)

- **Format** JSON, JSON5, YAML, TOML, XML, HTML, CSS, SQL, shell, JavaScript and TypeScript, PHP, GraphQL, and Markdown. It works out the language by itself, or you pick it with Ctrl+E. JSON can be minified too.
- **Base64** and **URL** encoding and decoding, including the URL-safe Base64 alphabet.
- **JWT** headers, payloads, and expiry. Signatures are not checked.
- **Time**: Unix seconds to nanoseconds, ISO 8601, and RFC 2822, in UTC and local time.
- **Hash**: MD5, SHA-1, SHA-256, and SHA-512.
- **UUID**: random (v4) or time-ordered (v7), up to 1000 at a time, copied one by one or all at once.

Everything happens on your machine, and nothing you paste is saved. The clipboard only gets what you copy.

## In a terminal

Launched from the app launcher, Recast opens a [foot](https://codeberg.org/dnkl/foot) window of its own. Run `recast` in a terminal and it opens right there instead, on its own and without the tray; `recast open` gives the window from there too.

Alt works in place of Ctrl in every shortcut, for terminals that keep some for themselves, as ghostty does with Ctrl+Enter and Ctrl+Tab.

## In the tray

Recast puts an icon in the tray. Click it for a panel that hangs from the bar over your other windows, and click it again, or press Escape, to close it. The panel stays up while you copy something from another window. Launching Recast gives an ordinary window instead, and takes along what was in the panel. Closing either one clears what you pasted and leaves the icon.

`recast popover` opens and closes the panel too, for a key binding. `recast tray` starts with only the icon. To have it there from login:

```bash
mkdir -p ~/.config/autostart
sed "s|^Exec=recast|Exec=$(command -v recast)|" share/recast-tray.desktop > ~/.config/autostart/recast-tray.desktop
```

## Shortcuts

| Key | Action |
| --- | --- |
| Ctrl+1 … 7 | Pick a tool |
| Ctrl+Tab / Ctrl+Shift+Tab | Next or previous tool |
| Ctrl+M | Switch between the tool's modes |
| Ctrl+E | Pick the language to format; type to search, also by short names such as `yml`, `ts`, or `bash` |
| Ctrl+Enter | Copy the result |
| Ctrl+Shift+Enter | Copy all UUIDs |
| Ctrl+Up / Ctrl+Down | Pick which row to copy |
| Ctrl+I | Use the result as input |
| Ctrl+G | Make new UUIDs |
| Ctrl+L | Clear the input |
| F1 or Ctrl+? | Show the shortcuts |
| Ctrl+W | Close the window, to the tray; Escape closes the panel too |
| Ctrl+Q | Quit, tray icon included |

## Build

```bash
sudo pacman -S --needed rust foot wl-clipboard prettier taplo-cli shfmt python-sqlparse libxml2
cargo test
bin/install
```

Mago, for PHP, isn't in Arch's repositories: install it with `mise use -g mago` or from the AUR before running the tests.

It is written in Rust with [ratatui](https://ratatui.rs). `src/app.rs` is what the window does, `src/view.rs` how it looks, and `src/daemon.rs` the process behind the tray icon, which opens each window as a process of its own.

JSON is formatted by Recast itself, keeping key order and numbers exactly as written. The other languages go through `prettier`, `taplo`, `shfmt`, `sqlformat`, `xmllint`, and [`mago`](https://github.com/carthage-software/mago); without one of them, Recast names the package to install.

## License

MIT
