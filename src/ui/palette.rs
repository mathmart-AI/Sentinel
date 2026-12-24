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

pub(super) const BG: Tone = Tone(color!(0xf2f5f9), color!(0x0a1421));
pub(super) const PAPER: Tone = Tone(Color::WHITE, color!(0x142436));
pub(super) const INK: Tone = Tone(color!(0x152840), color!(0xf1f6fc));
pub(super) const MUTED: Tone = Tone(color!(0x50647b), color!(0xb6c8da));
pub(super) const LINE: Tone = Tone(color!(0xdce5ee), color!(0x354c62));
pub(super) const TEAL: Tone = Tone(color!(0x006e61), color!(0x67e6c9));
pub(super) const WARM: Tone = Tone(color!(0x8c4c0c), color!(0xffc478));
pub(super) const RED: Tone = Tone(color!(0xad2f3e), color!(0xff9ca7));
pub(super) const BLUE: Tone = Tone(color!(0x245891), color!(0x91c5ff));
pub(super) const VIOLET: Tone = Tone(color!(0x7351ab), color!(0xc7abff));
pub(super) const HIGHLIGHT: Tone = Tone(color!(0xe5f6f2), color!(0x153b40));
pub(super) const ACCENT_LINE: Tone = Tone(color!(0x8acfc1), color!(0x34766e));
pub(super) const HOVER: Tone = Tone(color!(0x035b54), color!(0x99fbe4));
pub(super) const DISABLED: Tone = Tone(color!(0xe6ecf2), color!(0x243649));
pub(super) const DIM: Tone = Tone(color!(0x54667c), color!(0xabbccc));
pub(super) const NAV: Color = color!(0x0d2038);
pub(super) const MINT: Color = color!(0x71f0d7);
pub(super) const PALE: Color = color!(0xb6cadd);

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

    fn contrast(fg: Color, bg: Color) {
        let (a, b) = (luminance(fg), luminance(bg));
        let ratio = (a.max(b) + 0.05) / (a.min(b) + 0.05);
        assert!(ratio >= 4.5, "Contrast {ratio:.2}: {fg:?} on {bg:?}");
    }

    #[test]
    fn both_palettes_keep_text_and_statuses_readable() {
        for dark in [false, true] {
            let t = theme(dark);
            assert_eq!(t.extended_palette().is_dark, dark);
            for surface in [BG, PAPER, HIGHLIGHT] {
                for ink in [INK, MUTED, TEAL, WARM, BLUE, RED] {
                    contrast(ink.get(&t), surface.get(&t));
                }
            }
            contrast(PAPER.get(&t), HOVER.get(&t));
            contrast(DIM.get(&t), DISABLED.get(&t));
            contrast(PALE, NAV);
            contrast(MINT, NAV);
        }
    }
}
