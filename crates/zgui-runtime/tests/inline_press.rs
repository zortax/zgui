//! A press over a nested inline box reaches that box's element.
//!
//! The fixed face advances eight pixels a character, so the span after `aa ` covers x 24 to 56 on
//! the first line.

mod support;

use std::cell::Cell;
use std::rc::Rc;

use zgui_geom::{CssPx, Point};
use zgui_platform::SurfaceEvent;
use zgui_view::{BuildCx, IntoView, View};
use zgui_vocab::{Modifiers, PointerAction, PointerEvent, Timestamp};

const CSS: &str = ":root { display: block; width: 400px; height: 300px }
                   .para { display: block }";

/// A pointer event on the first line at `x`.
fn at(action: PointerAction, x: f32) -> SurfaceEvent {
    SurfaceEvent::Pointer {
        action,
        event: PointerEvent::mouse(Point::new(CssPx(x), CssPx(4.0))),
        modifiers: Modifiers::NONE,
        timestamp: Timestamp::ORIGIN,
    }
}

/// A press on the span reaches the span and bubbles to the paragraph. A press beside it reaches
/// only the paragraph.
#[test]
fn a_press_on_a_nested_inline_box_reaches_its_element() {
    let span = Rc::new(Cell::new(0_u32));
    let para = Rc::new(Cell::new(0_u32));
    let (on_span, on_para) = (Rc::clone(&span), Rc::clone(&para));
    let mut app = support::app_with_text(CSS, move |cx: &mut BuildCx<'_>| {
        let (on_span, on_para) = (Rc::clone(&on_span), Rc::clone(&on_para));
        Box::new(
            zgui_elements::r#box()
                .class("para")
                .on(zgui_view::events::POINTER_DOWN, move |_| {
                    on_para.set(on_para.get() + 1);
                })
                .child(zgui_elements::text().child("aa "))
                .child(
                    zgui_elements::text()
                        .on(zgui_view::events::POINTER_DOWN, move |_| {
                            on_span.set(on_span.get() + 1);
                        })
                        .child("bbbb"),
                )
                .child(zgui_elements::text().child(" cc"))
                .into_view()
                .build(cx),
        ) as Box<dyn zgui_view::Anchor>
    });
    app.settle(8);

    for x in [40.0, 8.0] {
        app.deliver_to_first(at(PointerAction::Moved, x));
        app.deliver_to_first(at(PointerAction::Pressed, x));
        app.deliver_to_first(at(PointerAction::Released, x));
        app.settle(4);
    }
    assert_eq!(span.get(), 1, "the press on the span reached its element");
    assert_eq!(para.get(), 2, "both presses bubbled to the paragraph");
    app.shut_down();
}
