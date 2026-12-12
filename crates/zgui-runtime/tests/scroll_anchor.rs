//! Scroll anchoring: rows inserted or grown above the scrollport leave the visible rows in place.
//!
//! The list is scrolled away from its start, then the content above the scrollport changes. The
//! row that was at the top of the scrollport has to be drawn at the same place afterwards, in the
//! frame that made the change.

mod support;

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use zgui_geom::{DevicePx, Point};
use zgui_reactive::RwSignal;
use zgui_reactive::prelude::{Get, Update};
use zgui_view::{BuildCx, IntoView, ScrollBehavior, ScrollTarget, View, ViewHost};

/// A list of 20px rows in a 200px scrollport, a taller row, and a list that opts out.
const CSS: &str = "
root { display: block; width: 400px; height: 300px }
.list { display: block; width: 400px; height: 200px; overflow-y: auto }
.still { overflow-anchor: none }
.row { display: block; height: 20px }
.tall { height: 60px }
";

/// The application under test.
type Harness = zgui_platform_headless::Harness<zgui_runtime::Runtime>;

/// The rows signal the view made, handed out of the build closure.
type Rows = Rc<RefCell<Option<RwSignal<Vec<i32>, zgui_reactive::LocalStorage>>>>;

/// A list of rows 0 to 39 with the classes in `class`. Row 3 is tall when its key is negative.
fn listing(class: &'static str) -> (Harness, Rows) {
    let slot: Rows = Rc::default();
    let handed = Rc::clone(&slot);
    let harness = support::app_with_text(CSS, move |cx: &mut BuildCx<'_>| {
        let rows = RwSignal::new_local((0..40).collect::<Vec<i32>>());
        *handed.borrow_mut() = Some(rows);
        let list = zgui_elements::column()
            .class(class)
            .child(zgui_view::For::new(
                move || rows.get(),
                |n: &i32| *n,
                |n: i32| {
                    let row = zgui_elements::column().class("row");
                    let row = if n == -3 { row.class("tall") } else { row };
                    zgui_view::AnyView::new(row.child(format!("{n}")))
                },
            ));
        Box::new(
            zgui_elements::column()
                .class("root")
                .child(list)
                .into_view()
                .build(cx),
        )
    });
    (harness, slot)
}

/// The scroll container's element.
fn list(harness: &Harness) -> zgui_dom::NodeKey {
    let window = harness.app().windows().first().expect("a window");
    let layout = window.layout().borrow();
    layout
        .keys()
        .into_iter()
        .find(|key| zgui_layout::scroll_region::region_of(&layout, *key).is_some())
        .and_then(|key| layout.node(key).source)
        .expect("the list scrolls")
}

/// How far the list is scrolled down.
fn scrolled(harness: &Harness) -> f32 {
    let window = harness.app().windows().first().expect("a window");
    window.scroll().borrow().offset_of(list(harness)).y.0
}

/// Scrolls the list to `y`.
fn scroll_to(harness: &mut Harness, y: f32, behavior: ScrollBehavior) {
    let list = list(harness);
    harness.app().windows()[0].host().scroll_to(
        zgui_view_dom::id::to_view(list),
        ScrollTarget::Offset(Point::new(DevicePx(0.0), DevicePx(y))),
        behavior,
    );
}

/// Runs the frames that settle the window, then reports the offset.
fn settled(harness: &mut Harness) -> f32 {
    harness.settle(8);
    scrolled(harness)
}

#[test]
fn rows_inserted_above_the_scrollport_leave_the_visible_rows_in_place() {
    let (mut harness, rows) = listing("list");
    harness.settle(8);
    scroll_to(&mut harness, 300.0, ScrollBehavior::Instant);
    assert_eq!(settled(&mut harness), 300.0);

    let rows = rows.borrow().expect("the view was built");
    rows.update(|rows| rows.splice(0..0, -20..-10).for_each(drop));
    harness.pump();
    assert_eq!(
        scrolled(&harness),
        500.0,
        "the frame that laid out the ten new rows did not move the offset by their height"
    );
    assert_eq!(settled(&mut harness), 500.0);
}

#[test]
fn a_row_that_grows_above_the_scrollport_leaves_the_visible_rows_in_place() {
    let (mut harness, rows) = listing("list");
    harness.settle(8);
    scroll_to(&mut harness, 300.0, ScrollBehavior::Instant);
    assert_eq!(settled(&mut harness), 300.0);

    // Row 3 is replaced by a row 40px taller.
    let rows = rows.borrow().expect("the view was built");
    rows.update(|rows| rows[3] = -3);
    assert_eq!(settled(&mut harness), 340.0);
}

#[test]
fn a_list_at_its_start_is_pushed_down_by_rows_inserted_above() {
    let (mut harness, rows) = listing("list");
    harness.settle(8);
    let rows = rows.borrow().expect("the view was built");
    rows.update(|rows| rows.splice(0..0, -20..-10).for_each(drop));
    assert_eq!(settled(&mut harness), 0.0);
}

#[test]
fn a_list_that_opts_out_keeps_its_offset() {
    let (mut harness, rows) = listing("list still");
    harness.settle(8);
    scroll_to(&mut harness, 300.0, ScrollBehavior::Instant);
    assert_eq!(settled(&mut harness), 300.0);

    let rows = rows.borrow().expect("the view was built");
    rows.update(|rows| rows.splice(0..0, -20..-10).for_each(drop));
    assert_eq!(settled(&mut harness), 300.0);
}

#[test]
fn a_smooth_scroll_under_way_lands_on_the_content_it_was_heading_for() {
    let (mut harness, rows) = listing("list");
    harness.settle(8);
    scroll_to(&mut harness, 300.0, ScrollBehavior::Instant);
    assert_eq!(settled(&mut harness), 300.0);

    scroll_to(&mut harness, 400.0, ScrollBehavior::Smooth);
    harness.pump();
    harness.advance(Duration::from_millis(40));
    harness.pump();
    let partway = scrolled(&harness);
    assert!(partway > 300.0 && partway < 400.0, "{partway}");

    let rows = rows.borrow().expect("the view was built");
    rows.update(|rows| rows.splice(0..0, -20..-10).for_each(drop));
    for _ in 0..20 {
        harness.advance(Duration::from_millis(20));
        harness.pump();
    }
    assert_eq!(settled(&mut harness), 600.0);
}
