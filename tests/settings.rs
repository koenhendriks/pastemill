use std::fs;
use std::sync::mpsc::channel;
use std::time::Duration;

use ratatui::style::Color;
use pastemill::settings::{Follow, Paths};
use pastemill::theme::Theme;

const PATIENCE: Duration = Duration::from_secs(5);

#[test]
fn the_theme_falls_back() {
    let theme = Theme::default();
    assert_eq!(theme.accent, Color::Rgb(0xff, 0xd6, 0x0a));
    assert_eq!(theme.on_accent, Color::Rgb(0, 0, 0));
}

#[test]
fn the_theme_reads_the_palette() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("colors.toml");
    fs::write(
        &file,
        "mode = \"light\"\naccent = \"#112233\"\nbg = #fafafa # paper\nforeground = '#202020'\ncolor1 = \"#aa0000\"\nbad = \"#é1234\"\n",
    )
    .unwrap();
    let theme = Theme::read(&file);
    assert_eq!(theme.accent, Color::Rgb(0x11, 0x22, 0x33));
    assert_eq!(theme.on_accent, Color::Rgb(255, 255, 255));
    assert_eq!(theme.background, Color::Rgb(0xfa, 0xfa, 0xfa));
    assert_eq!(theme.foreground, Color::Rgb(0x20, 0x20, 0x20));
    assert_eq!(theme.error, Color::Rgb(0xaa, 0, 0));
}

/// Omarchy replaces the whole theme folder, and there is no ~/.config/omarchy
/// before the first language is picked.
#[test]
fn changes_are_followed() {
    let folder = tempfile::tempdir().unwrap();
    let paths = Paths {
        theme: folder.path().join("current/theme/colors.toml"),
        language: folder.path().join("omarchy/language"),
    };
    let write_theme = |accent: &str| {
        let next = folder.path().join("current/next");
        fs::create_dir_all(&next).unwrap();
        fs::write(next.join("colors.toml"), format!("accent = \"{accent}\"\n")).unwrap();
        let _ = fs::remove_dir_all(folder.path().join("current/theme"));
        fs::rename(next, folder.path().join("current/theme")).unwrap();
    };
    write_theme("#111111");

    let (sender, changes) = channel();
    let _follow = Follow::new(paths, move |theme, language| {
        let _ = sender.send((theme.accent, language.tr("Copy").to_string()));
    });
    let wait_for = |accent: u8, copy: &str| {
        let wanted = (Color::Rgb(accent, accent, accent), copy.to_string());
        while changes.recv_timeout(PATIENCE).unwrap_or_else(|_| panic!("never saw {wanted:?}")) != wanted {}
    };
    std::thread::sleep(Duration::from_millis(200));
    write_theme("#222222");
    wait_for(0x22, "Copy");
    write_theme("#333333");
    wait_for(0x33, "Copy");
    fs::create_dir(folder.path().join("omarchy")).unwrap();
    std::thread::sleep(Duration::from_millis(200));
    fs::write(folder.path().join("omarchy/language"), "nl\n").unwrap();
    wait_for(0x33, "Kopiëren");
}
