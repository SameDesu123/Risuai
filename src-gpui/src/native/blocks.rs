//! Messages as the native screen draws them: the page's blocks (see blocks.ts) turned
//! into text with style ranges, ready for GPUI's `StyledText`.

use std::ops::Range;

use gpui::{
    FontStyle, FontWeight, HighlightStyle, SharedString, StrikethroughStyle, UnderlineStyle, px,
};

use super::theme::{Theme, parse_color};
use crate::bridge::{
    BOLD, Block, CODE, ITALIC, LINK, MUTED, MessageView, QUOTE1, QUOTE2, STRIKE, Span, UNDERLINE,
};

#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    Paragraph,
    /// Level 1 to 6.
    Heading(u32),
    /// With the language named in the source, if any.
    Code(SharedString),
    /// A list item at a depth, counted from 1, with its marker.
    Item {
        depth: u32,
        marker: SharedString,
    },
    Rule,
    /// Stands in for a picture.
    Image,
    /// The line that opens and closes a `<details>`.
    Summary {
        id: u32,
        open: bool,
    },
}

#[derive(Debug, Clone)]
pub struct Prepared {
    pub kind: Kind,
    pub text: SharedString,
    /// Sorted, non-overlapping style ranges.
    pub highlights: Vec<(Range<usize>, HighlightStyle)>,
    /// Ranges set in the monospace font.
    pub mono: Vec<(Range<usize>, SharedString)>,
    /// Blockquote depth.
    pub quote: u32,
    /// Enclosing `<details>`, outermost first.
    pub folds: Vec<u32>,
}

/// A message with its blocks prepared for the current theme.
#[derive(Debug, Clone)]
pub struct Message {
    pub view: MessageView,
    pub blocks: Vec<Prepared>,
}

impl Message {
    pub fn new(view: MessageView, theme: &Theme) -> Self {
        let blocks = prepare(&view.b, theme);
        Self { view, blocks }
    }

    /// Prepares the blocks again, for a new theme.
    pub fn restyle(&mut self, theme: &Theme) {
        self.blocks = prepare(&self.view.b, theme);
    }
}

pub fn prepare(blocks: &[Block], theme: &Theme) -> Vec<Prepared> {
    blocks
        .iter()
        .map(|block| prepare_block(block, theme))
        .collect()
}

fn prepare_block(block: &Block, theme: &Theme) -> Prepared {
    let kind = match block.k.as_str() {
        "h" => Kind::Heading(block.l.clamp(1, 6)),
        "code" => Kind::Code(block.t.clone().into()),
        "li" => Kind::Item {
            depth: block.l.max(1),
            marker: if block.m.is_empty() {
                "•".into()
            } else {
                block.m.clone().into()
            },
        },
        "hr" => Kind::Rule,
        "img" => Kind::Image,
        "sum" => Kind::Summary {
            id: block.id,
            open: block.o != 0,
        },
        _ => Kind::Paragraph,
    };

    let mut text = String::new();
    let mut highlights = Vec::new();
    let mut mono = Vec::new();
    for span in &block.s {
        let start = text.len();
        text.push_str(span.text());
        let range = start..text.len();
        if range.is_empty() {
            continue;
        }
        if let Some(style) = span_style(span, theme) {
            highlights.push((range.clone(), style));
        }
        if span.flags() & CODE != 0 {
            mono.push((range, theme.fonts.mono.clone()));
        }
    }
    if matches!(kind, Kind::Code(_)) {
        // A code block's text ends with the newline before its closing fence
        let trimmed = text.trim_end_matches(['\n', '\r']).len();
        text.truncate(trimmed);
        clip(&mut highlights, trimmed);
        clip(&mut mono, trimmed);
    }
    if matches!(kind, Kind::Summary { .. }) && text.trim().is_empty() {
        text = "Details".into();
        highlights.clear();
        mono.clear();
    }

    Prepared {
        kind,
        text: text.into(),
        highlights,
        mono,
        quote: block.q,
        folds: block.f.clone(),
    }
}

/// Drops the parts of `ranges` past `len`.
fn clip<T>(ranges: &mut Vec<(Range<usize>, T)>, len: usize) {
    ranges.retain_mut(|(range, _)| {
        range.end = range.end.min(len);
        range.start < range.end
    });
}

/// How a span differs from plain message text, or `None` when it does not.
fn span_style(span: &Span, theme: &Theme) -> Option<HighlightStyle> {
    let flags = span.flags();
    let by_kind = if flags & QUOTE2 != 0 {
        Some(theme.quote2)
    } else if flags & QUOTE1 != 0 {
        Some(theme.quote1)
    } else if flags & MUTED != 0 {
        Some(theme.text2)
    } else if flags & (BOLD | ITALIC) == BOLD | ITALIC {
        Some(theme.italic_bold)
    } else if flags & ITALIC != 0 {
        Some(theme.italic)
    } else if flags & BOLD != 0 {
        Some(theme.bold)
    } else {
        None
    };
    let color = span.color().and_then(parse_color).or(by_kind);
    let style = HighlightStyle {
        color,
        font_weight: (flags & BOLD != 0).then_some(FontWeight::BOLD),
        font_style: (flags & ITALIC != 0).then_some(FontStyle::Italic),
        background_color: (flags & CODE != 0).then_some(theme.darkbg),
        underline: (flags & (UNDERLINE | LINK) != 0).then_some(UnderlineStyle {
            thickness: px(1.),
            color: None,
            wavy: false,
        }),
        strikethrough: (flags & STRIKE != 0).then_some(StrikethroughStyle {
            thickness: px(1.),
            color: None,
        }),
        fade_out: None,
    };
    (style != HighlightStyle::default()).then_some(style)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::native::theme::Fonts;

    fn theme() -> Theme {
        Theme::default_dark(Fonts {
            ui: "Sans".into(),
            mono: "Mono".into(),
        })
    }

    fn block(k: &str, spans: &[(&str, u32)]) -> Block {
        Block {
            k: k.into(),
            s: spans
                .iter()
                .map(|(text, flags)| Span::Plain((*text).into(), *flags))
                .collect(),
            ..Default::default()
        }
    }

    #[test]
    fn spans_become_ranges() {
        let theme = theme();
        let prepared = prepare_block(
            &block(
                "p",
                &[("Hello ", 0), ("world", BOLD), ("", ITALIC), ("!", CODE)],
            ),
            &theme,
        );
        assert_eq!(prepared.text.as_ref(), "Hello world!");
        assert_eq!(prepared.highlights.len(), 2);
        assert_eq!(prepared.highlights[0].0, 6..11);
        assert_eq!(prepared.highlights[0].1.color, Some(theme.bold));
        assert_eq!(prepared.highlights[0].1.font_weight, Some(FontWeight::BOLD));
        assert_eq!(prepared.highlights[1].0, 11..12);
        assert_eq!(prepared.mono, vec![(11..12, SharedString::from("Mono"))]);
    }

    #[test]
    fn explicit_colors_win() {
        let theme = theme();
        let mut source = block("p", &[]);
        source.s = vec![Span::Colored("red".into(), ITALIC, "#ff0000".into())];
        let prepared = prepare_block(&source, &theme);
        assert_eq!(prepared.highlights[0].1.color, parse_color("#ff0000"));
        assert_eq!(prepared.highlights[0].1.font_style, Some(FontStyle::Italic));
    }

    #[test]
    fn code_blocks_lose_the_last_newline() {
        let mut source = block("code", &[("let a = 1;\n", CODE)]);
        source.t = "rust".into();
        let prepared = prepare_block(&source, &theme());
        assert_eq!(prepared.kind, Kind::Code("rust".into()));
        assert_eq!(prepared.text.as_ref(), "let a = 1;");
        assert_eq!(prepared.highlights[0].0, 0..10);
        assert_eq!(prepared.mono[0].0, 0..10);
    }

    #[test]
    fn summaries_and_items() {
        let mut summary = block("sum", &[]);
        summary.id = 3;
        summary.o = 1;
        let prepared = prepare_block(&summary, &theme());
        assert_eq!(prepared.kind, Kind::Summary { id: 3, open: true });
        assert_eq!(prepared.text.as_ref(), "Details");

        let mut item = block("li", &[("one", 0)]);
        item.l = 2;
        item.m = "1.".into();
        item.f = vec![3];
        let prepared = prepare_block(&item, &theme());
        assert_eq!(
            prepared.kind,
            Kind::Item {
                depth: 2,
                marker: "1.".into()
            }
        );
        assert_eq!(prepared.folds, vec![3]);
    }
}
