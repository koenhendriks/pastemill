//! The tray icon, in the theme's accent.

use ksni::blocking::{Handle, TrayMethods};
use ksni::menu::StandardItem;
use ksni::{Icon, MenuItem, ToolTip};
use tiny_skia::{LineCap, LineJoin, Paint, PathBuilder, Pixmap, Stroke, Transform};

use crate::i18n::{Language, key};
use crate::theme::Theme;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TrayEvent {
    Click,
    Open,
    Window,
    Quit,
    Missing,
    Available,
}

pub struct Tray {
    pub theme: Theme,
    pub language: Language,
    send: Box<dyn Fn(TrayEvent) + Send>,
}

impl Tray {
    /// None when there is no message bus to show it on. A tray that only
    /// comes up later, as at login, or restarts, gets the icon then.
    pub fn show(theme: Theme, language: Language, send: impl Fn(TrayEvent) + Send + 'static) -> Option<Handle<Tray>> {
        Tray { theme, language, send: Box::new(send) }.assume_sni_available(true).spawn().ok()
    }

    fn item(&self, label: &'static str, event: TrayEvent) -> MenuItem<Self> {
        StandardItem {
            label: self.language.tr(label).to_string(),
            activate: Box::new(move |tray: &mut Self, _| (tray.send)(event)),
            ..Default::default()
        }
        .into()
    }
}

impl ksni::Tray for Tray {
    fn id(&self) -> String {
        "pastemill".into()
    }

    fn title(&self) -> String {
        "Pastemill".into()
    }

    fn tool_tip(&self) -> ToolTip {
        ToolTip { title: "Pastemill".into(), ..Default::default() }
    }

    fn icon_pixmap(&self) -> Vec<Icon> {
        vec![icon(self.theme.accent_rgb())]
    }

    fn activate(&mut self, _x: i32, _y: i32, _token: Option<String>) {
        (self.send)(TrayEvent::Click);
    }

    fn menu(&self) -> Vec<MenuItem<Self>> {
        vec![
            self.item(key("Open Pastemill"), TrayEvent::Open),
            self.item(key("Open as a window"), TrayEvent::Window),
            self.item(key("Quit Pastemill"), TrayEvent::Quit),
        ]
    }

    fn tray_available(&self) {
        (self.send)(TrayEvent::Available);
    }

    fn tray_unavailable(&self, _reason: ksni::Error) -> bool {
        (self.send)(TrayEvent::Missing);
        true
    }
}

/// Drawn at 64 px on a transparent square; the panel scales it down, so the
/// strokes are heavier than the app icon's.
pub fn icon((red, green, blue): (u8, u8, u8)) -> Icon {
    let mut pixmap = Pixmap::new(64, 64).expect("the size is fixed");
    let mut paint = Paint::default();
    paint.set_color_rgba8(red, green, blue, 255);
    paint.anti_alias = true;
    let stroke = Stroke { width: 6.0, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Default::default() };

    let mut brace = PathBuilder::new();
    brace.move_to(18.0, 6.0);
    brace.cubic_to(11.0, 6.0, 10.0, 10.0, 10.0, 15.0);
    brace.line_to(10.0, 22.0);
    brace.cubic_to(10.0, 28.0, 8.0, 32.0, 4.0, 32.0);
    brace.cubic_to(8.0, 32.0, 10.0, 36.0, 10.0, 42.0);
    brace.line_to(10.0, 49.0);
    brace.cubic_to(10.0, 54.0, 11.0, 58.0, 18.0, 58.0);
    let brace = brace.finish().expect("the path is fixed");
    let mut arrow = PathBuilder::new();
    arrow.move_to(21.0, 32.0);
    arrow.line_to(42.0, 32.0);
    arrow.move_to(33.0, 22.0);
    arrow.line_to(43.0, 32.0);
    arrow.line_to(33.0, 42.0);
    let arrow = arrow.finish().expect("the path is fixed");

    pixmap.stroke_path(&brace, &paint, &stroke, Transform::identity(), None);
    pixmap.stroke_path(&brace, &paint, &stroke, Transform::from_row(-1.0, 0.0, 0.0, 1.0, 64.0, 0.0), None);
    pixmap.stroke_path(&arrow, &paint, &stroke, Transform::identity(), None);

    // The tray wants ARGB, not premultiplied.
    let data = pixmap
        .pixels()
        .iter()
        .flat_map(|pixel| {
            let color = pixel.demultiply();
            [color.alpha(), color.red(), color.green(), color.blue()]
        })
        .collect();
    Icon { width: 64, height: 64, data }
}
