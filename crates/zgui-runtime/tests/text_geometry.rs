//! Where an element's laid-out text is, as a view asks it through its node handle.
//!
//! The element here is a plain block with styled text runs inside, which is what an application
//! that keeps its own editing model renders. The fixed face makes one cluster eight device pixels
//! wide, so an offset and an x are the same fact twice.

mod support;

use zgui_geom::{Device, DevicePx, Point, Rect};
use zgui_view::{BuildCx, IntoView, NodeRef, TextAffinity, TextPosition, View};

/// The sheet the fixture is styled by. The padding keeps the text away from the window's corner.
const CSS: &str = "root { display: block; width: 400px; height: 300px; padding: 12px 20px }
                   box { display: block; width: 200px }
                   .chip { display: inline-block; width: auto }";

/// One cluster's advance in device pixels, from the fixed face at the initial font size.
const ADVANCE: f32 = 8.0;

/// A window with one block holding `ab` and a nested run `cd`.
fn scripted() -> (
    zgui_platform_headless::Harness<zgui_runtime::Runtime>,
    NodeRef,
) {
    let paragraph = NodeRef::new();
    let mut harness = support::app_with_text(CSS, move |cx: &mut BuildCx<'_>| {
        Box::new(
            zgui_elements::column()
                .class("root")
                .child(
                    zgui_elements::r#box()
                        .node_ref(paragraph)
                        .child(zgui_elements::text().child("ab"))
                        .child(zgui_elements::text().child("cd")),
                )
                .into_view()
                .build(cx),
        )
    });
    harness.settle(8);
    (harness, paragraph)
}

/// The first line of the window, on the device.
fn line(
    harness: &zgui_platform_headless::Harness<zgui_runtime::Runtime>,
) -> Rect<DevicePx, Device> {
    support::first_line_on_device(&harness.app().windows()[0])
}

#[test]
fn a_caret_rect_sits_after_the_runs_before_it() {
    let (harness, paragraph) = scripted();
    let line = line(&harness);
    let caret = paragraph
        .text_caret_rect(TextPosition::new(3, TextAffinity::Upstream))
        .expect("the paragraph has laid-out text");
    assert!(
        (caret.origin.x.0 - (line.origin.x.0 + 3.0 * ADVANCE)).abs() < 0.5,
        "offset 3 counts across both runs: {caret:?} against {line:?}"
    );
    assert!((caret.origin.y.0 - line.origin.y.0).abs() < 0.5);
    assert!(caret.size.height.0 > 0.0);
}

#[test]
fn a_point_lands_on_the_offset_under_it() {
    let (harness, paragraph) = scripted();
    let line = line(&harness);
    let point = Point::new(
        DevicePx(line.origin.x.0 + 3.0 * ADVANCE + 1.0),
        DevicePx(line.origin.y.0 + 2.0),
    );
    let position = paragraph.text_position_at(point).expect("a hit");
    assert_eq!(position.offset, 3);
    let past = Point::new(DevicePx(line.origin.x.0 + 100.0 * ADVANCE), point.y);
    assert_eq!(
        paragraph
            .text_position_at(past)
            .map(|position| position.offset),
        Some(4),
        "a point past the end lands at the end"
    );
}

#[test]
fn a_range_covers_its_clusters_on_each_line() {
    let (harness, paragraph) = scripted();
    let line = line(&harness);
    let rects = paragraph.text_range_rects(1..3);
    assert_eq!(rects.len(), 1);
    assert!((rects[0].origin.x.0 - (line.origin.x.0 + ADVANCE)).abs() < 0.5);
    assert!((rects[0].size.width.0 - 2.0 * ADVANCE).abs() < 0.5);
    assert_eq!(paragraph.text_line_rects().len(), 1);
}

#[test]
fn an_unbound_handle_answers_nothing() {
    let (_harness, _) = scripted();
    let loose = NodeRef::new();
    assert_eq!(
        loose.text_position_at(Point::new(DevicePx(1.0), DevicePx(1.0))),
        None
    );
    assert!(loose.text_range_rects(0..1).is_empty());
}

#[test]
fn text_inside_an_inline_block_is_not_counted() {
    let paragraph = NodeRef::new();
    let mut harness = support::app_with_text(CSS, move |cx: &mut BuildCx<'_>| {
        Box::new(
            zgui_elements::column()
                .class("root")
                .child(
                    zgui_elements::r#box()
                        .node_ref(paragraph)
                        .child(zgui_elements::text().child("ab"))
                        .child(zgui_elements::r#box().class("chip").child("XYZ"))
                        .child(zgui_elements::text().child("cd")),
                )
                .into_view()
                .build(cx),
        )
    });
    harness.settle(8);
    let lines = paragraph.text_line_rects();
    assert_eq!(lines.len(), 1);
    assert!(
        lines[0].size.width.0 >= 7.0 * ADVANCE - 0.5,
        "the line holds the inline block: {:?}",
        lines[0]
    );
    let past = Point::new(
        DevicePx(lines[0].origin.x.0 + 100.0 * ADVANCE),
        DevicePx(lines[0].origin.y.0 + 2.0),
    );
    assert_eq!(
        paragraph
            .text_position_at(past)
            .map(|position| position.offset),
        Some(4),
        "the text holds four bytes: the inline block's three are its own"
    );
}
