//! Draws a Pastemill window.

use ratatui::Frame;
use ratatui::layout::{Alignment, Constraint, Layout, Margin, Position, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Clear, Paragraph, Scrollbar, ScrollbarOrientation, ScrollbarState, Wrap};
use unicode_width::UnicodeWidthStr;

use crate::app::{App, Focus, Overlay, Target};
use crate::convert::Tool;
use crate::i18n::key;

const HELP: &[(&str, &str)] = &[
    ("Ctrl+1 … 7", key("Pick a tool")),
    ("Ctrl+Tab", key("Next tool")),
    ("Ctrl+M", key("Switch between the tool's modes")),
    ("Ctrl+E", key("Pick the language to format")),
    ("Ctrl+Enter", key("Copy the result")),
    ("Ctrl+Shift+Enter", key("Copy all UUIDs")),
    ("Ctrl+↑ / ↓", key("Pick which row to copy")),
    ("Ctrl+I", key("Use the result as input")),
    ("Ctrl+G", key("Make new UUIDs")),
    ("Ctrl+L", key("Clear the input")),
    ("F1", key("Show or hide the shortcuts")),
    ("Ctrl+W", key("Close the window")),
    ("Ctrl+Q", key("Quit")),
];

fn width(text: &str) -> u16 {
    text.width() as u16
}

pub fn draw(app: &mut App, frame: &mut Frame) {
    let theme = app.theme;
    let area = frame.area();
    app.targets.clear();
    frame.render_widget(Block::new().style(Style::new().fg(theme.foreground).bg(theme.background)), area);

    let [side, _, main] =
        Layout::horizontal([Constraint::Length(20), Constraint::Length(2), Constraint::Fill(1)]).areas(area.inner(Margin::new(1, 0)));
    draw_tools(app, frame, side);

    let main = main.inner(Margin::new(0, 1));
    let (status, buttons) = (status(app), footer_buttons(app));
    let beside = main.width.saturating_sub(buttons.iter().map(|(label, ..)| width(label) + 3).sum());
    // One that doesn't fit beside the buttons gets lines of its own.
    let above = if width(&status.0) > beside { wrapped(&status.0, main.width) } else { Vec::new() };
    let [header, _, body, message, _, footer] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Fill(1),
        Constraint::Length(above.len() as u16),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .areas(main);

    let button = draw_header(app, frame, header);
    let result = if app.generates() {
        body
    } else {
        let [input, result] = Layout::vertical([Constraint::Fill(1), Constraint::Fill(1)]).areas(body);
        draw_pane(app, frame, input, Focus::Input);
        result
    };
    if app.result.rows.is_empty() {
        draw_pane(app, frame, result, Focus::Output);
    } else {
        draw_rows(app, frame, result);
    }
    let (place, lines) = if above.is_empty() { (footer, vec![status.0]) } else { (message, above) };
    let lines: Vec<Line> = lines.into_iter().map(Line::raw).collect();
    frame.render_widget(Paragraph::new(lines).style(Style::new().fg(status.1)), place);
    draw_footer(app, frame, footer, buttons);

    match app.overlay {
        Some(Overlay::Picker) => draw_picker(app, frame, button),
        Some(Overlay::Help) => draw_help(app, frame),
        None => {}
    }
}

fn hovered(app: &App, area: Rect) -> bool {
    app.overlay.is_none() && app.pointer.is_some_and(|at| area.contains(at))
}

fn draw_tools(app: &mut App, frame: &mut Frame, area: Rect) {
    let theme = app.theme;
    // Every other line, when there is room for it.
    let step = if usize::from(area.height) > Tool::ALL.len() * 2 { 2 } else { 1 };
    for (index, tool) in Tool::ALL.into_iter().enumerate() {
        let line = Rect::new(area.x, area.y + 1 + index as u16 * step, area.width, 1).intersection(area);
        if line.is_empty() {
            break;
        }
        let current = tool == app.tool();
        let style = if current {
            Style::new().fg(theme.on_accent).bg(theme.accent)
        } else if hovered(app, line) {
            Style::new().fg(theme.foreground).bg(theme.line)
        } else {
            Style::new().fg(theme.foreground)
        };
        frame.render_widget(Paragraph::new(format!(" {}", app.language.tr(tool.name()))).style(style), line);
        let number = Span::styled(format!("{} ", index + 1), if current { style } else { style.fg(theme.quiet) });
        let [_, end] = Layout::horizontal([Constraint::Fill(1), Constraint::Length(2)]).areas(line);
        frame.render_widget(number, end);
        app.targets.push((line, Target::Tool(tool)));
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Look {
    Plain,
    Strong,
    Off,
}

/// Draws a button with its left edge at `x`, and returns its area.
fn button(app: &mut App, frame: &mut Frame, at: Position, label: &str, look: Look, target: Target) -> Rect {
    let theme = app.theme;
    let area = Rect::new(at.x, at.y, width(label) + 2, 1).intersection(frame.area());
    let style = match look {
        Look::Strong => Style::new().fg(theme.on_accent).bg(theme.accent),
        Look::Off => Style::new().fg(theme.quiet).bg(theme.line).add_modifier(Modifier::DIM),
        Look::Plain if hovered(app, area) => Style::new().fg(theme.background).bg(theme.foreground),
        Look::Plain => Style::new().fg(theme.foreground).bg(theme.line),
    };
    frame.render_widget(Paragraph::new(format!(" {label} ")).style(style), area);
    if look != Look::Off {
        app.targets.push((area, target));
    }
    area
}

/// Returns the language button, for the list that hangs from it.
fn draw_header(app: &mut App, frame: &mut Frame, area: Rect) -> Rect {
    let theme = app.theme;
    let mut x = area.x;
    let modes = app.tool().modes();
    for (index, mode) in modes.iter().enumerate() {
        let label = app.language.tr(mode).to_string();
        let second = index == 1;
        let look = if second == app.second() { Look::Strong } else { Look::Plain };
        x = button(app, frame, Position::new(x, area.y), &label, look, Target::Mode(second)).right() + 1;
    }
    if modes.is_empty() {
        let name = app.language.tr(app.tool().name()).to_string();
        frame.render_widget(Span::styled(name, Style::new().add_modifier(Modifier::BOLD)), area);
    }

    if app.tool() == Tool::Format {
        let label = format!("{} ▾", app.language.tr(app.saved.lang.name()));
        let at = Position::new(area.right().saturating_sub(width(&label) + 2).max(x), area.y);
        return button(app, frame, at, &label, Look::Plain, Target::PickLanguage);
    }
    if app.generates() {
        let new = app.language.tr(key("New")).to_string();
        let at = Position::new(area.right().saturating_sub(width(&new) + 2).max(x), area.y);
        button(app, frame, at, &new, Look::Plain, Target::New);

        let field = Rect::new(at.x.saturating_sub(8), area.y, 7, 1).intersection(area);
        let focused = app.focus == Focus::Amount && app.overlay.is_none();
        let style = Style::new().fg(theme.foreground).bg(theme.raised);
        let style = if focused { style.add_modifier(Modifier::UNDERLINED).underline_color(theme.accent) } else { style };
        frame.render_widget(Block::new().style(style), field);
        let inner = field.inner(Margin::new(1, 0));
        let picked = if focused { Style::new().fg(theme.on_accent).bg(theme.accent) } else { style };
        let cursor = app.amount_field.render(inner, frame.buffer_mut(), style, picked);
        app.targets.push((inner, Target::Pane(Focus::Amount)));
        if let Some(cursor) = cursor.filter(|_| focused) {
            frame.set_cursor_position(cursor);
        }

        let label = app.language.tr(key("Amount"));
        if x + width(label) < field.x {
            let place = Rect::new(field.x - width(label) - 1, area.y, width(label), 1);
            frame.render_widget(Span::styled(label, Style::new().fg(theme.quiet)), place);
        }
    }
    Rect::default()
}

fn draw_pane(app: &mut App, frame: &mut Frame, area: Rect, pane: Focus) {
    let theme = app.theme;
    let focused = app.focus == pane && app.overlay.is_none();
    let style = Style::new().fg(theme.foreground).bg(theme.raised);
    let border = Style::new().fg(if focused { theme.accent } else { theme.line }).bg(theme.background);
    let block = Block::bordered().border_style(border).style(style);
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let text = inner.inner(Margin::new(1, 0));

    let picked = Style::new().fg(theme.on_accent).bg(theme.accent);
    let editor = if pane == Focus::Input { &mut app.input } else { &mut app.output };
    let cursor = editor.render(text, frame.buffer_mut(), style, picked);
    let (lines, first) = editor.extent();
    draw_scrollbar(app, frame, area, lines, first);
    app.targets.push((text, Target::Pane(pane)));

    if pane == Focus::Input {
        if app.input.text().is_empty() {
            let hint = app.language.tr(app.tool().hint());
            frame.render_widget(Paragraph::new(hint).style(style.fg(theme.quiet)).wrap(Wrap { trim: true }), text);
        }
        if let Some(cursor) = cursor.filter(|_| focused) {
            frame.set_cursor_position(cursor);
        }
    }
}

fn draw_scrollbar(app: &App, frame: &mut Frame, area: Rect, length: usize, first: usize) {
    let shown = usize::from(area.height.saturating_sub(2));
    if length > shown && shown > 0 {
        let mut state = ScrollbarState::new(length - shown + 1).position(first).viewport_content_length(shown);
        let bar = Scrollbar::new(ScrollbarOrientation::VerticalRight)
            .begin_symbol(None)
            .end_symbol(None)
            .track_symbol(Some("│"))
            .track_style(Style::new().fg(app.theme.line).bg(app.theme.background))
            .thumb_symbol("┃")
            .thumb_style(Style::new().fg(app.theme.quiet).bg(app.theme.background));
        frame.render_stateful_widget(bar, area.inner(Margin::new(0, 1)), &mut state);
    }
}

fn draw_rows(app: &mut App, frame: &mut Frame, area: Rect) {
    let theme = app.theme;
    let block = Block::bordered()
        .border_style(Style::new().fg(theme.line).bg(theme.background))
        .style(Style::new().fg(theme.foreground).bg(theme.raised));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    if inner.is_empty() {
        return;
    }

    // Values are hex and dates, one cell a character, and wrap anywhere.
    let across = usize::from(inner.width.saturating_sub(2)).max(1);
    let labelled = app.result.rows.iter().any(|row| !row.label.is_empty());
    let height = |row: usize| app.result.rows[row].value.len().div_ceil(across) + usize::from(labelled);
    let count = app.result.rows.len();
    let total: usize = (0..count).map(height).sum();
    // An empty line between labelled rows, when they fit with one.
    let gap = usize::from(labelled && total + count - 1 <= inner.height.into());
    let fits = |first: usize| {
        let mut left = usize::from(inner.height);
        (first..count)
            .take_while(|row| {
                let needs = height(*row);
                let fits = needs <= left;
                left = left.saturating_sub(needs + gap);
                fits
            })
            .count()
            .max(1)
    };
    let last_first = (0..count).find(|first| first + fits(*first) >= count).unwrap_or(0);
    let mut first = app.row_scroll.min(last_first);
    if app.reveal_row {
        first = first.min(app.row);
        while first + fits(first) <= app.row {
            first += 1;
        }
    }
    let shown = fits(first);

    let mut y = inner.y;
    for index in first..first + shown {
        let row = &app.result.rows[index];
        let place = Rect::new(inner.x, y, inner.width, height(index) as u16).intersection(inner);
        let style = if index == app.row {
            Style::new().fg(theme.foreground).bg(theme.line)
        } else {
            Style::new().fg(theme.foreground).bg(theme.raised)
        };
        let mut lines = Vec::new();
        if labelled {
            lines.push(Line::styled(app.language.tr(row.label).to_string(), style.fg(theme.quiet)));
        }
        let value: Vec<char> = row.value.chars().collect();
        lines.extend(value.chunks(across).map(|part| Line::raw(part.iter().collect::<String>())));
        frame.render_widget(Block::new().style(style), place);
        frame.render_widget(Paragraph::new(lines).style(style), place.inner(Margin::new(1, 0)));
        y += place.height + gap as u16;
        app.targets.push((place, Target::Row(index)));
    }
    app.row_scroll = first;
    if shown < count {
        draw_scrollbar(app, frame, area, total, (0..first).map(|row| app.result.rows[row].value.len().div_ceil(across) + usize::from(labelled)).sum());
    }
}

fn status(app: &App) -> (String, Color) {
    let theme = app.theme;
    if app.copied() {
        (app.language.tr(key("Copied")).to_string(), theme.quiet)
    } else if let Some(error) = &app.error {
        (app.language.msg(error), theme.error)
    } else if let Some(note) = &app.result.note {
        (app.language.msg(note), theme.quiet)
    } else {
        (app.language.tr(key("F1 shows the shortcuts")).to_string(), theme.quiet)
    }
}

fn wrapped(text: &str, across: u16) -> Vec<String> {
    let mut lines = vec![String::new()];
    for word in text.split(' ') {
        let line = lines.last_mut().expect("it starts with one");
        if line.is_empty() {
            line.push_str(word);
        } else if width(line) + 1 + width(word) <= across {
            line.push(' ');
            line.push_str(word);
        } else {
            lines.push(word.to_string());
        }
    }
    lines
}

/// From the right.
fn footer_buttons(app: &App) -> [(String, Look, Target); 2] {
    let look = |look| if app.has_result() { look } else { Look::Off };
    let (other, target) =
        if app.generates() { (key("Copy all"), Target::CopyAll) } else { (key("Use as input"), Target::Use) };
    [
        (app.language.tr(key("Copy")).to_string(), look(Look::Strong), Target::Copy),
        (app.language.tr(other).to_string(), look(Look::Plain), target),
    ]
}

fn draw_footer(app: &mut App, frame: &mut Frame, area: Rect, buttons: [(String, Look, Target); 2]) {
    let mut right = area.right();
    for (label, look, target) in buttons {
        let x = right.saturating_sub(width(&label) + 2).max(area.x);
        right = button(app, frame, Position::new(x, area.y), &label, look, target).x.saturating_sub(1);
    }
}

fn draw_picker(app: &mut App, frame: &mut Frame, below: Rect) {
    let theme = app.theme;
    let found = app.found();
    let across = 28;
    let rows = found.len().max(1) as u16;
    let area = Rect::new(below.right().saturating_sub(across), below.bottom(), across, rows + 4).intersection(frame.area());
    let style = Style::new().fg(theme.foreground).bg(theme.background);
    let block = Block::bordered().border_style(Style::new().fg(theme.accent)).style(style);
    let inner = block.inner(area);
    frame.render_widget(Clear, area);
    frame.render_widget(block, area);
    app.targets.push((area, Target::Overlay));

    let [search, rule, list] =
        Layout::vertical([Constraint::Length(1), Constraint::Length(1), Constraint::Fill(1)]).areas(inner);
    let field = search.inner(Margin::new(1, 0));
    if app.search.text().is_empty() {
        let hint = app.language.tr(key("Search"));
        frame.render_widget(Span::styled(hint, Style::new().fg(theme.quiet)), field);
    }
    let picked = Style::new().fg(theme.on_accent).bg(theme.accent);
    if let Some(cursor) = app.search.render(field, frame.buffer_mut(), style, picked) {
        frame.set_cursor_position(cursor);
    }
    frame.render_widget(Paragraph::new("─".repeat(rule.width.into())).style(style.fg(theme.line)), rule);

    if found.is_empty() {
        let text = app.language.tr(key("No language matches"));
        frame.render_widget(Paragraph::new(format!(" {text}")).style(style.fg(theme.quiet)), list);
        return;
    }
    let first = (app.picked + 1).saturating_sub(list.height.into());
    for (index, lang) in found.iter().enumerate().skip(first).take(list.height.into()) {
        let line = Rect::new(list.x, list.y + (index - first) as u16, list.width, 1);
        let mut style = style.bg(if index == app.picked { theme.line } else { theme.background });
        if *lang == app.saved.lang {
            style = style.fg(theme.accent);
        }
        frame.render_widget(Paragraph::new(format!(" {}", app.language.tr(lang.name()))).style(style), line);
        app.targets.push((line, Target::Language(index)));
    }
}

fn draw_help(app: &mut App, frame: &mut Frame) {
    let theme = app.theme;
    let keys = HELP.iter().map(|(keys, _)| width(keys)).max().unwrap_or(0);
    let does = HELP.iter().map(|(_, action)| width(app.language.tr(action))).max().unwrap_or(0);
    let screen = frame.area();
    let (across, down) = (keys + does + 9, HELP.len() as u16 + 4);
    let area = Rect::new(
        screen.width.saturating_sub(across) / 2,
        screen.height.saturating_sub(down) / 2,
        across,
        down,
    )
    .intersection(screen);
    // What is behind it steps back.
    frame.buffer_mut().set_style(screen, Style::new().add_modifier(Modifier::DIM));
    let block = Block::bordered()
        .border_style(Style::new().fg(theme.accent))
        .style(Style::new().fg(theme.foreground).bg(theme.background));
    let inner = block.inner(area).inner(Margin::new(2, 1));
    frame.render_widget(Clear, area);
    frame.render_widget(block, area);
    let lines: Vec<Line> = HELP
        .iter()
        .map(|(shortcut, action)| {
            let pad = " ".repeat(usize::from(keys - width(shortcut)) + 3);
            Line::from(vec![
                Span::styled(format!("{shortcut}{pad}"), Style::new().fg(theme.accent).add_modifier(Modifier::BOLD)),
                Span::raw(app.language.tr(action).to_string()),
            ])
        })
        .collect();
    frame.render_widget(Paragraph::new(lines).alignment(Alignment::Left), inner);
    app.targets.push((area, Target::Overlay));
}
