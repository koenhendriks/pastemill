use std::io::IsTerminal;
use std::process::ExitCode;

use recast::daemon::{self, ToDaemon};
use recast::desktop::Hyprland;
use recast::terminal;

const USAGE: &str = "\
Paste text, get it converted.

Usage: recast [COMMAND]

  recast           Use it in this terminal, or without one, open a window
  recast open      Open a window
  recast popover   Open or close the panel under the bar
  recast tray      Only show the tray icon
  recast --help
  recast --version";

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = arguments.iter().map(String::as_str).collect();
    let in_terminal = std::io::stdin().is_terminal() && std::io::stdout().is_terminal();
    let result = match words[..] {
        [] if in_terminal => terminal::run(None, false),
        [] | ["open"] => start(ToDaemon::Open),
        ["popover"] => start(ToDaemon::Popover),
        ["tray"] => start(ToDaemon::Tray),
        // How the windows are started, by the process behind the tray icon.
        ["ui"] => daemon::socket_path().and_then(|socket| terminal::run(Some(&socket), false)),
        ["ui", "panel"] => daemon::socket_path().and_then(|socket| terminal::run(Some(&socket), true)),
        ["-h" | "--help"] => {
            println!("{USAGE}");
            Ok(())
        }
        ["-V" | "--version"] => {
            println!("recast {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        _ => {
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("recast: {error}");
            ExitCode::FAILURE
        }
    }
}

/// Hands the command to the Recast that is running, or becomes it.
fn start(command: ToDaemon) -> std::io::Result<()> {
    let socket = daemon::socket_path()?;
    if daemon::command(&socket, &command) {
        return Ok(());
    }
    daemon::run(&socket, Hyprland, command)
}
