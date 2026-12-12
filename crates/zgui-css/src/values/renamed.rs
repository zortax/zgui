//! The standard properties the engine does not parse, renamed to framework custom properties.
//!
//! The engine defines these properties for another target only, so its parser drops a declaration
//! that uses one. A sheet and an inline style rename each name to a custom property before the
//! engine parses them, and a reader parses the custom property's text. The user-agent sheet
//! registers each one that CSS does not inherit as not inherited.
//!
//! | Property | Read in |
//! |---|---|
//! | `scrollbar-color`, `scrollbar-width`, `scrollbar-gutter` | [`scrollbar`](crate::values::scrollbar) |
//! | `overflow-anchor` | scroll anchoring, in layout |

use std::borrow::Cow;

use cssparser::{Parser, ParserInput, Token};

/// Each standard name, with the custom property it is renamed to.
const RENAMED: [(&str, &str); 4] = [
    ("scrollbar-color", "--zgui-scrollbar-color"),
    ("scrollbar-width", "--zgui-scrollbar-width"),
    ("scrollbar-gutter", "--zgui-scrollbar-gutter"),
    ("overflow-anchor", "--zgui-overflow-anchor"),
];

/// The start of every renamed name, for the cheap test before a parse.
const NEEDLES: [&[u8]; 2] = [b"scrollbar-", b"overflow-anchor"];

/// The name the engine parses for the property `name`: the custom property for a renamed
/// property, and `name` itself for every other one.
pub fn renamed(name: &str) -> &str {
    RENAMED
        .iter()
        .find(|(from, _)| from.eq_ignore_ascii_case(name))
        .map_or(name, |(_, to)| to)
}

/// `css` with every renamed property name in a declaration renamed to its custom property.
///
/// Only a name at the start of a declaration, followed by a colon, is renamed. Strings, comments,
/// selectors and values stay as they are. A sheet that names no renamed property is returned as
/// it is, without a parse.
pub fn rename_declarations(css: &str) -> Cow<'_, str> {
    if !mentions_renamed(css) {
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

/// Whether `css` contains the start of a renamed name in any case: the cheap test before a parse.
fn mentions_renamed(css: &str) -> bool {
    NEEDLES.iter().any(|needle| {
        css.as_bytes()
            .windows(needle.len())
            .any(|window| window.eq_ignore_ascii_case(needle))
    })
}

/// Records the byte range of each renamed property name that starts a declaration in `parser`.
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

#[cfg(test)]
mod tests {
    use super::{rename_declarations, renamed};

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
    fn overflow_anchor_is_renamed() {
        assert_eq!(
            rename_declarations(".a { overflow-anchor: none }"),
            ".a { --zgui-overflow-anchor: none }"
        );
        assert_eq!(renamed("overflow-anchor"), "--zgui-overflow-anchor");
    }
}
