//! What a Pastemill window holds, and what keys, clicks, and pastes do to it.
//! Drawing it is view.rs; the terminal it runs in is terminal.rs.

use std::time::{Duration, Instant};

use crossterm::event::{Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::{Position, Rect};
use serde::{Deserialize, Serialize};

use crate::clipboard::Clipboard;
use crate::convert::{self, DEFAULT_AMOUNT, MAX_AMOUNT, Outcome, Output, Request, Tool};
use crate::editor::{Editor, Motion};
use crate::format::Lang;
use crate::i18n::{Language, Msg};
use crate::theme::Theme;

/// Below this a conversion takes less than a frame, and a worker would only
/// make the result flicker.
const INLINE_LIMIT: usize = 64 * 1024;
const COPIED_FOR: Duration = Duration::from_millis(1800);
const DOUBLE_CLICK: Duration = Duration::from_millis(400);

/// What outlives a closed window, as long as the tray does. Never the text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Saved {
    pub tool: Tool,
    pub second: [bool; Tool::ALL.len()],
    pub lang: Lang,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Exit {
    Close,
    /// The tray icon goes too.
    Quit,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Focus {
    Input,
    Output,
    Amount,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Overlay {
    Help,
    Picker,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Copy {
    Row(usize),
    All,
}

/// What a click on a part of the window does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Target {
    Tool(Tool),
    Mode(bool),
    PickLanguage,
    Language(usize),
    New,
    Use,
    Copy,
    CopyAll,
    Row(usize),
    Pane(Focus),
    /// Inside an open list or the help, where there is nothing to click.
    Overlay,
}

pub struct App {
    pub theme: Theme,
    pub language: Language,
    /// The panel under the tray, rather than an ordinary window.
    pub panel: bool,
    pub saved: Saved,
    pub input: Editor,
    pub output: Editor,
    pub amount: usize,
    pub amount_field: Editor,
    pub result: Output,
    pub error: Option<Msg>,
    pub row: usize,
    /// The first row shown, and whether to bring the picked one into view.
    pub row_scroll: usize,
    pub reveal_row: bool,
    pub focus: Focus,
    pub overlay: Option<Overlay>,
    pub search: Editor,
    pub picked: usize,
    pub exit: Option<Exit>,
    /// Filled while drawing, the topmost last.
    pub targets: Vec<(Rect, Target)>,
    pub pointer: Option<Position>,
    clipboard: Box<dyn Clipboard>,
    submit: Box<dyn Fn(u64, Request)>,
    generation: u64,
    busy: bool,
    copy_when_done: Option<Copy>,
    copied_until: Option<Instant>,
    dragging: Option<Focus>,
    last_click: Option<(Instant, Position)>,
}

impl App {
    /// `submit` converts on another thread, and hands the outcome to `done`
    /// with the same number.
    pub fn new(clipboard: Box<dyn Clipboard>, submit: Box<dyn Fn(u64, Request)>) -> Self {
        let mut app = Self {
            theme: Theme::default(),
            language: Language::default(),
            panel: false,
            saved: Saved::default(),
            input: Editor::default(),
            output: Editor::default(),
            amount: DEFAULT_AMOUNT,
            amount_field: Editor::default(),
            result: Output::default(),
            error: None,
            row: 0,
            row_scroll: 0,
            reveal_row: true,
            focus: Focus::Input,
            overlay: None,
            search: Editor::default(),
            picked: 0,
            exit: None,
            targets: Vec::new(),
            pointer: None,
            clipboard,
            submit,
            generation: 0,
            busy: false,
            copy_when_done: None,
            copied_until: None,
            dragging: None,
            last_click: None,
        };
        app.focus_tool();
        app
    }

    pub fn restore(&mut self, saved: Saved, text: &str) {
        self.saved = saved;
        self.input.replace_all(text);
        self.focus_tool();
        self.convert();
    }

    pub fn tool(&self) -> Tool {
        self.saved.tool
    }

    pub fn second(&self) -> bool {
        self.saved.second[self.tool() as usize]
    }

    pub fn generates(&self) -> bool {
        self.tool() == Tool::Uuid
    }

    pub fn has_result(&self) -> bool {
        !self.result.text.is_empty() || !self.result.rows.is_empty()
    }

    pub fn copied(&self) -> bool {
        self.copied_until.is_some_and(|until| Instant::now() < until)
    }

    /// When the window changes by itself.
    pub fn deadline(&self) -> Option<Instant> {
        self.copied_until.filter(|_| self.copied())
    }

    /// The languages the search finds: those that start with it come before
    /// those that only contain it.
    pub fn found(&self) -> Vec<Lang> {
        let wanted = self.search.text().trim().to_lowercase();
        let names = |lang: Lang| {
            let name = self.language.tr(lang.name()).to_lowercase();
            std::iter::once(name).chain(lang.also().iter().map(|also| also.to_string()))
        };
        let (mut first, rest): (Vec<_>, Vec<_>) =
            Lang::CHOICES.into_iter().partition(|lang| names(*lang).any(|name| name.starts_with(&wanted)));
        first.extend(rest.into_iter().filter(|lang| names(*lang).any(|name| name.contains(&wanted))));
        first
    }

    // What the window can do.

    pub fn set_tool(&mut self, tool: Tool) {
        self.overlay = None;
        if tool != self.tool() {
            self.saved.tool = tool;
            self.row = 0;
            self.reveal_row = true;
            self.show(Ok(Output::default()));
            self.convert();
        }
        self.focus_tool();
    }

    pub fn set_mode(&mut self, second: bool) {
        if !self.tool().modes().is_empty() && second != self.second() {
            self.saved.second[self.tool() as usize] = second;
            self.convert();
        }
    }

    fn set_language(&mut self, lang: Lang) {
        if lang != self.saved.lang {
            self.saved.lang = lang;
            self.convert();
        }
    }

    fn set_amount(&mut self, amount: usize) {
        let amount = amount.clamp(1, MAX_AMOUNT);
        if self.amount_field.text().parse() != Ok(amount) {
            self.amount_field.set(&amount.to_string());
            self.amount_field.move_to(Motion::End, false);
        }
        if amount != self.amount {
            self.amount = amount;
            self.convert();
        }
    }

    fn focus_tool(&mut self) {
        if self.generates() {
            self.focus = Focus::Amount;
            // Selected, so typing a number replaces it.
            self.amount_field.set(&self.amount.to_string());
            self.amount_field.select_all();
        } else {
            self.focus = Focus::Input;
        }
    }

    fn replace_input(&mut self, text: &str) {
        self.input.replace_all(text);
        self.focus = Focus::Input;
        self.convert();
    }

    fn use_result(&mut self) {
        if self.busy || self.generates() {
            return;
        }
        let text = self.text_of(Copy::Row(self.row));
        if text.is_empty() {
            return;
        }
        if matches!(self.tool(), Tool::Base64 | Tool::Url) {
            let tool = self.tool() as usize;
            self.saved.second[tool] = !self.saved.second[tool];
        }
        self.replace_input(&text);
    }

    fn text_of(&self, what: Copy) -> String {
        match what {
            Copy::Row(_) if self.result.rows.is_empty() => self.result.text.clone(),
            Copy::Row(row) => self.result.rows.get(row).map(|row| row.value.clone()).unwrap_or_default(),
            Copy::All => self.result.rows.iter().map(|row| row.value.as_str()).collect::<Vec<_>>().join("\n"),
        }
    }

    /// Copies now, or as soon as the conversion under way is done.
    pub fn copy(&mut self, what: Copy) {
        if self.busy {
            self.copy_when_done = Some(what);
            return;
        }
        let text = self.text_of(what);
        if !text.is_empty() {
            self.clipboard.copy(&text);
            self.copied_until = Some(Instant::now() + COPIED_FOR);
        }
    }

    fn pick_row(&mut self, row: usize) {
        self.row = row.min(self.result.rows.len().saturating_sub(1));
        self.reveal_row = true;
    }

    fn open_picker(&mut self) {
        self.overlay = if self.overlay == Some(Overlay::Picker) { None } else { Some(Overlay::Picker) };
        self.search.set("");
        self.picked = Lang::CHOICES.iter().position(|lang| *lang == self.saved.lang).unwrap_or(0);
    }

    fn choose(&mut self, index: usize) {
        if let Some(lang) = self.found().get(index) {
            self.set_language(*lang);
            self.overlay = None;
        }
    }

    fn convert(&mut self) {
        self.generation += 1;
        self.copy_when_done = None;
        let request = Request {
            tool: self.tool(),
            second: self.second(),
            lang: self.saved.lang,
            input: self.input.text().to_string(),
            amount: self.amount,
        };
        let quick = self.generates()
            || request.input.is_empty()
            || (request.tool != Tool::Format && request.input.len() <= INLINE_LIMIT);
        // Meanwhile the previous result stays up, so typing doesn't flicker.
        self.busy = !quick;
        if quick {
            self.show(convert::run(&request));
        } else {
            (self.submit)(self.generation, request);
        }
    }

    pub fn done(&mut self, generation: u64, outcome: Outcome) {
        if generation != self.generation {
            return;
        }
        self.busy = false;
        self.show(outcome);
        if let Some(what) = self.copy_when_done.take() {
            self.copy(what);
        }
    }

    fn show(&mut self, outcome: Outcome) {
        (self.result, self.error) = match outcome {
            Ok(output) => (output, None),
            Err(error) => (Output::default(), Some(error)),
        };
        self.output.set(&self.result.text);
        self.copied_until = None;
        // Kept while typing, so the picked hash stays picked.
        if !self.result.rows.is_empty() {
            self.row = self.row.min(self.result.rows.len() - 1);
        }
    }

    // What comes from the terminal.

    pub fn handle(&mut self, event: Event) {
        match event {
            Event::Key(key) if key.kind != KeyEventKind::Release => self.key(key),
            Event::Mouse(mouse) => self.mouse(mouse),
            Event::Paste(text) => self.paste(&text),
            _ => {}
        }
    }

    fn editor(&mut self) -> &mut Editor {
        match (self.overlay, self.focus) {
            (Some(Overlay::Picker), _) => &mut self.search,
            (_, Focus::Input) => &mut self.input,
            (_, Focus::Output) => &mut self.output,
            (_, Focus::Amount) => &mut self.amount_field,
        }
    }

    /// Changes the text that has the keyboard, and does what follows from it.
    fn edit(&mut self, change: impl FnOnce(&mut Editor)) {
        if self.overlay == Some(Overlay::Help) {
            return;
        }
        if self.overlay == Some(Overlay::Picker) {
            let before = self.search.text().to_string();
            change(&mut self.search);
            if self.search.text() != before {
                self.picked = 0;
            }
            return;
        }
        match self.focus {
            Focus::Output => {}
            Focus::Input => {
                change(&mut self.input);
                self.convert();
            }
            Focus::Amount => {
                let before = self.amount_field.text().to_string();
                change(&mut self.amount_field);
                let text = self.amount_field.text();
                let digits = text.bytes().all(|b| b.is_ascii_digit());
                match text.parse::<usize>() {
                    Ok(amount) if digits && amount > 0 && amount <= MAX_AMOUNT && text.len() <= 4 => {
                        self.set_amount(amount);
                    }
                    // On the way to a number, which the field may be.
                    _ if text.is_empty() || (digits && text.bytes().all(|b| b == b'0') && text.len() < 4) => {}
                    _ => {
                        self.amount_field.set(&before);
                        self.amount_field.move_to(Motion::End, false);
                    }
                }
            }
        }
    }

    pub fn paste(&mut self, text: &str) {
        // Terminals send a pasted newline as a carriage return.
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        if self.overlay == Some(Overlay::Picker) || self.focus == Focus::Amount {
            let line = text.trim().replace('\n', " ");
            self.edit(|editor| editor.insert(&line));
            return;
        }
        if self.focus == Focus::Output {
            self.focus = Focus::Input;
        }
        self.edit(|editor| editor.insert(&text));
    }

    fn key(&mut self, key: KeyEvent) {
        let shift = key.modifiers.contains(KeyModifiers::SHIFT);
        // Alt stands in for Ctrl: a terminal may keep Ctrl+Enter or Ctrl+Tab for
        // itself, and an old one can't tell Ctrl+Enter from Enter.
        if key.modifiers.intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) {
            self.ctrl_key(key.code, shift);
            return;
        }
        if key.modifiers.intersects(KeyModifiers::SUPER | KeyModifiers::META | KeyModifiers::HYPER) {
            return;
        }

        let picking = self.overlay == Some(Overlay::Picker);
        match key.code {
            KeyCode::F(1) => self.toggle_help(),
            KeyCode::Esc if self.overlay.is_some() => self.overlay = None,
            KeyCode::Esc if self.panel => self.exit = Some(Exit::Close),
            KeyCode::Enter if picking => self.choose(self.picked),
            KeyCode::Up if picking => self.picked = self.picked.saturating_sub(1),
            KeyCode::Down if picking => {
                self.picked = (self.picked + 1).min(self.found().len().saturating_sub(1));
            }
            KeyCode::Up if self.focus == Focus::Amount => self.set_amount(self.amount + 1),
            KeyCode::Down if self.focus == Focus::Amount => self.set_amount(self.amount - 1),
            KeyCode::Char(c) => self.edit(|editor| editor.insert(c.encode_utf8(&mut [0; 4]))),
            KeyCode::Enter if self.focus == Focus::Input => self.edit(|editor| editor.insert("\n")),
            KeyCode::Tab if self.focus == Focus::Input && !picking => self.edit(|editor| editor.insert("\t")),
            KeyCode::Backspace => self.edit(|editor| editor.delete(Motion::Left)),
            KeyCode::Delete if shift => self.cut(),
            KeyCode::Delete => self.edit(|editor| editor.delete(Motion::Right)),
            KeyCode::Insert if shift => self.paste_clipboard(),
            KeyCode::Left => self.editor().move_to(Motion::Left, shift),
            KeyCode::Right => self.editor().move_to(Motion::Right, shift),
            KeyCode::Up => self.editor().move_to(Motion::Up, shift),
            KeyCode::Down => self.editor().move_to(Motion::Down, shift),
            KeyCode::Home => self.editor().move_to(Motion::LineStart, shift),
            KeyCode::End => self.editor().move_to(Motion::LineEnd, shift),
            KeyCode::PageUp => self.editor().move_to(Motion::PageUp, shift),
            KeyCode::PageDown => self.editor().move_to(Motion::PageDown, shift),
            _ => {}
        }
    }

    fn ctrl_key(&mut self, code: KeyCode, shift: bool) {
        let tools = Tool::ALL.len();
        let index = self.tool() as usize;
        match code {
            KeyCode::Tab if !shift => self.set_tool(Tool::ALL[(index + 1) % tools]),
            KeyCode::Tab | KeyCode::BackTab => self.set_tool(Tool::ALL[(index + tools - 1) % tools]),
            KeyCode::Enter if !shift => self.copy(Copy::Row(self.row)),
            KeyCode::Enter if self.generates() => self.copy(Copy::All),
            KeyCode::Up => self.pick_row(self.row.saturating_sub(1)),
            KeyCode::Down => self.pick_row(self.row + 1),
            KeyCode::Left => self.editor().move_to(Motion::WordLeft, shift),
            KeyCode::Right => self.editor().move_to(Motion::WordRight, shift),
            KeyCode::Home => self.editor().move_to(Motion::Start, shift),
            KeyCode::End => self.editor().move_to(Motion::End, shift),
            KeyCode::Backspace => self.edit(|editor| editor.delete(Motion::WordLeft)),
            KeyCode::Delete => self.edit(|editor| editor.delete(Motion::WordRight)),
            KeyCode::Insert => self.copy_selection(),
            KeyCode::Char(c) => match (c.to_ascii_lowercase(), shift || c.is_ascii_uppercase()) {
                ('1'..='7', _) => self.set_tool(Tool::ALL[c as usize - '1' as usize]),
                ('?', _) | ('/', true) => self.toggle_help(),
                ('z', true) | ('y', false) => self.edit(Editor::redo),
                ('z', false) => self.edit(Editor::undo),
                ('a', false) => self.editor().select_all(),
                ('c', _) => self.copy_selection(),
                ('x', false) => self.cut(),
                ('v', _) => self.paste_clipboard(),
                ('m', false) => self.set_mode(!self.second()),
                ('e', false) if self.tool() == Tool::Format => self.open_picker(),
                ('i', false) => self.use_result(),
                ('g', false) if self.generates() => self.convert(),
                ('l', false) if !self.generates() => self.replace_input(""),
                ('w', false) => self.exit = Some(Exit::Close),
                ('q', false) => self.exit = Some(Exit::Quit),
                _ => {}
            },
            _ => {}
        }
    }

    fn toggle_help(&mut self) {
        self.overlay = if self.overlay == Some(Overlay::Help) { None } else { Some(Overlay::Help) };
    }

    fn copy_selection(&mut self) {
        let text = self.editor().selected().to_string();
        if !text.is_empty() {
            self.clipboard.copy(&text);
        }
    }

    fn cut(&mut self) {
        if self.focus == Focus::Output && self.overlay.is_none() {
            return;
        }
        if !self.editor().selected().is_empty() {
            self.copy_selection();
            self.edit(|editor| editor.delete(Motion::Left));
        }
    }

    fn paste_clipboard(&mut self) {
        if let Some(text) = self.clipboard.paste() {
            self.paste(&text);
        }
    }

    pub fn target_at(&self, at: Position) -> Option<(Rect, Target)> {
        self.targets.iter().rev().find(|(area, _)| area.contains(at)).copied()
    }

    fn mouse(&mut self, mouse: MouseEvent) {
        let at = Position::new(mouse.column, mouse.row);
        self.pointer = Some(at);
        match mouse.kind {
            MouseEventKind::Down(MouseButton::Left) => self.click(at, mouse.modifiers.contains(KeyModifiers::SHIFT)),
            MouseEventKind::Drag(MouseButton::Left) => {
                if let Some(pane) = self.dragging {
                    self.point(pane, at, true);
                }
            }
            MouseEventKind::Up(MouseButton::Left) => self.dragging = None,
            MouseEventKind::ScrollUp => self.scroll(at, -3),
            MouseEventKind::ScrollDown => self.scroll(at, 3),
            MouseEventKind::Moved => {
                if let Some((_, Target::Language(index))) = self.target_at(at) {
                    self.picked = index;
                }
            }
            _ => {}
        }
    }

    fn click(&mut self, at: Position, shift: bool) {
        let target = self.target_at(at).map(|(_, target)| target);
        let double = self.last_click.is_some_and(|(when, place)| place == at && when.elapsed() < DOUBLE_CLICK);
        self.last_click = Some((Instant::now(), at));
        // A click outside an open list or the help only closes it, but the
        // picker's own button is left to close the picker itself.
        let inside = matches!(target, Some(Target::Overlay | Target::Language(_)));
        if self.overlay.is_some() && !inside && target != Some(Target::PickLanguage) {
            self.overlay = None;
            return;
        }
        match target {
            Some(Target::Tool(tool)) => self.set_tool(tool),
            Some(Target::Mode(second)) => self.set_mode(second),
            Some(Target::PickLanguage) => self.open_picker(),
            Some(Target::Language(index)) => self.choose(index),
            Some(Target::New) => self.convert(),
            Some(Target::Use) => self.use_result(),
            Some(Target::Copy) => self.copy(Copy::Row(self.row)),
            Some(Target::CopyAll) => self.copy(Copy::All),
            Some(Target::Row(row)) => {
                self.pick_row(row);
                self.copy(Copy::Row(row));
            }
            Some(Target::Pane(pane)) => {
                self.focus = pane;
                self.dragging = Some(pane);
                self.point(pane, at, shift);
                if double {
                    self.editor().select_word();
                    self.dragging = None;
                }
            }
            Some(Target::Overlay) | None => {}
        }
    }

    fn point(&mut self, pane: Focus, at: Position, extend: bool) {
        let Some((area, _)) = self.targets.iter().find(|(_, target)| *target == Target::Pane(pane)) else { return };
        let area = *area;
        let editor = match pane {
            Focus::Input => &mut self.input,
            Focus::Output => &mut self.output,
            Focus::Amount => &mut self.amount_field,
        };
        // Dragging past an edge scrolls that way.
        if at.y < area.y {
            editor.scroll_by(-1);
        } else if at.y >= area.bottom() {
            editor.scroll_by(1);
        }
        let row = at.y.clamp(area.y, area.bottom().saturating_sub(1)) - area.y;
        editor.click(at.x.saturating_sub(area.x).into(), row.into(), extend);
    }

    fn scroll(&mut self, at: Position, lines: isize) {
        match self.target_at(at).map(|(_, target)| target) {
            Some(Target::Pane(Focus::Input)) => self.input.scroll_by(lines),
            Some(Target::Pane(Focus::Output)) => self.output.scroll_by(lines),
            Some(Target::Row(_)) => {
                self.row_scroll = self.row_scroll.saturating_add_signed(lines.signum());
                self.reveal_row = false;
            }
            Some(Target::Language(_)) => {
                let last = self.found().len().saturating_sub(1);
                self.picked = self.picked.saturating_add_signed(lines.signum()).min(last);
            }
            _ => {}
        }
    }
}
