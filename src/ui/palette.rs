//! Semantic color pairs shared by both editions. Resolve at draw time so
//! existing widgets (including open confirmations) change immediately.
use iced::{Color, Theme, color, widget::text};

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Tone(pub Color, pub Color);

impl Tone {
    pub fn get(self, theme: &Theme) -> Color {
        if theme.extended_palette().is_dark {
            self.1
        } else {
            self.0
        }
    }

    pub fn text(self) -> impl Fn(&Theme) -> text::Style {
        move |theme| text::Style {
            color: Some(self.get(theme)),
        }
    }
}

impl From<Color> for Tone {
    fn from(value: Color) -> Self {
        Self(value, value)
    }
}

pub(super) const BG: Tone = Tone(color!(0xf3f7fa), color!(0x0a1420));
pub(super) const PAPER: Tone = Tone(Color::WHITE, color!(0x112131));
pub(super) const INK: Tone = Tone(color!(0x0c2032), color!(0xf3f8ff));
pub(super) const MUTED: Tone = Tone(color!(0x4c6176), color!(0xafc5d8));
pub(super) const LINE: Tone = Tone(color!(0xd9e4ec), color!(0x2a4054));
pub(super) const FIELD_LINE: Tone = Tone(color!(0x778a9a), color!(0x607e96));
pub(super) const TEAL: Tone = Tone(color!(0x006c60), color!(0x6aeace));
pub(super) const WARM: Tone = Tone(color!(0x8c4c0c), color!(0xffc478));
pub(super) const RED: Tone = Tone(color!(0xad2f3e), color!(0xff9ca7));
pub(super) const BLUE: Tone = Tone(color!(0x245891), color!(0x91c5ff));
pub(super) const VIOLET: Tone = Tone(color!(0x7351ab), color!(0xc7abff));
pub(super) const HIGHLIGHT: Tone = Tone(color!(0xe5f6f2), color!(0x153b40));
pub(super) const ACCENT_LINE: Tone = Tone(color!(0x8acfc1), color!(0x34766e));
pub(super) const HOVER: Tone = Tone(color!(0x035b54), color!(0x99fbe4));
pub(super) const DISABLED: Tone = Tone(color!(0xe6ecf2), color!(0x243649));
pub(super) const DIM: Tone = Tone(color!(0x54667c), color!(0xabbccc));
pub(super) const NAV: Color = color!(0x0b1c2d);
pub(super) const MINT: Color = color!(0x70efd3);
pub(super) const PALE: Color = color!(0xbcd0e2);
pub(super) const NAV_ACTIVE: Color = color!(0x133b43);
pub(super) const NAV_HOVER: Color = color!(0x192f44);

pub(crate) fn theme(dark: bool) -> Theme {
    let pick = |tone: Tone| if dark { tone.1 } else { tone.0 };
    Theme::custom(
        if dark {
            "Sentinel sombre"
        } else {
            "Sentinel clair"
        },
        iced::theme::Palette {
            background: pick(BG),
            text: pick(INK),
            primary: pick(TEAL),
            success: pick(TEAL),
            warning: pick(WARM),
            danger: pick(RED),
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn luminance(c: Color) -> f32 {
        let [r, g, b, _] = c.into_linear();
        0.2126 * r + 0.7152 * g + 0.0722 * b
    }

    fn ratio(fg: Color, bg: Color) -> f32 {
        let (a, b) = (luminance(fg), luminance(bg));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    fn contrast(fg: Color, bg: Color) {
        let ratio = ratio(fg, bg);
        assert!(ratio >= 4.5, "Contrast {ratio:.2}: {fg:?} on {bg:?}");
    }

    #[test]
    fn both_palettes_keep_text_and_statuses_readable() {
        for dark in [false, true] {
            let t = theme(dark);
            assert_eq!(t.extended_palette().is_dark, dark);
            for surface in [BG, PAPER, HIGHLIGHT] {
                for ink in [INK, MUTED, TEAL, WARM, BLUE, RED, VIOLET] {
                    contrast(ink.get(&t), surface.get(&t));
                }
            }
            for surface in [BG, PAPER] {
                assert!(ratio(FIELD_LINE.get(&t), surface.get(&t)) >= 3.);
            }
            contrast(PAPER.get(&t), HOVER.get(&t));
            contrast(DIM.get(&t), DISABLED.get(&t));
            contrast(PALE, NAV);
            contrast(MINT, NAV);
            contrast(MINT, NAV_ACTIVE);
            contrast(PALE, NAV_HOVER);
            contrast(PAPER.get(&t), TEAL.get(&t));
        }
    }
}
