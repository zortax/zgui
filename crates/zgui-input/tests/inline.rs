//! A nested inline element inside a paragraph is under the pointer over its part of a line.
//!
//! A link inside running text has no fragment of its own size: the paragraph's lines paint it.
//! The chain of a press over the link's words still has to start at the link, so a handler on the
//! link fires and `:hover` matches it, while a press over the rest of the line reaches the
//! paragraph.

mod support;

use support::{Element, Fixture, Session};
use zgui_geom::{DevicePx, Point};

/// `Read the plan today`, with `plan` a link, in an 8px-per-character face.
fn paragraph() -> Fixture {
    Fixture::new(
        Element::new("root").children(vec![Element::new("para").children(vec![
            Element::text("Read the "),
            Element::new("link").children(vec![
                Element::text("pl"),
                Element::new("mark").children(vec![Element::text("an")]),
            ]),
            Element::text(" today"),
        ])]),
        "root { display: block; width: 400px }
         para { display: block }
         link, mark { display: inline }",
    )
}

/// The point `chars` characters into the first line, halfway down it.
fn at_char(fixture: &Fixture, chars: f32) -> Point<DevicePx, zgui_geom::Device> {
    let para = fixture.centre_of("para");
    Point::new(DevicePx(chars * 8.0 + 4.0), para.y)
}

#[test]
fn a_press_on_a_links_words_starts_its_chain_at_the_link() {
    let mut session = Session::new(paragraph());
    let point = at_char(&session.fixture, 9.0);
    let path = session.pointer_at(point, zgui_vocab::PointerAction::Moved);
    assert_eq!(
        path.last().copied(),
        Some(session.fixture.key("link")),
        "the link's first character is the link: {path:?}"
    );
}

#[test]
fn the_innermost_inline_element_takes_the_point() {
    let mut session = Session::new(paragraph());
    let point = at_char(&session.fixture, 11.0);
    let path = session.pointer_at(point, zgui_vocab::PointerAction::Moved);
    assert_eq!(path.last().copied(), Some(session.fixture.key("mark")));
    assert!(path.contains(&session.fixture.key("link")));
}

#[test]
fn the_rest_of_the_line_is_the_paragraph() {
    let mut session = Session::new(paragraph());
    let point = at_char(&session.fixture, 2.0);
    let path = session.pointer_at(point, zgui_vocab::PointerAction::Moved);
    assert_eq!(path.last().copied(), Some(session.fixture.key("para")));
    let point = at_char(&session.fixture, 16.0);
    let path = session.pointer_at(point, zgui_vocab::PointerAction::Moved);
    assert_eq!(path.last().copied(), Some(session.fixture.key("para")));
}
