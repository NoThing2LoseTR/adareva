use qrcodegen::{QrCode, QrCodeEcc};

use super::widgets::{self, Pointer, WHITE};
use crate::i18n::{tr, trf};
use crate::layout::RectF;
use crate::sensors::guests;
use crate::config::Rgba;
use crate::ui::painter::{Align, Painter, TextStyle};

pub struct Picture {
    code: QrCode,
    address: String,
}

const AROUND: i32 = 4;
const CARD: (f32, f32) = (380.0, 500.0);
const SIDE: f32 = 296.0;

impl Picture {
    pub fn new() -> Option<Picture> {
        let url = crate::sensors::ticket_url()?;
        Some(Picture { code: QrCode::encode_text(&url, QrCodeEcc::Medium).ok()?, address: crate::sensors::wifi_url()? })
    }

    pub fn is_good(&self) -> bool {
        guests::ticket_left().is_some()
    }

    pub fn draw(&self, p: &mut Painter, ptr: &Pointer, (w, h): (f32, f32)) -> RectF {
        p.round_rect(RectF { x: 0.0, y: 0.0, w, h }, 0.0, Rgba(0, 0, 0, 0xB8));
        let card = RectF { x: ((w - CARD.0) / 2.0).round(), y: ((h - CARD.1) / 2.0).round().max(8.0), w: CARD.0, h: CARD.1 };
        p.round_rect(card, 18.0, Rgba(0x16, 0x1A, 0x2C, 0xFF));
        p.round_rect_stroke(card, 18.0, 1.0, Rgba(0xFF, 0xFF, 0xFF, 0x22));
        let centred = |size: f32, c: Rgba| TextStyle { size, color: c, align: Align::Center, ..TextStyle::default() };
        let line = |y: f32, h: f32| RectF { x: card.x + 20.0, y: card.y + y, w: card.w - 40.0, h };
        p.text(tr("Point the phone's camera here"), line(20.0, 24.0), &TextStyle { weight: 600, ..centred(17.0, WHITE) });
        let count = self.code.size() + 2 * AROUND;
        let px = p.pixel();
        let one = (SIDE / count as f32 / px).floor().max(1.0) * px;
        let side = one * count as f32;
        let at = (((card.x + (card.w - side) / 2.0) / px).round() * px, ((card.y + 56.0) / px).round() * px);
        p.round_rect(RectF { x: at.0, y: at.1, w: side, h: side }, 10.0, Rgba(0xFF, 0xFF, 0xFF, 0xFF));
        p.upright(RectF { x: at.0, y: at.1, w: side, h: side }, |p, at| {
            for y in 0..self.code.size() {
                let mut x = 0;
                while x < self.code.size() {
                    let mut n = 0;
                    while x + n < self.code.size() && self.code.get_module(x + n, y) {
                        n += 1;
                    }
                    if n > 0 {
                        p.round_rect(RectF { x: at.x + (x + AROUND) as f32 * one, y: at.y + (y + AROUND) as f32 * one, w: n as f32 * one, h: one }, 0.0, Rgba(0, 0, 0, 0xFF));
                    }
                    x += n.max(1);
                }
            }
        });
        let quiet = Rgba(0xFF, 0xFF, 0xFF, 0xA8);
        p.text(tr("The panel opens with no code to type."), line(366.0, 20.0), &centred(13.0, WHITE));
        let left = guests::ticket_left().unwrap_or_default();
        p.text(&trf("For one device, {} more", &[&format!("{}:{:02}", left / 60, left % 60)]), line(388.0, 18.0), &centred(12.0, quiet));
        p.text(&self.address, line(410.0, 18.0), &centred(12.0, quiet));
        let label = tr("Close");
        let b = p.text_width(label, &TextStyle { size: 13.0, ..TextStyle::default() }).ceil() + 44.0;
        let at = RectF { x: card.x + (card.w - b) / 2.0, y: card.y + 446.0, w: b, h: 32.0 };
        let light = widgets::is_light();
        widgets::set_light(false);
        widgets::button_in(p, ptr, at, label);
        widgets::set_light(light);
        at
    }
}
