//! Opens Pastemill's windows: a terminal of its own, tiled like any other window
//! or floating under the bar.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::Value;

pub const WINDOW: &str = "pastemill";
pub const PANEL: &str = "pastemill-panel";
const PANEL_SIZE: (i32, i32) = (780, 560);
/// Between the panel and the bar, and the sides of the screen.
const GAP: i32 = 6;

pub trait Desktop: Send {
    fn open_window(&mut self);
    /// Under the pointer when the tray icon was clicked, since a tray never
    /// says where its icons are; otherwise in the middle of the active screen.
    fn open_panel(&mut self, at_pointer: bool);
    fn focus_window(&mut self);
}

/// A monitor in the coordinates windows are placed in.
#[derive(Clone, Debug, PartialEq)]
pub struct Monitor {
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    /// Taken by bars: left, top, right, bottom.
    pub reserved: [i32; 4],
    pub focused: bool,
}

impl Monitor {
    fn read(value: &Value) -> Option<Self> {
        let number = |name: &str| value.get(name)?.as_f64();
        let scale = number("scale").filter(|scale| *scale > 0.0).unwrap_or(1.0);
        let (mut width, mut height) = (number("width")? / scale, number("height")? / scale);
        // Turned on its side.
        if number("transform").unwrap_or(0.0) as i32 % 2 == 1 {
            std::mem::swap(&mut width, &mut height);
        }
        let reserved = value.get("reserved").and_then(Value::as_array);
        let edge = |at: usize| reserved.and_then(|edges| edges.get(at)?.as_f64()).unwrap_or(0.0) as i32;
        Some(Self {
            name: value.get("name")?.as_str()?.into(),
            x: number("x")? as i32,
            y: number("y")? as i32,
            width: width.round() as i32,
            height: height.round() as i32,
            reserved: [edge(0), edge(1), edge(2), edge(3)],
            focused: value.get("focused").and_then(Value::as_bool).unwrap_or(false),
        })
    }

    fn contains(&self, (x, y): (i32, i32)) -> bool {
        (self.x..self.x + self.width).contains(&x) && (self.y..self.y + self.height).contains(&y)
    }
}

/// Where the panel goes on the monitor: against the edge nearest the pointer,
/// where the bar is, and centered on the pointer as far as the screen allows.
pub fn place(pointer: Option<(i32, i32)>, monitor: &Monitor, (width, height): (i32, i32)) -> (i32, i32) {
    let [left, top, right, bottom] = monitor.reserved;
    // Never past the far edge first, so a small screen cuts the panel's end
    // and not its start.
    let fit = |at: i32, size: i32, from: i32, to: i32| at.min(to - size - GAP).max(from + GAP);
    let fit_x = |x: i32| fit(x, width, left, monitor.width - right);
    let fit_y = |y: i32| fit(y, height, top, monitor.height - bottom);
    let Some((x, y)) = pointer else {
        return (fit_x((monitor.width - width) / 2), top + GAP);
    };
    let (x, y) = (x - monitor.x, y - monitor.y);
    let (to_right, to_bottom) = (monitor.width - x, monitor.height - y);
    let nearest = x.min(y).min(to_right).min(to_bottom);
    if nearest == y {
        (fit_x(x - width / 2), top + GAP)
    } else if nearest == to_bottom {
        (fit_x(x - width / 2), fit_y(i32::MAX / 2))
    } else if nearest == x {
        (left + GAP, fit_y(y - height / 2))
    } else {
        (fit_x(i32::MAX / 2), fit_y(y - height / 2))
    }
}

pub struct Hyprland {
    program: PathBuf,
}

/// The terminal and its arguments. foot, whatever the default terminal is: it
/// starts in a blink and hands on the keys Pastemill uses, such as Ctrl+Enter and
/// Ctrl+Tab, which others keep for themselves. The few it keeps are let go.
fn terminal(program: &Path, panel: bool) -> Vec<String> {
    let size = if panel { format!("{}x{}", PANEL_SIZE.0, PANEL_SIZE.1) } else { "1080x720".into() };
    let mut command: Vec<String> = ["foot", "--app-id", if panel { PANEL } else { WINDOW }, "--title", "Pastemill"]
        .map(String::from)
        .to_vec();
    command.extend(["--window-size-pixels".into(), size]);
    for freed in ["clipboard-copy", "prompt-prev", "prompt-next", "search-start", "unicode-input"] {
        command.extend(["--override".into(), format!("key-bindings.{freed}=none")]);
    }
    command.extend(["--override".into(), "cursor.style=beam".into()]);
    command.extend([program.to_string_lossy().into_owned(), "ui".into()]);
    if panel {
        command.push("panel".into());
    }
    command
}

fn spawn(command: &[String]) {
    let child = Command::new(&command[0])
        .args(&command[1..])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    match child {
        // Waited for, or it stays behind as a zombie once it's closed.
        Ok(mut child) => drop(std::thread::spawn(move || child.wait())),
        Err(error) => eprintln!("pastemill: couldn't start {}: {error}", command[0]),
    }
}

fn hyprctl(arguments: &[&str]) -> Option<String> {
    let output = Command::new("hyprctl").args(arguments).stdin(Stdio::null()).output().ok()?;
    output.status.success().then(|| String::from_utf8_lossy(&output.stdout).trim().to_string())
}

fn ask(what: &str) -> Option<Value> {
    serde_json::from_str(&hyprctl(&[what, "-j"])?).ok()
}

fn shell_quote(word: &str) -> String {
    format!("'{}'", word.replace('\'', r"'\''"))
}

impl Default for Hyprland {
    fn default() -> Self {
        // Asked for once, at the start: after an update has replaced the file,
        // the answer is a path that no longer exists.
        Self { program: std::env::current_exe().unwrap_or_else(|_| PathBuf::from("pastemill")) }
    }
}

impl Hyprland {
    fn panel_place(at_pointer: bool) -> Option<(String, (i32, i32))> {
        let monitors: Vec<Monitor> = ask("monitors")?.as_array()?.iter().filter_map(Monitor::read).collect();
        let pointer = at_pointer
            .then(|| {
                let at = ask("cursorpos")?;
                Some((at.get("x")?.as_f64()? as i32, at.get("y")?.as_f64()? as i32))
            })
            .flatten();
        let under = pointer.and_then(|at| monitors.iter().find(|monitor| monitor.contains(at)));
        let monitor = under.or_else(|| monitors.iter().find(|monitor| monitor.focused)).or(monitors.first())?;
        Some((monitor.name.clone(), place(pointer.filter(|_| under.is_some()), monitor, PANEL_SIZE)))
    }
}

impl Desktop for Hyprland {
    fn open_window(&mut self) {
        spawn(&terminal(&self.program, false));
    }

    fn open_panel(&mut self, at_pointer: bool) {
        let command = terminal(&self.program, true);
        // Hyprland opens it itself, so it floats in place from its first frame
        // and no rule has to be left in the user's configuration.
        let opened = Self::panel_place(at_pointer).is_some_and(|(monitor, (x, y))| {
            let (width, height) = PANEL_SIZE;
            let line = command.iter().map(|word| shell_quote(word)).collect::<Vec<_>>().join(" ");
            let lua = format!(
                "hl.dsp.exec_cmd([==[{line}]==], {{ float = true, pin = true, monitor = '{monitor}', \
                 size = '{width} {height}', move = '{x} {y}' }})"
            );
            let rules = format!("[float; pin; monitor {monitor}; size {width} {height}; move {x} {y}] {line}");
            let ok = |answer: Option<String>| answer.as_deref() == Some("ok");
            // The second is for a Hyprland configured the old way, without Lua.
            ok(hyprctl(&["dispatch", &lua])) || ok(hyprctl(&["dispatch", "exec", &rules]))
        });
        if !opened {
            spawn(&command);
        }
    }

    fn focus_window(&mut self) {
        let lua = format!("hl.dsp.focus({{ window = 'class:^{WINDOW}$' }})");
        if hyprctl(&["dispatch", &lua]).as_deref() != Some("ok") {
            hyprctl(&["dispatch", "focuswindow", &format!("class:^{WINDOW}$")]);
        }
    }
}
