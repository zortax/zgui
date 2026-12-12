//! `scrollbar-color`, `scrollbar-width` and `scrollbar-gutter`.
//!
//! The engine defines these three properties for another target only, so its parser drops them.
//! A sheet and an inline style rename each one to a framework custom property before the engine
//! parses them (see [`renamed`](crate::values::renamed)), and a reader parses the custom
//! property's text here. The user-agent sheet registers
//! the width and the gutter as not inherited, as CSS defines them. The colour inherits.

use cssparser::{Parser, ParserInput, Token};

use crate::computed::style::ComputedStyle;
use crate::values::custom::Property;

/// `--zgui-scrollbar-color`, which `scrollbar-color` is renamed to.
pub static COLOR: Property = Property::new("zgui-scrollbar-color");
/// `--zgui-scrollbar-width`, which `scrollbar-width` is renamed to.
pub static WIDTH: Property = Property::new("zgui-scrollbar-width");
/// `--zgui-scrollbar-gutter`, which `scrollbar-gutter` is renamed to.
pub static GUTTER: Property = Property::new("zgui-scrollbar-gutter");

/// What `scrollbar-width` says.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ScrollbarWidth {
    /// The width the application states for its bars.
    #[default]
    Auto,
    /// The thin width the application states for its bars.
    Thin,
    /// No bars and no gutter. The box still scrolls.
    None,
}

impl ScrollbarWidth {
    /// The value on `style`. An unknown value is `auto`, as a declaration the engine drops would be.
    pub fn of(style: &ComputedStyle) -> Self {
        match WIDTH.text(style).map(str::trim) {
            Some(text) if text.eq_ignore_ascii_case("thin") => Self::Thin,
            Some(text) if text.eq_ignore_ascii_case("none") => Self::None,
            _ => Self::Auto,
        }
    }
}

/// What `scrollbar-gutter` says.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ScrollbarGutter {
    /// A gutter only while the content overflows, or always for `overflow: scroll`.
    #[default]
    Auto,
    /// A gutter on the end edge whenever the box is a scroll container.
    Stable,
    /// A gutter on both edges whenever the box is a scroll container.
    BothEdges,
}

impl ScrollbarGutter {
    /// The value on `style`. An unknown value is `auto`.
    pub fn of(style: &ComputedStyle) -> Self {
        let Some(text) = GUTTER.text(style) else {
            return Self::Auto;
        };
        let mut words = text.split_ascii_whitespace();
        let (first, second, rest) = (words.next(), words.next(), words.next());
        let is = |word: Option<&str>, keyword: &str| {
            word.is_some_and(|word| word.eq_ignore_ascii_case(keyword))
        };
        match (first, second, rest) {
            (Some(_), None, None) if is(first, "stable") => Self::Stable,
            (Some(_), Some(_), None)
                if (is(first, "stable") && is(second, "both-edges"))
                    || (is(first, "both-edges") && is(second, "stable")) =>
            {
                Self::BothEdges
            }
            _ => Self::Auto,
        }
    }
}

/// What `scrollbar-color` says: the thumb's colour and the track's, or nothing for `auto`.
///
/// `None` for `auto`, for an undeclared property, and for text that is not two colours.
pub fn color(style: &ComputedStyle) -> Option<(zgui_color::Color, zgui_color::Color)> {
    let text = COLOR.text(style)?.trim();
    if text.eq_ignore_ascii_case("auto") {
        return None;
    }
    let (thumb, track) = two_colors(text)?;
    Some((
        crate::values::custom::color_text(style, thumb)?,
        crate::values::custom::color_text(style, track)?,
    ))
}

/// `text` split into its two top-level component values.
fn two_colors(text: &str) -> Option<(&str, &str)> {
    let mut input = ParserInput::new(text);
    let mut parser = Parser::new(&mut input);
    let mut ends = Vec::new();
    while !parser.is_exhausted() {
        let start = parser.position().byte_index();
        match parser.next().ok()?.clone() {
            Token::Function(_) | Token::ParenthesisBlock => {
                let _ = parser.parse_nested_block(|nested| {
                    while nested.next().is_ok() {}
                    Ok::<(), cssparser::ParseError<'_, ()>>(())
                });
            }
            _ => {}
        }
        ends.push((start, parser.position().byte_index()));
    }
    match ends.as_slice() {
        [first, second] => Some((
            text[first.0..first.1].trim(),
            text[second.0..second.1].trim(),
        )),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::two_colors;

    #[test]
    fn two_colours_split_at_the_top_level() {
        assert_eq!(
            two_colors("rgb(1, 2, 3) #fff"),
            Some(("rgb(1, 2, 3)", "#fff"))
        );
        assert_eq!(two_colors("red"), None);
        assert_eq!(two_colors("red blue green"), None);
    }
}
