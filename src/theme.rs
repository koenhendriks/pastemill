//! The palette of Omarchy's current theme.

use std::collections::HashMap;
use std::path::Path;

use ratatui::style::Color;

type Rgb = (u8, u8, u8);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Theme {
    pub accent: Color,
    /// Readable on the accent, which can be light or dark.
    pub on_accent: Color,
    pub background: Color,
    /// Behind the text panes.
    pub raised: Color,
    pub foreground: Color,
    pub quiet: Color,
    /// Borders, buttons, and the picked row.
    pub line: Color,
    pub error: Color,
}

impl Default for Theme {
    fn default() -> Self {
        Self::from_colors(&HashMap::new())
    }
}

impl Theme {
    pub fn read(file: &Path) -> Self {
        Self::from_colors(&colors(&std::fs::read_to_string(file).unwrap_or_default()))
    }

    fn from_colors(colors: &HashMap<String, Rgb>) -> Self {
        let get = |names: &[&str]| names.iter().find_map(|name| colors.get(*name).copied());
        let background = get(&["background", "bg", "color0"]).unwrap_or((0x0e, 0x0e, 0x10));
        let foreground = get(&["foreground", "fg", "color7"]).unwrap_or((0xe6, 0xe6, 0xe9));
        let accent = get(&["accent"]).unwrap_or((0xff, 0xd6, 0x0a));
        Self {
            accent: color(accent),
            on_accent: color(if luminance(accent) > 0.179 { (0, 0, 0) } else { (255, 255, 255) }),
            background: color(background),
            raised: color(get(&["lighter_background"]).unwrap_or(background)),
            foreground: color(foreground),
            // Many themes' own muted color is meant for lines and is too faint to read.
            quiet: color(mix(background, foreground, 0.7)),
            line: color(get(&["selection", "selection_background", "color8", "background"]).unwrap_or((0x3a, 0x3a, 0x40))),
            error: color(get(&["red", "color1"]).unwrap_or((0xf7, 0x76, 0x8e))),
        }
    }

    pub fn accent_rgb(&self) -> Rgb {
        match self.accent {
            Color::Rgb(r, g, b) => (r, g, b),
            _ => (0xff, 0xd6, 0x0a),
        }
    }
}

fn color((r, g, b): Rgb) -> Color {
    Color::Rgb(r, g, b)
}

fn mix(from: Rgb, to: Rgb, amount: f32) -> Rgb {
    let channel = |a: u8, b: u8| (f32::from(a) + (f32::from(b) - f32::from(a)) * amount).round() as u8;
    (channel(from.0, to.0), channel(from.1, to.1), channel(from.2, to.2))
}

/// WCAG relative luminance.
fn luminance((r, g, b): Rgb) -> f32 {
    let linear = |channel: u8| {
        let value = f32::from(channel) / 255.0;
        if value <= 0.04045 { value / 12.92 } else { ((value + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b)
}

/// Theme files write colors quoted, bare, or with a trailing comment.
fn colors(toml: &str) -> HashMap<String, Rgb> {
    toml.lines()
        .filter_map(|line| {
            let (name, value) = line.split_once('=')?;
            let hex = value.trim().trim_start_matches(['"', '\'']).strip_prefix('#')?.get(..6)?;
            let channel = |at: usize| u8::from_str_radix(&hex[at..at + 2], 16).ok();
            Some((name.trim().to_string(), (channel(0)?, channel(2)?, channel(4)?)))
        })
        .collect()
}
