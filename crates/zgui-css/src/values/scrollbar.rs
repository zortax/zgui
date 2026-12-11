//! `scrollbar-color`, `scrollbar-width` and `scrollbar-gutter`.
//!
//! The engine defines these three properties for another target only, so its parser drops them.
//! A sheet and an inline style rename each one to a framework custom property before the engine
//! parses them, and a reader parses the custom property's text here. The user-agent sheet registers
//! the width and the gutter as not inherited, as CSS defines them. The colour inherits.

use std::borrow::Cow;

use cssparser::{Parser, ParserInput, Token};

use crate::computed::style::ComputedStyle;
use crate::values::custom::Property;

/// `--zgui-scrollbar-color`, which `scrollbar-color` is renamed to.
pub static COLOR: Property = Property::new("zgui-scrollbar-color");
/// `--zgui-scrollbar-width`, which `scrollbar-width` is renamed to.
pub static WIDTH: Property = Property::new("zgui-scrollbar-width");
/// `--zgui-scrollbar-gutter`, which `scrollbar-gutter` is renamed to.
pub static GUTTER: Property = Property::new("zgui-scrollbar-gutter");

/// Each standard name, with the custom property it is renamed to.
const RENAMED: [(&str, &str); 3] = [
    ("scrollbar-color", "--zgui-scrollbar-color"),
    ("scrollbar-width", "--zgui-scrollbar-width"),
    ("scrollbar-gutter", "--zgui-scrollbar-gutter"),
];

/// The name the engine parses for the property `name`: the custom property for a scrollbar
/// property, and `name` itself for every other one.
pub fn renamed(name: &str) -> &str {
    RENAMED
        .iter()
        .find(|(from, _)| from.eq_ignore_ascii_case(name))
        .map_or(name, |(_, to)| to)
}

/// `css` with every scrollbar property name in a declaration renamed to its custom property.
///
/// Only a name at the start of a declaration, followed by a colon, is renamed. Strings, comments,
/// selectors and values stay as they are. A sheet that names no scrollbar property is returned as
/// it is, without a parse.
pub fn rename_declarations(css: &str) -> Cow<'_, str> {
    if !mentions_scrollbar(css) {
        return Cow::Borrowed(css);
    }
    let mut input = ParserInput::new(css);
    let mut parser = Parser::new(&mut input);
    let mut names = Vec::new();
    collect(&mut parser, true, &mut names);
    if names.is_empty() {
        return Cow::Borrowed(css);
    }
    let mut out = String::with_capacity(css.len() + names.len() * 8);
    let mut at = 0;
    for (start, end, to) in names {
        out.push_str(&css[at..start]);
        out.push_str(to);
        at = end;
    }
    out.push_str(&css[at..]);
    Cow::Owned(out)
}

/// Whether `css` contains `scrollbar-` in any case: the cheap test before a parse.
fn mentions_scrollbar(css: &str) -> bool {
    const NEEDLE: &[u8] = b"scrollbar-";
    css.as_bytes()
        .windows(NEEDLE.len())
        .any(|window| window.eq_ignore_ascii_case(NEEDLE))
}

/// Records the byte range of each scrollbar property name that starts a declaration in `parser`.
///
/// `declarations` is whether a declaration can start here: at the top level and in a `{}` block.
fn collect<'i>(
    parser: &mut Parser<'i, '_>,
    declarations: bool,
    names: &mut Vec<(usize, usize, &'static str)>,
) {
    let mut starts = declarations;
    loop {
        let start = parser.position().byte_index();
        let token = match parser.next_including_whitespace_and_comments() {
            Ok(token) => token.clone(),
            Err(_) => return,
        };
        match token {
            Token::WhiteSpace(_) | Token::Comment(_) => {}
            Token::Semicolon => starts = declarations,
            Token::Ident(name) if starts => {
                let end = parser.position().byte_index();
                if let Some((_, to)) = RENAMED
                    .iter()
                    .find(|(from, _)| from.eq_ignore_ascii_case(&name))
                    && followed_by_colon(parser)
                {
                    names.push((start, end, to));
                }
                starts = false;
            }
            Token::CurlyBracketBlock => {
                let _ = parser.parse_nested_block(|nested| {
                    collect(nested, true, names);
                    Ok::<(), cssparser::ParseError<'i, ()>>(())
                });
                starts = declarations;
            }
            Token::ParenthesisBlock | Token::SquareBracketBlock | Token::Function(_) => {
                let _ = parser.parse_nested_block(|nested| {
                    collect(nested, false, names);
                    Ok::<(), cssparser::ParseError<'i, ()>>(())
                });
                starts = false;
            }
            _ => starts = false,
        }
    }
}

/// Whether the next token that is not white space or a comment is a colon. Consumes nothing.
fn followed_by_colon(parser: &mut Parser<'_, '_>) -> bool {
    let state = parser.state();
    let colon = loop {
        match parser.next_including_whitespace_and_comments() {
            Ok(Token::WhiteSpace(_) | Token::Comment(_)) => {}
            Ok(Token::Colon) => break true,
            _ => break false,
        }
    };
    parser.reset(&state);
    colon
}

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
    use super::{rename_declarations, renamed, two_colors};

    #[test]
    fn a_declaration_name_is_renamed_and_nothing_else_is() {
        let css = r#".a { scrollbar-width: thin; color: red }
            .b { content: "scrollbar-width: x"; /* scrollbar-color: a */ SCROLLBAR-COLOR : red blue }
            @media (width > 1px) { .c { scrollbar-gutter: stable } }
            .d { width: var(--x, scrollbar-width) }"#;
        let renamed = rename_declarations(css);
        assert_eq!(
            renamed,
            r#".a { --zgui-scrollbar-width: thin; color: red }
            .b { content: "scrollbar-width: x"; /* scrollbar-color: a */ --zgui-scrollbar-color : red blue }
            @media (width > 1px) { .c { --zgui-scrollbar-gutter: stable } }
            .d { width: var(--x, scrollbar-width) }"#
        );
    }

    #[test]
    fn a_sheet_without_the_names_is_borrowed() {
        assert!(matches!(
            rename_declarations(".a { color: red }"),
            std::borrow::Cow::Borrowed(_)
        ));
    }

    #[test]
    fn one_name_maps_to_its_custom_property() {
        assert_eq!(renamed("Scrollbar-Width"), "--zgui-scrollbar-width");
        assert_eq!(renamed("color"), "color");
    }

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
