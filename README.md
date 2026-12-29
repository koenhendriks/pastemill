# Recast

Paste text, get it converted. A small developer toolbox for [Omarchy](https://omarchy.org), driven from the keyboard.

![Recast tidying a YAML file](docs/screenshot.png)

- **Format** JSON, JSON5, YAML, TOML, XML, HTML, CSS, SQL, shell, JavaScript and TypeScript, PHP, GraphQL, and Markdown. It works out the language by itself, or you pick it with Ctrl+E. JSON can be minified too.
- **Base64** and **URL** encoding and decoding, including the URL-safe Base64 alphabet.
- **JWT** headers, payloads, and expiry. Signatures are not checked.
- **Time**: Unix seconds to nanoseconds, ISO 8601, and RFC 2822, in UTC and local time.
- **Hash**: MD5, SHA-1, SHA-256, and SHA-512.
- **UUID**: five at a time, random (v4) or time-ordered (v7).

Everything happens on your machine, and nothing you paste is saved. The clipboard only gets what you copy.

## In the tray

Recast puts an icon in the tray. Closing the window keeps the icon, and clears what you pasted; click it to open the window again. `recast tray` starts with only the icon. To have it there from login:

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
| Ctrl+Up / Ctrl+Down | Pick which row to copy |
| Ctrl+I | Use the result as input |
| Ctrl+G | Make new UUIDs |
| Ctrl+L | Clear the input |
| F1 or Ctrl+? | Show the shortcuts |
| Ctrl+W | Close the window, to the tray |
| Ctrl+Q | Quit, tray icon included |

## Build

```bash
sudo pacman -S --needed base-devel cmake qt6-base qt6-declarative qt6-svg qt6-wayland \
  prettier taplo-cli shfmt python-sqlparse libxml2
bin/test
cmake --install build --prefix ~/.local
```

Mago, for PHP, isn't in Arch's repositories: install it with `mise use -g mago` or from the AUR before running the tests.

JSON is formatted by Recast itself, keeping key order and numbers exactly as written. The other languages go through `prettier`, `taplo`, `shfmt`, `sqlformat`, `xmllint`, and [`mago`](https://github.com/carthage-software/mago); without one of them, Recast names the package to install.

## License

MIT
