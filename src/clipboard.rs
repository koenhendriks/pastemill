//! The desktop's clipboard, through wl-clipboard. Where that is missing, such
//! as over SSH, copying asks the terminal to do it.

use std::io::Write;
use std::process::{Command, Stdio};

use base64::Engine;

pub trait Clipboard {
    fn copy(&mut self, text: &str);
    fn paste(&mut self) -> Option<String>;
}

pub struct Desktop;

impl Clipboard for Desktop {
    fn copy(&mut self, text: &str) {
        let copied = std::env::var_os("WAYLAND_DISPLAY").is_some()
            && Command::new("wl-copy")
                .args(["--type", "text/plain"])
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .and_then(|mut child| {
                    child.stdin.take().expect("it is piped").write_all(text.as_bytes())?;
                    child.wait()
                })
                .is_ok_and(|status| status.success());
        if !copied {
            let encoded = base64::engine::general_purpose::STANDARD.encode(text);
            let mut out = std::io::stdout();
            let _ = write!(out, "\x1b]52;c;{encoded}\x07").and_then(|()| out.flush());
        }
    }

    fn paste(&mut self) -> Option<String> {
        let output = Command::new("wl-paste")
            .args(["--no-newline", "--type", "text"])
            .stderr(Stdio::null())
            .output()
            .ok()
            .filter(|output| output.status.success())?;
        Some(String::from_utf8_lossy(&output.stdout).into_owned())
    }
}
