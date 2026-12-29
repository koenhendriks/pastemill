//! Runs a window in the terminal it was started in.

use std::io::{BufRead, BufReader, stdout};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};

use crossterm::event::{
    DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, EnableMouseCapture, KeyboardEnhancementFlags,
    PopKeyboardEnhancementFlags, PushKeyboardEnhancementFlags,
};
use crossterm::execute;
use crossterm::terminal::supports_keyboard_enhancement;

use crate::app::{App, Exit};
use crate::clipboard::Desktop;
use crate::convert::{self, Outcome, Request};
use crate::daemon::{ToDaemon, ToWindow, receive, send};
use crate::i18n::Language;
use crate::settings::{Follow, Paths};
use crate::theme::Theme;
use crate::view;

enum Event {
    Terminal(crossterm::event::Event),
    Done(u64, Outcome),
    Look(Theme, Language),
    Daemon(ToWindow),
    HungUp,
}

/// Converts what it is handed on its own thread. While one conversion runs,
/// only the last request waits, so fast typing doesn't pile them up.
pub fn worker(done: impl Fn(u64, Outcome) + Send + 'static) -> impl Fn(u64, Request) {
    let (sender, requests) = channel::<(u64, Request)>();
    std::thread::spawn(move || {
        while let Ok(mut next) = requests.recv() {
            while let Ok(newer) = requests.try_recv() {
                next = newer;
            }
            done(next.0, convert::run(&next.1));
        }
    });
    move |generation, request| {
        let _ = sender.send((generation, request));
    }
}

/// `daemon` is the socket of the process that opened this window; without one
/// it stands on its own, in a terminal the user already had.
pub fn run(daemon: Option<&Path>, panel: bool) -> std::io::Result<()> {
    let (sender, events) = channel();
    let mut daemon = daemon.map(|socket| connect(socket, panel, sender.clone())).transpose()?;

    let results = sender.clone();
    let submit = worker(move |generation, outcome| {
        let _ = results.send(Event::Done(generation, outcome));
    });
    let mut app = App::new(Box::new(Desktop), Box::new(submit));
    app.panel = panel;
    let paths = Paths::omarchy();
    (app.theme, app.language) = paths.read();
    let looks = sender.clone();
    let _follow = Follow::new(paths, move |theme, language| {
        let _ = looks.send(Event::Look(theme, language));
    });

    let mut terminal = ratatui::init();
    let enhanced = supports_keyboard_enhancement().unwrap_or(false);
    execute!(stdout(), EnableMouseCapture, EnableBracketedPaste)?;
    if enhanced {
        let flags = KeyboardEnhancementFlags::DISAMBIGUATE_ESCAPE_CODES | KeyboardEnhancementFlags::REPORT_ALTERNATE_KEYS;
        execute!(stdout(), PushKeyboardEnhancementFlags(flags))?;
    }
    std::thread::spawn(move || {
        while let Ok(event) = crossterm::event::read() {
            if sender.send(Event::Terminal(event)).is_err() {
                return;
            }
        }
        let _ = sender.send(Event::HungUp);
    });

    let mut saved = app.saved;
    let ended = loop {
        if let Err(error) = terminal.draw(|frame| view::draw(&mut app, frame)) {
            break Err(error);
        }
        let wait = app.deadline().map_or(Duration::from_secs(3600), |at| at.saturating_duration_since(Instant::now()));
        let mut next = match events.recv_timeout(wait) {
            Ok(event) => Some(event),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => break Ok(()),
        };
        // All that has arrived, then one frame: a paste into a terminal that
        // doesn't bracket it comes in a key at a time.
        let mut gone = false;
        while let Some(event) = next {
            match event {
                Event::Terminal(event) => app.handle(event),
                Event::Done(generation, outcome) => app.done(generation, outcome),
                Event::Look(theme, language) => (app.theme, app.language) = (theme, language),
                Event::Daemon(ToWindow::Start { saved: from, text }) => {
                    app.restore(from, &text);
                    saved = from;
                }
                Event::Daemon(ToWindow::Take) => {
                    if let Some(daemon) = &mut daemon {
                        let _ = send(daemon, &ToDaemon::Text(app.input.text().into()));
                    }
                    gone = true;
                }
                Event::Daemon(ToWindow::Close) | Event::HungUp => gone = true,
            }
            next = if gone || app.exit.is_some() { None } else { events.try_recv().ok() };
        }
        if let Some(daemon) = &mut daemon {
            if app.saved != saved {
                saved = app.saved;
                let _ = send(daemon, &ToDaemon::Saved(saved));
            }
            if app.exit == Some(Exit::Quit) {
                let _ = send(daemon, &ToDaemon::Quit);
            }
        }
        if gone || app.exit.is_some() {
            break Ok(());
        }
    };

    if enhanced {
        let _ = execute!(stdout(), PopKeyboardEnhancementFlags);
    }
    let _ = execute!(stdout(), DisableBracketedPaste, DisableMouseCapture);
    ratatui::restore();
    ended
}

fn connect(socket: &Path, panel: bool, events: Sender<Event>) -> std::io::Result<UnixStream> {
    let mut stream = UnixStream::connect(socket)?;
    send(&mut stream, &ToDaemon::Ui { panel })?;
    let reader = stream.try_clone()?;
    std::thread::spawn(move || {
        for line in BufReader::new(reader).lines().map_while(Result::ok) {
            if let Some(message) = receive(&line) {
                let _ = events.send(Event::Daemon(message));
            }
        }
    });
    Ok(stream)
}
