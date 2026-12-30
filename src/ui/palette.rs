//! Semantic color pairs shared by both editions. Resolve at draw time so
//! existing widgets (including open confirmations) change immediately.
use crate::appearance::{Appearance, Effects};
use iced::{Color, Theme, color, theme::Base, widget::text};

const GLASS: &str = "Sentinel verre fumé";
const SOLID: &str = "Sentinel graphite";
const CONTRAST: &str = "Sentinel contraste Windows";

pub(super) fn glass(t: &Theme) -> bool {
    t.name() == GLASS
}
pub(super) fn contrast_mode(t: &Theme) -> bool {
    t.name() == CONTRAST
}
pub(super) fn graphite(t: &Theme) -> bool {
    matches!(t.name(), GLASS | SOLID)
}

// In a Windows contrast theme both LINE and the normal status colours
// resolve to the same foreground. Keep the unfilled area distinct, with
// a visible outline even when the measurement is zero.
pub(super) fn meter_style(
    t: &Theme,
    tone: Tone,
    border: iced::Border,
) -> iced::widget::progress_bar::Style {
    if contrast_mode(t) {
        let p = t.palette();
        return iced::widget::progress_bar::Style {
            background: p.background.into(),
            bar: p.text.into(),
            border: super::edge(p.text, 2.),
        };
    }
    iced::widget::progress_bar::Style {
        background: LINE.get(t).into(),
        bar: tone.get(t).into(),
        border,
    }
}

pub(super) fn primary_meter(t: &Theme) -> iced::widget::progress_bar::Style {
    if contrast_mode(t) {
        meter_style(t, TEAL, iced::Border::default())
    } else {
        iced::widget::progress_bar::primary(t)
    }
}

pub(crate) fn resolve(mode: Appearance, dark: bool, effects: Effects) -> Theme {
    if let Some(c) = effects.contrast {
        return Theme::custom(
            CONTRAST,
            iced::theme::Palette {
                background: c.background,
                text: c.text,
                primary: c.selection,
                success: c.selected_text,
                warning: c.text,
                danger: c.text,
            },
        );
    }
    if mode != Appearance::Glass {
        return theme(mode.dark(dark));
    }
    Theme::custom(
        if effects.transparency { GLASS } else { SOLID },
        iced::theme::Palette {
            background: BG.2,
            text: INK.2,
            primary: TEAL.2,
            success: TEAL.2,
            warning: WARM.2,
            danger: RED.2,
        },
    )
}

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Tone(pub Color, pub Color, pub Color);

impl Tone {
    pub fn get(self, theme: &Theme) -> Color {
        // The sidebar passes its already resolved system selection colours.
        if self.0 == self.1 && self.1 == self.2 {
            self.0
        } else if graphite(theme) {
            self.2
        } else if contrast_mode(theme) {
            let p = theme.palette();
            if [BG, PAPER, DISABLED, HIGHLIGHT].contains(&self) {
                p.background
            } else {
                p.text
            }
        } else if theme.extended_palette().is_dark {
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
        Self(value, value, value)
    }
}

pub(super) const BG: Tone = Tone(color!(0xf3f7fa), color!(0x0a1420), color!(0x23211f));
pub(super) const PAPER: Tone = Tone(Color::WHITE, color!(0x112131), color!(0x3d3936));
pub(super) const INK: Tone = Tone(color!(0x0c2032), color!(0xf3f8ff), color!(0xfffaf2));
pub(super) const MUTED: Tone = Tone(color!(0x4c6176), color!(0xafc5d8), color!(0xd6d0c8));
pub(super) const LINE: Tone = Tone(color!(0xd9e4ec), color!(0x2a4054), color!(0x655f59));
pub(super) const FIELD_LINE: Tone = Tone(color!(0x778a9a), color!(0x607e96), color!(0xaaa39a));
pub(super) const TEAL: Tone = Tone(color!(0x006c60), color!(0x6aeace), color!(0xf6eed9));
pub(super) const WARM: Tone = Tone(color!(0x8c4c0c), color!(0xffc478), color!(0xffd196));
pub(super) const RED: Tone = Tone(color!(0xad2f3e), color!(0xff9ca7), color!(0xffb4b6));
pub(super) const BLUE: Tone = Tone(color!(0x245891), color!(0x91c5ff), color!(0xb7dbff));
pub(super) const VIOLET: Tone = Tone(color!(0x7351ab), color!(0xc7abff), color!(0xe0caff));
pub(super) const HIGHLIGHT: Tone = Tone(color!(0xe5f6f2), color!(0x153b40), color!(0x474440));
pub(super) const ACCENT_LINE: Tone = Tone(color!(0x8acfc1), color!(0x34766e), color!(0xbfb5a3));
pub(super) const HOVER: Tone = Tone(color!(0x035b54), color!(0x99fbe4), color!(0xffffff));
pub(super) const DISABLED: Tone = Tone(color!(0xe6ecf2), color!(0x243649), color!(0x4b4641));
pub(super) const DIM: Tone = Tone(color!(0x54667c), color!(0xabbccc), color!(0xdbd5cd));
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
    fn graphite_contrast_includes_glass_extremes_and_badges() {
        for transparency in [true, false] {
            let effects = Effects {
                transparency,
                ..Effects::default()
            };
            let t = resolve(Appearance::Glass, false, effects);
            assert!(graphite(&t));
            assert_eq!(glass(&t), transparency);
            assert_eq!(effects.animate(), transparency);
            for base in [
                BG.2,
                PAPER.2,
                HIGHLIGHT.2,
                color!(0x302e2b),
                color!(0x35322f),
                color!(0x474440),
            ] {
                assert!(ratio(FIELD_LINE.2, base) >= 3.);
                for tone in [INK, MUTED, TEAL, WARM, BLUE, RED, VIOLET] {
                    let c = tone.get(&t);
                    contrast(c, base);
                    let mix = |a: f32, b: f32| a * 0.915 + b * 0.085;
                    contrast(
                        c,
                        Color::from_rgb(mix(base.r, c.r), mix(base.g, c.g), mix(base.b, c.b)),
                    );
                }
            }
            contrast(color!(0x252220), TEAL.2);
            contrast(DIM.2, DISABLED.2);
        }
    }

    #[test]
    fn contrasting_meters_keep_an_empty_track_in_both_polarities() {
        for (background, text) in [(Color::BLACK, Color::WHITE), (Color::WHITE, Color::BLACK)] {
            // The selection can be the background colour; neither it nor
            // the ordinary border colour represents unused capacity.
            let t = resolve(
                Appearance::Glass,
                false,
                Effects {
                    contrast: Some(crate::appearance::Contrast {
                        background,
                        text,
                        selection: background,
                        selected_text: text,
                    }),
                    ..Effects::default()
                },
            );
            for style in [TEAL, WARM, RED, BLUE, MUTED]
                .map(|tone| meter_style(&t, tone, iced::Border::default()))
                .into_iter()
                .chain([primary_meter(&t)])
            {
                assert_eq!(style.background, iced::Background::Color(background));
                assert_eq!(style.bar, iced::Background::Color(text));
                assert_eq!(style.border.color, text);
                assert!(style.border.width > 0. && style.border.width < 2.);
            }
        }
        for mode in Appearance::ALL {
            let t = resolve(mode, false, Effects::default());
            let style = meter_style(&t, BLUE, iced::Border::default());
            assert_eq!(style.bar, iced::Background::Color(BLUE.get(&t)));
            assert_eq!(style.background, iced::Background::Color(LINE.get(&t)));
        }
    }

    #[test]
    fn windows_contrast_overrides_all_themes_and_disables_motion() {
        let c = crate::appearance::Contrast {
            background: Color::BLACK,
            text: Color::WHITE,
            selection: color!(0xfffd39),
            selected_text: color!(0x151515),
        };
        let effects = Effects {
            contrast: Some(c),
            ..Effects::default()
        };
        assert!(!effects.animate());
        for mode in Appearance::ALL {
            let t = resolve(mode, false, effects);
            assert!(!glass(&t) && contrast_mode(&t));
            assert_eq!(PAPER.get(&t), c.background);
            assert_eq!(MUTED.get(&t), c.text);
            assert_eq!(Tone::from(c.selected_text).get(&t), c.selected_text);
            contrast(t.palette().success, t.palette().primary);
        }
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
