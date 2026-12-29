//! What Pastemill follows on the desktop, live: Omarchy's theme and language.

use std::path::{Path, PathBuf};

use notify::{RecommendedWatcher, RecursiveMode, Watcher};

use crate::i18n::Language;
use crate::theme::Theme;

#[derive(Clone)]
pub struct Paths {
    pub theme: PathBuf,
    pub language: PathBuf,
}

impl Paths {
    pub fn omarchy() -> Self {
        let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
        Self {
            theme: home.join(".local/state/omarchy/current/theme/colors.toml"),
            language: home.join(".config/omarchy/language"),
        }
    }

    pub fn read(&self) -> (Theme, Language) {
        (Theme::read(&self.theme), Language::read(&self.language))
    }
}

/// Calls back with the new theme and language after each change, until dropped.
pub struct Follow {
    stop: std::sync::mpsc::Sender<bool>,
}

impl Follow {
    pub fn new(paths: Paths, mut changed: impl FnMut(Theme, Language) + Send + 'static) -> Self {
        let (sender, receiver) = std::sync::mpsc::channel();
        let stop = sender.clone();
        std::thread::spawn(move || {
            let arm = || {
                let sender = sender.clone();
                let mut watcher: RecommendedWatcher = notify::recommended_watcher(move |event: notify::Result<_>| {
                    let read_only = matches!(event, Ok(notify::Event { kind: notify::EventKind::Access(_), .. }));
                    if !read_only {
                        let _ = sender.send(true);
                    }
                })
                .ok()?;
                for file in [&paths.theme, &paths.language] {
                    for folder in folders(file) {
                        let _ = watcher.watch(folder, RecursiveMode::NonRecursive);
                    }
                }
                Some(watcher)
            };
            let mut _watcher = arm();
            while receiver.recv() == Ok(true) {
                // A theme switch replaces many files; read them once it's done.
                while receiver.recv_timeout(std::time::Duration::from_millis(80)) == Ok(true) {}
                // Folders are replaced rather than edited, which drops their
                // watch, so arm them again before reading.
                _watcher = arm();
                let (theme, language) = paths.read();
                changed(theme, language);
            }
        });
        Self { stop }
    }
}

impl Drop for Follow {
    fn drop(&mut self) {
        let _ = self.stop.send(false);
    }
}

/// The file's folder and the one above it, which sees the folder replaced; or
/// before Omarchy has made them, the nearest that exists.
fn folders(file: &Path) -> impl Iterator<Item = &Path> {
    file.ancestors().skip(1).filter(|folder| folder.is_dir()).take(2)
}
