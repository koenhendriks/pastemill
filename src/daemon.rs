//! The process behind the tray icon. There is one per user; it opens the
//! windows, each a process of its own, and knows them by their connection to
//! its socket. A window closed takes the text in it along.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::app::Saved;
use crate::desktop::Desktop;
use crate::i18n::Language;
use crate::settings::{Follow, Paths};
use crate::theme::Theme;
use crate::tray::{Tray, TrayEvent};

/// How long a window may take to open before it is given up on.
const OPENING: Duration = Duration::from_secs(5);
/// At login Pastemill can start ahead of the shell that hosts the tray.
const TRAY_PATIENCE: Duration = Duration::from_secs(60);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ToDaemon {
    Open,
    Popover,
    Tray,
    Quit,
    /// A window says it's there.
    Ui { panel: bool },
    Saved(Saved),
    /// The answer to `Take`.
    Text(String),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ToWindow {
    Start { saved: Saved, text: String },
    /// Hand over the text and close: it moves to another window.
    Take,
    Close,
}

pub fn send(to: &mut impl Write, message: &impl Serialize) -> std::io::Result<()> {
    let line = serde_json::to_string(message)?;
    // A command is a bare word on the wire: `open`.
    writeln!(to, "{}", line.trim_matches('"'))
}

pub fn receive<T: DeserializeOwned>(line: &str) -> Option<T> {
    serde_json::from_str(line).or_else(|_| serde_json::from_str(&format!("\"{line}\""))).ok()
}

/// Only in the user's own runtime folder. In a shared one, such as /tmp,
/// someone else could listen first and be handed what was pasted.
pub fn socket_path() -> std::io::Result<PathBuf> {
    let runtime = std::env::var_os("XDG_RUNTIME_DIR").filter(|folder| !folder.is_empty());
    let runtime = runtime.ok_or_else(|| std::io::Error::other("XDG_RUNTIME_DIR is not set"))?;
    Ok(PathBuf::from(runtime).join("pastemill/instance.sock"))
}

/// Hands a command to the Pastemill that is running; false when there is none.
pub fn command(socket: &Path, message: &ToDaemon) -> bool {
    UnixStream::connect(socket).is_ok_and(|mut stream| send(&mut stream, message).is_ok())
}

#[derive(Debug)]
pub enum Event {
    Connected(u64, UnixStream),
    Message(u64, ToDaemon),
    Disconnected(u64),
    Tray(TrayEvent),
}

pub fn listen(socket: &Path, events: Sender<Event>) -> std::io::Result<()> {
    if let Some(folder) = socket.parent() {
        std::fs::DirBuilder::new().recursive(true).mode(0o700).create(folder)?;
    }
    // One left by a Pastemill that crashed refuses connections; `command` has
    // already found nobody listening, so it's safe to take over.
    let _ = std::fs::remove_file(socket);
    let listener = UnixListener::bind(socket)?;
    std::fs::set_permissions(socket, std::fs::Permissions::from_mode(0o600))?;
    std::thread::spawn(move || {
        for (id, stream) in (0..).zip(listener.incoming().map_while(Result::ok)) {
            let Ok(writer) = stream.try_clone() else { continue };
            let events = events.clone();
            std::thread::spawn(move || {
                let _ = events.send(Event::Connected(id, writer));
                for line in BufReader::new(stream).lines().map_while(Result::ok) {
                    if let Some(message) = receive(&line) {
                        let _ = events.send(Event::Message(id, message));
                    }
                }
                let _ = events.send(Event::Disconnected(id));
            });
        }
    });
    Ok(())
}

pub struct Daemon<D: Desktop> {
    desktop: D,
    connections: HashMap<u64, UnixStream>,
    /// The window that is open, and whether it is the panel. There is one at
    /// a time.
    window: Option<(u64, bool)>,
    opening: Option<Instant>,
    /// On its way from one window to the next.
    text: String,
    saved: Saved,
    /// Once there has been a tray, one that goes away is only restarting.
    has_tray: bool,
    done: bool,
}

impl<D: Desktop> Daemon<D> {
    pub fn new(desktop: D) -> Self {
        Self {
            desktop,
            connections: HashMap::new(),
            window: None,
            opening: None,
            text: String::new(),
            saved: Saved::default(),
            has_tray: false,
            done: false,
        }
    }

    pub fn done(&self) -> bool {
        self.done
    }

    fn is_opening(&self) -> bool {
        self.opening.is_some_and(|since| since.elapsed() < OPENING)
    }

    fn tell(&mut self, id: u64, message: &ToWindow) {
        if let Some(stream) = self.connections.get_mut(&id) {
            let _ = send(stream, message);
        }
    }

    pub fn open_window(&mut self) {
        match self.window {
            Some((_, false)) => self.desktop.focus_window(),
            Some((id, true)) => self.tell(id, &ToWindow::Take),
            None if self.is_opening() => {}
            None => {
                self.opening = Some(Instant::now());
                self.desktop.open_window();
            }
        }
    }

    pub fn open_panel(&mut self, at_pointer: bool) {
        match self.window {
            Some((_, false)) => self.desktop.focus_window(),
            None if !self.is_opening() => {
                self.opening = Some(Instant::now());
                self.desktop.open_panel(at_pointer);
            }
            _ => {}
        }
    }

    fn toggle_panel(&mut self, at_pointer: bool) {
        match self.window {
            Some((id, true)) => self.tell(id, &ToWindow::Close),
            _ => self.open_panel(at_pointer),
        }
    }

    fn quit(&mut self) {
        if let Some((id, _)) = self.window {
            self.tell(id, &ToWindow::Close);
        }
        self.done = true;
    }

    pub fn handle(&mut self, event: Event) {
        match event {
            Event::Connected(id, stream) => {
                self.connections.insert(id, stream);
            }
            Event::Disconnected(id) => {
                self.connections.remove(&id);
                if self.window.is_some_and(|(window, _)| window == id) {
                    self.window = None;
                    self.leave_without_tray();
                }
            }
            Event::Message(_, ToDaemon::Open) => self.open_window(),
            Event::Message(_, ToDaemon::Popover) => self.toggle_panel(false),
            Event::Message(_, ToDaemon::Tray) => {}
            Event::Message(_, ToDaemon::Quit) => self.quit(),
            Event::Message(id, ToDaemon::Ui { panel }) => {
                self.window = Some((id, panel));
                self.opening = None;
                let text = std::mem::take(&mut self.text);
                self.tell(id, &ToWindow::Start { saved: self.saved, text });
            }
            Event::Message(_, ToDaemon::Saved(saved)) => self.saved = saved,
            Event::Message(id, ToDaemon::Text(text)) => {
                if self.window.is_some_and(|(window, _)| window == id) {
                    self.window = None;
                    self.text = text;
                    self.open_window();
                }
            }
            Event::Tray(TrayEvent::Click) => self.toggle_panel(true),
            Event::Tray(TrayEvent::Open) => self.open_panel(true),
            Event::Tray(TrayEvent::Window) => self.open_window(),
            Event::Tray(TrayEvent::Quit) => self.quit(),
            Event::Tray(TrayEvent::Available) => self.has_tray = true,
            Event::Tray(TrayEvent::Missing) => {}
        }
    }

    /// With no window and no icon there is no way back to Pastemill.
    pub fn leave_without_tray(&mut self) {
        if !self.has_tray && self.window.is_none() && !self.is_opening() {
            self.done = true;
        }
    }
}

/// Runs until Pastemill is quit. `first` is what it was started to do.
pub fn run(socket: &Path, desktop: impl Desktop, first: ToDaemon) -> std::io::Result<()> {
    let (sender, events): (Sender<Event>, Receiver<Event>) = channel();
    listen(socket, sender.clone())?;
    let mut daemon = Daemon::new(desktop);
    let started = Instant::now();
    match first {
        ToDaemon::Open => daemon.open_window(),
        ToDaemon::Popover => daemon.open_panel(false),
        _ => {}
    }

    let paths = Paths::omarchy();
    let (theme, language) = paths.read();
    let (missing, was_missing) = channel();
    let to_daemon = sender.clone();
    let tray = Tray::show(theme, language, move |event| {
        if event == TrayEvent::Missing {
            let _ = missing.send(());
        }
        let _ = to_daemon.send(Event::Tray(event));
    });
    // A tray that is missing is reported before `show` returns.
    daemon.has_tray = tray.is_some() && was_missing.try_recv().is_err();
    let _follow = tray.clone().map(|tray| {
        Follow::new(paths, move |theme: Theme, language: Language| {
            tray.update(|tray| {
                tray.theme = theme;
                tray.language = language;
            });
        })
    });

    while !daemon.done() {
        match events.recv_timeout(Duration::from_secs(if daemon.has_tray { 3600 } else { 1 })) {
            Ok(event) => daemon.handle(event),
            Err(RecvTimeoutError::Timeout) => {
                if started.elapsed() > TRAY_PATIENCE {
                    daemon.leave_without_tray();
                }
            }
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    if let Some(tray) = tray {
        tray.shutdown().wait();
    }
    let _ = std::fs::remove_file(socket);
    Ok(())
}
