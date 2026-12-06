//! The read-extent expansion over a damage set cut to the surface: a blurred surface whose source
//! region runs past the window's edge settles instead of absorbing that region on every pass.

mod support;

use support::{Element, Harness};
use zgui_geom::{Device, Point, Rect, Size};

/// A rectangle in device pixels.
fn rect(x: i32, y: i32, width: i32, height: i32) -> Rect<i32, Device> {
    Rect::new(Point::new(x, y), Size::new(width, height))
}

#[test]
fn a_backdrop_blur_at_the_surface_edge_settles_inside_the_bound() {
    let mut harness = Harness::sized(
        Element::new("root").children(vec![Element::new("bar"), Element::new("page")]),
        "root { display: block; width: 400px; height: 400px }
         bar { display: block; height: 40px; backdrop-filter: blur(10px) }
         page { display: block; height: 360px; background: #eee }",
        400.0,
        400.0,
    );
    harness.paint_everything();
    harness.clear_damage();
    harness.damage.set_bound(Some(rect(0, 0, 400, 400)));
    harness.damage.absorb(rect(10, 10, 20, 20));
    let expansion = harness.expand();
    assert_eq!(expansion.absorbed, 1, "the bar's source was absorbed once");
    assert!(
        !expansion.escalated,
        "a source cut to the surface settles without a full redraw"
    );
    assert!(!harness.damage.is_full());
}
