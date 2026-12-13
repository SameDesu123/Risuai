//! Colors and fonts of the native chat screen, taken from the active Risuai theme.

use gpui::{App, Hsla, Rgba, SharedString};

use crate::bridge::ThemeColors;

#[derive(Debug, Clone, PartialEq)]
pub struct Theme {
    pub bg: Hsla,
    pub darkbg: Hsla,
    pub border: Hsla,
    pub selected: Hsla,
    pub red: Hsla,
    pub text: Hsla,
    pub text2: Hsla,
    pub darkborder: Hsla,
    pub darkbutton: Hsla,
    /// Message text colors, as the web UI uses them.
    pub standard: Hsla,
    pub italic: Hsla,
    pub bold: Hsla,
    pub italic_bold: Hsla,
    pub quote1: Hsla,
    pub quote2: Hsla,
    pub fonts: Fonts,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Fonts {
    pub ui: SharedString,
    pub mono: SharedString,
}

impl Fonts {
    /// Picks fonts that are installed, so that text never falls back to a font
    /// without the needed glyphs when a better one is there.
    pub fn detect(cx: &App) -> Self {
        let names = cx.text_system().all_font_names();
        let pick = |candidates: &[&str], fallback: &str| -> SharedString {
            candidates
                .iter()
                .find(|candidate| names.iter().any(|name| name == *candidate))
                .map(|name| SharedString::from(name.to_string()))
                .unwrap_or_else(|| fallback.to_string().into())
        };
        Self {
            ui: pick(
                &[
                    "Pretendard",
                    "Noto Sans CJK KR",
                    "Noto Sans KR",
                    "Inter",
                    "Noto Sans",
                    "Ubuntu",
                    "Cantarell",
                    "Segoe UI",
                    "DejaVu Sans",
                    "Liberation Sans",
                ],
                ".SystemUIFont",
            ),
            mono: pick(
                &[
                    "JetBrains Mono",
                    "Noto Sans Mono CJK KR",
                    "Noto Sans Mono",
                    "Ubuntu Mono",
                    "DejaVu Sans Mono",
                    "Liberation Mono",
                    "Menlo",
                    "Consolas",
                ],
                ".ZedMono",
            ),
        }
    }
}

impl Theme {
    pub fn new(colors: &ThemeColors, fonts: Fonts) -> Self {
        let default = Self::default_dark(fonts.clone());
        let pick = |value: &str, fallback: Hsla| parse_color(value).unwrap_or(fallback);
        Self {
            bg: pick(&colors.bg, default.bg),
            darkbg: pick(&colors.darkbg, default.darkbg),
            border: pick(&colors.border, default.border),
            selected: pick(&colors.selected, default.selected),
            red: pick(&colors.red, default.red),
            text: pick(&colors.text, default.text),
            text2: pick(&colors.text2, default.text2),
            darkborder: pick(&colors.darkborder, default.darkborder),
            darkbutton: pick(&colors.darkbutton, default.darkbutton),
            standard: pick(&colors.standard, default.standard),
            italic: pick(&colors.italic, default.italic),
            bold: pick(&colors.bold, default.bold),
            italic_bold: pick(&colors.italic_bold, default.italic_bold),
            quote1: pick(&colors.quote1, default.quote1),
            quote2: pick(&colors.quote2, default.quote2),
            fonts,
        }
    }

    /// Risuai's default dark theme.
    pub fn default_dark(fonts: Fonts) -> Self {
        let color = |hex: &str| parse_color(hex).expect("valid built-in color");
        Self {
            bg: color("#282a36"),
            darkbg: color("#21222c"),
            border: color("#6272a4"),
            selected: color("#44475a"),
            red: color("#ff5555"),
            text: color("#f8f8f2"),
            text2: color("#64748b"),
            darkborder: color("#4b5563"),
            darkbutton: color("#374151"),
            standard: color("#fafafa"),
            italic: color("#8c8d93"),
            bold: color("#e5e5e5"),
            italic_bold: color("#8c8d93"),
            quote1: color("#8c8d93"),
            quote2: color("#8c8d93"),
            fonts,
        }
    }
}

/// Reads `#rgb`, `#rrggbb` or `#rrggbbaa`.
pub fn parse_color(value: &str) -> Option<Hsla> {
    let hex = value.trim().strip_prefix('#')?;
    if !hex.is_ascii() {
        return None;
    }
    let channel = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok();
    let (r, g, b, a) = match hex.len() {
        3 => {
            let short = |i: usize| u8::from_str_radix(&hex[i..i + 1], 16).ok().map(|v| v * 17);
            (short(0)?, short(1)?, short(2)?, 255)
        }
        6 => (channel(0)?, channel(2)?, channel(4)?, 255),
        8 => (channel(0)?, channel(2)?, channel(4)?, channel(6)?),
        _ => return None,
    };
    Some(
        Rgba {
            r: f32::from(r) / 255.,
            g: f32::from(g) / 255.,
            b: f32::from(b) / 255.,
            a: f32::from(a) / 255.,
        }
        .into(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_css_hex_colors() {
        let white: Hsla = Rgba {
            r: 1.,
            g: 1.,
            b: 1.,
            a: 1.,
        }
        .into();
        assert_eq!(parse_color("#ffffff"), Some(white));
        assert_eq!(parse_color("#fff"), Some(white));
        assert_eq!(parse_color(" #FFFFFF "), Some(white));
        let half = parse_color("#00000080").unwrap();
        assert!((half.a - 128. / 255.).abs() < 1e-6);
        assert_eq!(parse_color(""), None);
        assert_eq!(parse_color("red"), None);
        assert_eq!(parse_color("#ff"), None);
        assert_eq!(parse_color("#ééé"), None);
    }
}
