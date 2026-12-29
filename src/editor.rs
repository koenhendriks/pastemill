//! A text area: wrapping, selection, undo, and the mouse. Read-only, it shows
//! a result that can still be selected and scrolled.

use ratatui::buffer::Buffer;
use ratatui::layout::{Position, Rect};
use ratatui::style::Style;
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

const TAB: usize = 4;

#[derive(Clone, Copy, PartialEq)]
pub enum Motion {
    Left,
    Right,
    WordLeft,
    WordRight,
    Up,
    Down,
    PageUp,
    PageDown,
    LineStart,
    LineEnd,
    Start,
    End,
}

struct Edit {
    at: usize,
    removed: String,
    inserted: String,
    cursor: usize,
    /// Typed, so the next character typed joins it in one step of undo.
    typed: bool,
}

/// A line on screen, as a range of the text without its newline.
#[derive(Clone, Copy)]
struct Line {
    start: usize,
    end: usize,
    /// Continues on the next line, so its end belongs to that one.
    wrapped: bool,
}

pub struct Editor {
    text: String,
    cursor: usize,
    anchor: usize,
    undo: Vec<Edit>,
    redo: Vec<Edit>,
    lines: Vec<Line>,
    width: usize,
    height: usize,
    scroll: usize,
    /// The column Up and Down aim for.
    goal: Option<usize>,
    reveal: bool,
}

impl Default for Editor {
    fn default() -> Self {
        let mut editor = Self {
            text: String::new(),
            cursor: 0,
            anchor: 0,
            undo: Vec::new(),
            redo: Vec::new(),
            lines: Vec::new(),
            width: usize::MAX,
            height: 1,
            scroll: 0,
            goal: None,
            reveal: true,
        };
        editor.wrap();
        editor
    }
}

fn cells(grapheme: &str, column: usize) -> usize {
    match grapheme {
        "\t" => TAB - column % TAB,
        // Control characters are drawn as one replacement cell.
        g if g.chars().all(char::is_control) => 1,
        g => g.width(),
    }
}

impl Editor {
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Shows another text, from the top and with nothing to undo.
    pub fn set(&mut self, text: &str) {
        if text != self.text {
            *self = Self { text: text.into(), width: self.width, height: self.height, ..Self::default() };
            self.wrap();
        }
    }

    pub fn selection(&self) -> std::ops::Range<usize> {
        self.cursor.min(self.anchor)..self.cursor.max(self.anchor)
    }

    pub fn selected(&self) -> &str {
        &self.text[self.selection()]
    }

    pub fn select_all(&mut self) {
        self.anchor = 0;
        self.cursor = self.text.len();
        self.goal = None;
    }

    /// Puts the text in place of the selection.
    pub fn insert(&mut self, text: &str) {
        let typed = text.graphemes(true).count() == 1 && text != "\n" && self.selection().is_empty();
        self.replace(self.selection(), text, typed);
    }

    /// All of it, as one step to undo.
    pub fn replace_all(&mut self, text: &str) {
        self.replace(0..self.text.len(), text, false);
    }

    fn replace(&mut self, range: std::ops::Range<usize>, text: &str, typed: bool) {
        if range.is_empty() && text.is_empty() {
            return;
        }
        let removed = self.text[range.clone()].to_string();
        self.text.replace_range(range.clone(), text);
        self.redo.clear();
        match self.undo.last_mut() {
            Some(last) if typed && last.typed && last.at + last.inserted.len() == range.start => {
                last.inserted.push_str(text);
            }
            _ => self.undo.push(Edit {
                at: range.start,
                removed,
                inserted: text.into(),
                cursor: self.cursor,
                typed,
            }),
        }
        self.place(range.start + text.len());
        self.wrap();
    }

    pub fn undo(&mut self) {
        let Some(edit) = self.undo.pop() else { return };
        self.text.replace_range(edit.at..edit.at + edit.inserted.len(), &edit.removed);
        self.place(edit.cursor);
        self.redo.push(edit);
        self.wrap();
    }

    pub fn redo(&mut self) {
        let Some(edit) = self.redo.pop() else { return };
        self.text.replace_range(edit.at..edit.at + edit.removed.len(), &edit.inserted);
        self.place(edit.at + edit.inserted.len());
        self.undo.push(edit);
        self.wrap();
    }

    /// Deletes the selection, or without one, up to where the motion leads.
    pub fn delete(&mut self, motion: Motion) {
        let mut range = self.selection();
        if range.is_empty() {
            let to = self.target(motion);
            range = self.cursor.min(to)..self.cursor.max(to);
        }
        self.replace(range, "", false);
    }

    pub fn move_to(&mut self, motion: Motion, extend: bool) {
        // An arrow without Shift leaves a selection at its near edge.
        let selection = self.selection();
        let to = match motion {
            Motion::Left if !extend && !selection.is_empty() => selection.start,
            Motion::Right if !extend && !selection.is_empty() => selection.end,
            _ => self.target(motion),
        };
        let vertical = matches!(motion, Motion::Up | Motion::Down | Motion::PageUp | Motion::PageDown);
        let goal = vertical.then(|| self.goal.unwrap_or_else(|| self.place_of(self.cursor).1));
        let anchor = self.anchor;
        self.place(to);
        self.goal = goal;
        if extend {
            self.anchor = anchor;
        }
    }

    fn place(&mut self, at: usize) {
        self.cursor = at;
        self.anchor = at;
        self.goal = None;
        self.reveal = true;
    }

    fn target(&self, motion: Motion) -> usize {
        let (row, column) = self.place_of(self.cursor);
        let column = self.goal.unwrap_or(column);
        let up = |by: usize| if by > row { 0 } else { self.offset_at(row - by, column) };
        let down = |by: usize| {
            if row + by >= self.lines.len() { self.text.len() } else { self.offset_at(row + by, column) }
        };
        match motion {
            Motion::Left => self.text[..self.cursor].grapheme_indices(true).next_back().map_or(0, |(at, _)| at),
            Motion::Right => {
                self.cursor + self.text[self.cursor..].graphemes(true).next().map_or(0, str::len)
            }
            Motion::WordLeft => self.text[..self.cursor]
                .split_word_bound_indices()
                .rfind(|(_, word)| !word.trim().is_empty())
                .map_or(0, |(at, _)| at),
            Motion::WordRight => self.text[self.cursor..]
                .split_word_bound_indices()
                .skip(1)
                .find(|(_, word)| !word.trim().is_empty())
                .map_or(self.text.len(), |(at, _)| self.cursor + at),
            Motion::Up => up(1),
            Motion::Down => down(1),
            Motion::PageUp => up(self.height.max(2) - 1),
            Motion::PageDown => down(self.height.max(2) - 1),
            Motion::LineStart => self.lines[row].start,
            Motion::LineEnd => self.offset_at(row, usize::MAX),
            Motion::Start => 0,
            Motion::End => self.text.len(),
        }
    }

    fn wrap(&mut self) {
        self.lines.clear();
        let mut start = 0;
        for line in self.text.split('\n') {
            let mut from = start;
            let mut column = 0;
            // After the last space on this line, where it would rather break.
            let mut gap = None;
            for (at, grapheme) in line.grapheme_indices(true) {
                let at = start + at;
                let mut wide = cells(grapheme, column);
                if column + wide > self.width && at > from {
                    let to = gap.take().unwrap_or(at);
                    self.lines.push(Line { start: from, end: to, wrapped: true });
                    from = to;
                    column = 0;
                    for grapheme in self.text[to..at].graphemes(true) {
                        column += cells(grapheme, column);
                    }
                    wide = cells(grapheme, column);
                }
                column += wide;
                if grapheme == " " || grapheme == "\t" {
                    gap = Some(at + grapheme.len());
                }
            }
            let end = start + line.len();
            self.lines.push(Line { start: from, end, wrapped: false });
            start = end + 1;
        }
    }

    /// The line and column on screen of a place in the text.
    fn place_of(&self, at: usize) -> (usize, usize) {
        let row = self.lines.partition_point(|line| line.start <= at).saturating_sub(1);
        let mut column = 0;
        for grapheme in self.text[self.lines[row].start..at].graphemes(true) {
            column += cells(grapheme, column);
        }
        (row, column)
    }

    fn offset_at(&self, row: usize, wanted: usize) -> usize {
        let line = self.lines[row.min(self.lines.len() - 1)];
        let mut column = 0;
        let mut last = line.start;
        for (at, grapheme) in self.text[line.start..line.end].grapheme_indices(true) {
            last = line.start + at;
            column += cells(grapheme, column);
            if column > wanted {
                return last;
            }
        }
        if line.wrapped { last } else { line.end }
    }

    /// Puts the cursor at a cell of the area it was last drawn in.
    pub fn click(&mut self, column: usize, row: usize, extend: bool) {
        let anchor = self.anchor;
        self.place(self.offset_at(self.scroll + row, column));
        if extend {
            self.anchor = anchor;
        }
    }

    pub fn select_word(&mut self) {
        let found = self
            .text
            .split_word_bound_indices()
            .map(|(at, word)| at..at + word.len())
            .find(|word| word.contains(&self.cursor));
        if let Some(word) = found {
            self.anchor = word.start;
            self.cursor = word.end;
        }
    }

    pub fn scroll_by(&mut self, lines: isize) {
        self.scroll = self.scroll.saturating_add_signed(lines).min(self.lines.len().saturating_sub(self.height));
    }

    /// Lines in all, and the first one shown.
    pub fn extent(&self) -> (usize, usize) {
        (self.lines.len(), self.scroll)
    }

    /// Draws the text, and says where the cursor is when it is in view.
    pub fn render(&mut self, area: Rect, buffer: &mut Buffer, style: Style, picked: Style) -> Option<Position> {
        let area = area.intersection(buffer.area);
        if area.is_empty() {
            return None;
        }
        // One cell is left for the cursor past the end of a full line.
        let width = usize::from(area.width).saturating_sub(1).max(1);
        if width != self.width {
            self.width = width;
            self.wrap();
            self.reveal = true;
        }
        self.height = area.height.into();
        let (row, column) = self.place_of(self.cursor);
        if std::mem::take(&mut self.reveal) {
            self.scroll = self.scroll.min(row).max((row + 1).saturating_sub(self.height));
        }
        self.scroll_by(0);

        let selection = self.selection();
        for (y, line) in self.lines.iter().skip(self.scroll).take(self.height).enumerate() {
            let y = area.y + y as u16;
            let mut column = 0;
            for (at, grapheme) in self.text[line.start..line.end].grapheme_indices(true) {
                let wide = cells(grapheme, column);
                if column + wide > area.width.into() {
                    break;
                }
                let style = if selection.contains(&(line.start + at)) { picked } else { style };
                let x = area.x + column as u16;
                match grapheme {
                    "\t" => {
                        buffer.set_string(x, y, " ".repeat(wide), style);
                    }
                    g if g.chars().all(char::is_control) => {
                        buffer.set_string(x, y, "\u{fffd}", style);
                    }
                    g => {
                        buffer.set_string(x, y, g, style);
                    }
                }
                column += wide;
            }
            // A selected newline shows as one cell, or an empty line would
            // look left out.
            if !line.wrapped && selection.contains(&line.end) && column < area.width.into() {
                buffer.set_string(area.x + column as u16, y, " ", picked);
            }
        }
        (self.scroll..self.scroll + self.height)
            .contains(&row)
            .then(|| Position::new(area.x + (column as u16).min(area.width - 1), area.y + (row - self.scroll) as u16))
    }
}
