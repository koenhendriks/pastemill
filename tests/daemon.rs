use std::cell::RefCell;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use pastemill::app::Saved;
use pastemill::convert::Tool;
use pastemill::daemon::{Daemon, Event, ToDaemon, ToWindow, command, listen, receive, send};
use pastemill::desktop::{Desktop, Monitor, place};
use pastemill::tray::{TrayEvent, icon};

#[derive(Clone, Default)]
struct Fake(Arc<Mutex<Vec<&'static str>>>);

impl Desktop for Fake {
    fn open_window(&mut self) {
        self.0.lock().unwrap().push("window");
    }

    fn open_panel(&mut self, at_pointer: bool) {
        self.0.lock().unwrap().push(if at_pointer { "panel at pointer" } else { "panel" });
    }

    fn focus_window(&mut self) {
        self.0.lock().unwrap().push("focus");
    }
}

struct Pastemill {
    daemon: RefCell<Daemon<Fake>>,
    events: Receiver<Event>,
    socket: PathBuf,
    did: Fake,
    _folder: tempfile::TempDir,
}

impl Pastemill {
    fn new() -> Self {
        let folder = tempfile::tempdir().unwrap();
        let socket = folder.path().join("pastemill/instance.sock");
        assert!(!command(&socket, &ToDaemon::Open));
        let (sender, events) = channel();
        listen(&socket, sender).unwrap();
        let did = Fake::default();
        Self { daemon: RefCell::new(Daemon::new(did.clone())), events, socket, did, _folder: folder }
    }

    fn work(&self) {
        while let Ok(event) = self.events.recv_timeout(Duration::from_millis(100)) {
            self.daemon.borrow_mut().handle(event);
        }
    }

    fn tray(&self, event: TrayEvent) {
        self.daemon.borrow_mut().handle(Event::Tray(event));
    }

    /// What it did to the desktop since the last time.
    fn did(&self) -> Vec<&'static str> {
        self.work();
        std::mem::take(&mut *self.did.0.lock().unwrap())
    }

    /// A window that has opened, and what it was started with.
    fn window(&self, panel: bool) -> (Client, ToWindow) {
        let stream = UnixStream::connect(&self.socket).unwrap();
        stream.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        let mut client = Client { reader: BufReader::new(stream.try_clone().unwrap()), stream };
        client.say(&ToDaemon::Ui { panel });
        self.work();
        let start = client.hear();
        (client, start)
    }
}

struct Client {
    stream: UnixStream,
    reader: BufReader<UnixStream>,
}

impl Client {
    fn say(&mut self, message: &ToDaemon) {
        send(&mut self.stream, message).unwrap();
    }

    fn hear(&mut self) -> ToWindow {
        let mut line = String::new();
        self.reader.read_line(&mut line).unwrap();
        receive(line.trim_end()).unwrap()
    }
}

#[test]
fn a_second_pastemill_asks_the_first() {
    let pastemill = Pastemill::new();
    let mode = std::fs::metadata(&pastemill.socket).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
    // A plain word, as a script could send it.
    UnixStream::connect(&pastemill.socket).unwrap().write_all(b"open\nnonsense\n").unwrap();
    assert_eq!(pastemill.did(), ["window"]);
    // Launched twice in a hurry, it still opens once.
    assert!(command(&pastemill.socket, &ToDaemon::Open));
    assert_eq!(pastemill.did(), Vec::<&str>::new());
    let (_window, _) = pastemill.window(false);
    assert!(command(&pastemill.socket, &ToDaemon::Open));
    assert_eq!(pastemill.did(), ["focus"]);
}

#[test]
fn the_tray_opens_and_closes_the_panel() {
    let pastemill = Pastemill::new();
    pastemill.tray(TrayEvent::Available);
    pastemill.tray(TrayEvent::Click);
    assert_eq!(pastemill.did(), ["panel at pointer"]);
    let (mut panel, _) = pastemill.window(true);
    pastemill.tray(TrayEvent::Open);
    assert_eq!(pastemill.did(), Vec::<&str>::new());
    pastemill.tray(TrayEvent::Click);
    assert_eq!(panel.hear(), ToWindow::Close);
    drop(panel);
    pastemill.work();
    assert!(!pastemill.daemon.borrow().done());

    assert!(command(&pastemill.socket, &ToDaemon::Popover));
    assert_eq!(pastemill.did(), ["panel"]);
}

#[test]
fn an_open_window_is_brought_forward() {
    let pastemill = Pastemill::new();
    pastemill.tray(TrayEvent::Available);
    let (_window, _) = pastemill.window(false);
    pastemill.tray(TrayEvent::Click);
    pastemill.tray(TrayEvent::Open);
    pastemill.tray(TrayEvent::Window);
    assert_eq!(pastemill.did(), ["focus", "focus", "focus"]);
}

#[test]
fn the_text_moves_from_the_panel_to_a_window_only() {
    let pastemill = Pastemill::new();
    pastemill.tray(TrayEvent::Available);
    let (mut panel, start) = pastemill.window(true);
    assert_eq!(start, ToWindow::Start { saved: Saved::default(), text: String::new() });
    let saved = Saved { tool: Tool::Hash, ..Saved::default() };
    panel.say(&ToDaemon::Saved(saved));
    assert!(command(&pastemill.socket, &ToDaemon::Open));
    pastemill.work();
    assert_eq!(panel.hear(), ToWindow::Take);
    panel.say(&ToDaemon::Text("two\n\"lines\"".into()));
    drop(panel);
    assert_eq!(pastemill.did(), ["window"]);
    let (window, start) = pastemill.window(false);
    assert_eq!(start, ToWindow::Start { saved, text: "two\n\"lines\"".into() });

    // Closed, the text is gone, but not which tool it was on.
    drop(window);
    pastemill.work();
    let (_window, start) = pastemill.window(false);
    assert_eq!(start, ToWindow::Start { saved, text: String::new() });
}

#[test]
fn without_a_tray_the_last_window_ends_it() {
    let pastemill = Pastemill::new();
    let (window, _) = pastemill.window(false);
    assert!(!pastemill.daemon.borrow().done());
    drop(window);
    pastemill.work();
    assert!(pastemill.daemon.borrow().done());
}

#[test]
fn quitting_closes_the_window_too() {
    let pastemill = Pastemill::new();
    pastemill.tray(TrayEvent::Available);
    let (mut window, _) = pastemill.window(false);
    pastemill.tray(TrayEvent::Quit);
    assert_eq!(window.hear(), ToWindow::Close);
    assert!(pastemill.daemon.borrow().done());
}

#[test]
fn the_panel_hangs_from_the_bar() {
    let monitor = |reserved| Monitor {
        name: "A".into(),
        x: 1280,
        y: 0,
        width: 2560,
        height: 1440,
        reserved,
        focused: true,
    };
    let size = (780, 560);
    let top = monitor([0, 26, 0, 0]);
    assert_eq!(place(Some((2500, 12)), &top, size), (2500 - 1280 - 390, 32));
    // It stays on the screen at either end.
    assert_eq!(place(Some((3700, 12)), &top, size), (2560 - 780 - 6, 32));
    assert_eq!(place(Some((1300, 12)), &top, size), (6, 32));
    // Bars on the other edges.
    assert_eq!(place(Some((2500, 1430)), &monitor([0, 0, 0, 26]), size), (830, 1440 - 26 - 560 - 6));
    assert_eq!(place(Some((1290, 700)), &monitor([26, 0, 0, 0]), size), (32, 420));
    assert_eq!(place(Some((3830, 700)), &monitor([0, 0, 26, 0]), size), (2560 - 26 - 780 - 6, 420));
    // Without a pointer, top and center.
    assert_eq!(place(None, &top, size), (890, 32));
    // A screen smaller than the panel shows its start.
    let small = Monitor { width: 640, height: 480, ..top };
    assert_eq!(place(Some((1500, 12)), &small, size), (6, 32));
}

#[test]
fn the_icon_takes_the_accent() {
    let icon = icon((0x11, 0x22, 0x33));
    assert_eq!((icon.width, icon.height, icon.data.len()), (64, 64, 64 * 64 * 4));
    let at = |x: usize, y: usize| &icon.data[(y * 64 + x) * 4..][..4];
    assert_eq!(at(30, 32), [0xff, 0x11, 0x22, 0x33]);
    assert_eq!(at(0, 0)[0], 0);
}
