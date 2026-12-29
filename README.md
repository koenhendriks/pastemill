# Pastemill

Paste text, get it converted. A small developer toolbox for [Omarchy](https://omarchy.org) that lives in the terminal, driven from the keyboard or the mouse.

![Pastemill tidying a YAML file](docs/screenshot.png)

- **Format** JSON, JSON5, YAML, TOML, XML, HTML, CSS, SQL, shell, JavaScript and TypeScript, PHP, GraphQL, and Markdown. It works out the language by itself, or you pick it with Ctrl+E. JSON can be minified too.
- **Base64** and **URL** encoding and decoding, including the URL-safe Base64 alphabet.
- **JWT** headers, payloads, and expiry. Signatures are not checked.
- **Time**: Unix seconds to nanoseconds, ISO 8601, and RFC 2822, in UTC and local time.
- **Hash**: MD5, SHA-1, SHA-256, and SHA-512.
- **UUID**: random (v4) or time-ordered (v7), up to 1000 at a time, copied one by one or all at once.

Everything happens on your machine, and nothing you paste is saved. The clipboard only gets what you copy.

## In a terminal

Launched from the app launcher, Pastemill opens a [foot](https://codeberg.org/dnkl/foot) window of its own. Run `pastemill` in a terminal and it opens right there instead, on its own and without the tray; `pastemill open` gives the window from there too.

Alt works in place of Ctrl in every shortcut, for terminals that keep some for themselves, as ghostty does with Ctrl+Enter and Ctrl+Tab.

## In the tray

Pastemill puts an icon in the tray. Click it for a panel that hangs from the bar over your other windows, and click it again, or press Escape, to close it. The panel stays up while you copy something from another window. Launching Pastemill gives an ordinary window instead, and takes along what was in the panel. Closing either one clears what you pasted and leaves the icon.

`pastemill popover` opens and closes the panel too, for a key binding. `pastemill tray` starts with only the icon. The AUR package does that at login; to stop it, copy `/etc/xdg/autostart/pastemill-tray.desktop` to `~/.config/autostart` and add the line `Hidden=true`. When you built it yourself, this has it there from login:

```bash
mkdir -p ~/.config/autostart
sed "s|^Exec=pastemill|Exec=$(command -v pastemill)|" share/pastemill-tray.desktop > ~/.config/autostart/pastemill-tray.desktop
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

## Install

Pastemill is for Linux with Wayland. The panel hangs from the bar on Hyprland; anywhere else it opens as an ordinary window. It follows Omarchy's theme and language, and has a dark theme and English without it.

On Arch and Omarchy, install [`pastemill`](https://aur.archlinux.org/packages/pastemill) from the AUR:

```bash
yay -S pastemill
```

The formatters are optional: `prettier`, `taplo-cli`, `shfmt`, `python-sqlparse`, `libxml2`, and `mago`. Pastemill says which one to install when it needs it.

To build it yourself, with Rust 1.91 or newer:

```bash
git clone https://github.com/koenhendriks/pastemill
cd pastemill
sudo pacman -S --needed rust foot wl-clipboard prettier taplo-cli shfmt python-sqlparse libxml2
bin/install
```

That puts it under `~/.local`; `bin/install /some/prefix` puts it elsewhere. To remove it, quit Pastemill and delete what was installed:

```bash
rm -r ~/.local/bin/pastemill ~/.local/share/applications/pastemill.desktop \
  ~/.local/share/icons/hicolor/scalable/apps/pastemill.svg ~/.local/share/licenses/pastemill
```

Mago, for PHP, isn't in Arch's repositories: install it with `mise use -g mago` or from the AUR. All the formatters are optional to run Pastemill, and needed for its tests.


JSON is formatted by Pastemill itself, keeping key order and numbers exactly as written. The other languages go through `prettier`, `taplo`, `shfmt`, `sqlformat`, `xmllint`, and [`mago`](https://github.com/carthage-software/mago); without one of them, Pastemill names the package to install.

## Contributing

Bug reports, languages, and pull requests are welcome: see [CONTRIBUTING.md](CONTRIBUTING.md).

## License

[MIT](LICENSE). It started from the Omarchy app templates, under the same license.
