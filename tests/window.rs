//! Drives a window the way the terminal does, and looks at what it draws.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers as Mod, MouseButton, MouseEvent, MouseEventKind};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use pastemill::app::{App, Exit, Focus, Overlay, Saved, Target};
use pastemill::clipboard::Clipboard;
use pastemill::convert::{Outcome, Tool};
use pastemill::format::Lang;
use pastemill::i18n::Language;
use pastemill::terminal::worker;
use pastemill::view;

#[derive(Clone, Default)]
struct Fake(Rc<RefCell<String>>);

impl Clipboard for Fake {
    fn copy(&mut self, text: &str) {
        *self.0.borrow_mut() = text.into();
    }

    fn paste(&mut self) -> Option<String> {
        Some(self.0.borrow().clone())
    }
}

struct Window {
    app: App,
    clipboard: Fake,
    results: Receiver<(u64, Outcome)>,
    terminal: Terminal<TestBackend>,
}

impl Window {
    fn new() -> Self {
        Self::sized(110, 32)
    }

    fn sized(width: u16, height: u16) -> Self {
        let clipboard = Fake::default();
        let (sender, results) = channel();
        let submit = worker(move |generation, outcome| {
            let _ = sender.send((generation, outcome));
        });
        let app = App::new(Box::new(clipboard.clone()), Box::new(submit));
        let terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        let mut window = Self { app, clipboard, results, terminal };
        window.draw();
        window
    }

    fn draw(&mut self) -> String {
        self.terminal.draw(|frame| view::draw(&mut self.app, frame)).unwrap();
        self.terminal.backend().to_string()
    }

    fn press(&mut self, modifiers: Mod, code: KeyCode) {
        self.app.handle(Event::Key(KeyEvent::new(code, modifiers)));
        self.draw();
    }

    fn ctrl(&mut self, c: char) {
        self.press(Mod::CONTROL, KeyCode::Char(c));
    }

    fn key(&mut self, code: KeyCode) {
        self.press(Mod::NONE, code);
    }

    fn type_(&mut self, text: &str) {
        for c in text.chars() {
            self.key(KeyCode::Char(c));
        }
    }

    /// Waits for the last conversion asked for.
    fn settle(&mut self) {
        while let Ok((generation, outcome)) = self.results.recv_timeout(Duration::from_millis(1500)) {
            let before = self.app.has_result();
            self.app.done(generation, outcome);
            if before != self.app.has_result() || self.app.error.is_some() {
                break;
            }
        }
        self.draw();
    }

    fn copied(&self) -> String {
        self.clipboard.0.borrow().clone()
    }

    fn mouse(&mut self, kind: MouseEventKind, column: u16, row: u16) {
        self.app.handle(Event::Mouse(MouseEvent { kind, column, row, modifiers: Mod::NONE }));
        self.draw();
    }

    fn click(&mut self, target: Target) {
        let (area, _) = *self.app.targets.iter().find(|(_, it)| *it == target).expect("it should be on screen");
        self.mouse(MouseEventKind::Down(MouseButton::Left), area.x, area.y);
        self.mouse(MouseEventKind::Up(MouseButton::Left), area.x, area.y);
    }
}

#[test]
fn formats_and_copies() {
    let mut window = Window::new();
    let screen = window.draw();
    assert!(screen.contains("Paste JSON, YAML"), "{screen}");
    assert!(screen.contains("F1 shows the shortcuts"));

    window.type_("a:   1");
    window.settle();
    assert_eq!(window.app.result.text, "a: 1");
    assert!(window.draw().contains("Read as YAML"));
    window.press(Mod::CONTROL, KeyCode::Enter);
    assert_eq!(window.copied(), "a: 1");
    assert!(window.draw().contains("Copied"));
}

#[test]
fn only_the_last_input_counts() {
    let mut window = Window::new();
    for number in 0..20 {
        window.ctrl('a');
        window.app.paste(&format!("a:   {number}"));
    }
    // Asked for while it's still busy, and done once it isn't.
    window.press(Mod::CONTROL, KeyCode::Enter);
    assert_eq!(window.copied(), "");
    window.settle();
    assert_eq!(window.copied(), "a: 19");

    window.ctrl('2');
    window.ctrl('l');
    window.app.paste(&"a".repeat(300_000));
    assert!(!window.app.has_result());
    window.settle();
    assert_eq!(window.app.result.text.len(), 400_000);
}

#[test]
fn picks_a_language() {
    let mut window = Window::new();
    window.type_("x");
    window.ctrl('e');
    assert_eq!(window.app.found().len(), 13);
    assert!(window.draw().contains("Detect language"));
    window.type_("yml");
    assert_eq!(window.app.found(), [Lang::Yaml]);
    window.key(KeyCode::Enter);
    assert_eq!(window.app.saved.lang, Lang::Yaml);
    assert_eq!(window.app.input.text(), "x");

    window.ctrl('e');
    window.type_("zz");
    assert!(window.draw().contains("No language matches"));
    window.key(KeyCode::Enter);
    window.key(KeyCode::Esc);
    assert_eq!((window.app.overlay, window.app.saved.lang), (None, Lang::Yaml));

    // XML is first for "svg", then SQL and Shell; JSON only contains an "s".
    window.ctrl('e');
    window.type_("s");
    window.key(KeyCode::Down);
    window.key(KeyCode::Down);
    window.key(KeyCode::Enter);
    assert_eq!(window.app.saved.lang, Lang::Shell);

    window.click(Target::PickLanguage);
    window.click(Target::Language(1));
    assert_eq!((window.app.overlay, window.app.saved.lang), (None, Lang::Json));
}

#[test]
fn feeds_the_result_back_in() {
    let mut window = Window::new();
    window.type_("a:   1");
    window.ctrl('2');
    assert_eq!(window.app.result.text, "YTogICAx");
    window.ctrl('i');
    assert_eq!((window.app.input.text(), window.app.result.text.as_str()), ("YTogICAx", "a:   1"));
    window.ctrl('m');
    assert!(!window.app.second());
    window.ctrl('l');
    assert_eq!(window.app.input.text(), "");
    window.ctrl('z');
    assert_eq!(window.app.input.text(), "YTogICAx");
    window.ctrl('z');
    assert_eq!(window.app.input.text(), "a:   1");
    window.press(Mod::CONTROL | Mod::SHIFT, KeyCode::Char('Z'));
    assert_eq!(window.app.input.text(), "YTogICAx");
}

#[test]
fn pastes_exactly_what_was_copied() {
    let mut window = Window::new();
    window.clipboard.copy("a\u{a0}b\r\nc");
    window.ctrl('v');
    assert_eq!(window.app.input.text(), "a\u{a0}b\nc");
    window.ctrl('l');
    window.app.handle(Event::Paste("a\u{a0}b\rc\td".into()));
    assert_eq!(window.app.input.text(), "a\u{a0}b\nc\td");
}

#[test]
fn the_picked_row_survives_typing() {
    let mut window = Window::new();
    window.ctrl('6');
    window.press(Mod::CONTROL, KeyCode::Down);
    window.type_("a");
    window.press(Mod::CONTROL, KeyCode::Down);
    window.press(Mod::CONTROL, KeyCode::Down);
    window.type_("x");
    window.press(Mod::CONTROL, KeyCode::Enter);
    assert_eq!(window.copied(), window.app.result.rows[2].value);
    assert_eq!(window.copied().len(), 64);
    window.click(Target::Row(1));
    assert_eq!(window.copied().len(), 40);
}

#[test]
fn makes_any_number_of_uuids() {
    let mut window = Window::new();
    window.press(Mod::CONTROL | Mod::SHIFT, KeyCode::BackTab);
    assert_eq!(window.app.tool(), Tool::Uuid);
    let first = window.app.result.clone();
    assert_eq!(first.rows.len(), 4);
    assert_eq!(first.rows[0].value.as_bytes()[14], b'4');
    window.app.language = Language::new("nl");
    window.draw();
    assert_eq!(window.app.result, first);
    window.ctrl('g');
    assert_ne!(window.app.result, first);
    window.ctrl('m');
    assert_eq!(window.app.result.rows[0].value.as_bytes()[14], b'7');

    // The amount has the keyboard, selected, so typing replaces it.
    assert_eq!(window.app.focus, Focus::Amount);
    window.type_("20");
    assert_eq!(window.app.result.rows.len(), 20);
    window.type_("x");
    window.key(KeyCode::Up);
    assert_eq!(window.app.amount_field.text(), "21");
    window.press(Mod::CONTROL | Mod::SHIFT, KeyCode::Enter);
    let copied = window.copied();
    let unique: std::collections::HashSet<_> = copied.split('\n').collect();
    assert_eq!(unique.len(), 21);

    window.ctrl('a');
    window.type_("1000");
    window.type_("0");
    assert_eq!(window.app.amount, 1000);
    window.key(KeyCode::Up);
    assert_eq!(window.app.amount, 1000);
    window.ctrl('a');
    window.type_("0");
    assert_eq!(window.app.amount, 1000);
    window.type_("7");
    assert_eq!(window.app.amount, 7);
    for _ in 0..10 {
        window.key(KeyCode::Down);
    }
    assert_eq!(window.app.amount, 1);
    window.press(Mod::CONTROL, KeyCode::Tab);
    assert_eq!(window.app.tool(), Tool::Format);
}

#[test]
fn a_row_out_of_view_is_brought_in() {
    let mut window = Window::sized(80, 14);
    window.ctrl('7');
    window.type_("50");
    for _ in 0..30 {
        window.press(Mod::CONTROL, KeyCode::Down);
    }
    let wanted = window.app.result.rows[30].value.clone();
    assert!(window.draw().contains(&wanted));
}

#[test]
fn escape_closes_only_the_panel() {
    let mut window = Window::new();
    window.key(KeyCode::F(1));
    assert!(window.draw().contains("Use the result as input"));
    window.key(KeyCode::Esc);
    assert_eq!((window.app.overlay, window.app.exit), (None, None));
    window.key(KeyCode::Esc);
    assert_eq!(window.app.exit, None);

    window.app.panel = true;
    window.press(Mod::CONTROL | Mod::SHIFT, KeyCode::Char('?'));
    assert_eq!(window.app.overlay, Some(Overlay::Help));
    window.key(KeyCode::Esc);
    assert_eq!(window.app.exit, None);
    window.key(KeyCode::Esc);
    assert_eq!(window.app.exit, Some(Exit::Close));
    window.ctrl('q');
    assert_eq!(window.app.exit, Some(Exit::Quit));
}

#[test]
fn takes_over_what_another_window_had() {
    let mut window = Window::new();
    let saved = Saved { tool: Tool::Url, ..Saved::default() };
    window.app.restore(saved, "a b");
    assert_eq!(window.app.result.text, "a%20b");
}

#[test]
fn alt_stands_in_where_ctrl_cannot() {
    let mut window = Window::new();
    window.press(Mod::ALT, KeyCode::Char('2'));
    assert_eq!(window.app.tool(), Tool::Base64);
}

#[test]
fn edits_like_any_text_field() {
    let mut window = Window::new();
    window.ctrl('2');
    window.type_("one two");
    window.press(Mod::CONTROL, KeyCode::Left);
    window.type_("and ");
    assert_eq!(window.app.input.text(), "one and two");
    window.press(Mod::SHIFT, KeyCode::Home);
    window.ctrl('x');
    assert_eq!((window.app.input.text(), window.copied().as_str()), ("two", "one and "));
    window.ctrl('z');
    assert_eq!(window.app.input.text(), "one and two");
    window.press(Mod::CONTROL, KeyCode::Backspace);
    window.key(KeyCode::Enter);
    window.type_("é👩‍👩‍👧");
    window.key(KeyCode::Backspace);
    window.key(KeyCode::Up);
    window.key(KeyCode::Delete);
    window.ctrl('a');
    window.ctrl('c');
    assert_eq!(window.copied(), window.app.input.text());
}

#[test]
fn the_mouse_selects_text() {
    let mut window = Window::new();
    window.ctrl('2');
    window.type_("hello world");
    let (area, _) =
        *window.app.targets.iter().find(|(_, target)| *target == Target::Pane(Focus::Input)).unwrap();
    window.mouse(MouseEventKind::Down(MouseButton::Left), area.x + 6, area.y);
    window.mouse(MouseEventKind::Drag(MouseButton::Left), area.x + 11, area.y);
    window.mouse(MouseEventKind::Up(MouseButton::Left), area.x + 11, area.y);
    assert_eq!(window.app.input.selected(), "world");

    // The result can be selected too, but not changed.
    window.click(Target::Pane(Focus::Output));
    window.click(Target::Pane(Focus::Output));
    window.type_("x");
    window.ctrl('x');
    window.ctrl('c');
    assert_eq!(window.copied(), "aGVsbG8gd29ybGQ");
    assert_eq!(window.app.result.text, "aGVsbG8gd29ybGQ=");
}

/// Whatever the size, nothing may panic.
#[test]
fn fits_any_size() {
    for (width, height) in [(1, 1), (5, 3), (20, 5), (24, 40), (40, 10), (60, 15), (200, 60)] {
        let mut window = Window::sized(width, height);
        for tool in '1'..='7' {
            window.ctrl(tool);
            window.app.paste("1700000000");
            window.draw();
            window.key(KeyCode::F(1));
            window.key(KeyCode::Esc);
            window.ctrl('e');
            window.key(KeyCode::Esc);
        }
    }
}

#[test]
fn a_long_message_is_never_cut_off() {
    let mut window = Window::sized(75, 22);
    window.app.language = Language::new("nl");
    window.app.paste("a: [1");
    window.settle();
    assert!(window.draw().contains("Geen geldige YAML op regel 1, kolom"), "{}", window.draw());
    window.ctrl('7');
    let screen = window.draw();
    assert!(screen.contains("Op tijd geordend"), "{screen}");
}
