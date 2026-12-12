//! A scroll viewport watch: the offset and the scrollport of a container, without its content
//! extent.
//!
//! A view that builds the content it scrolls from what is in view reads the offset and the
//! scrollport, and produces the content extent. Content that only grows or shrinks, by that view
//! or by anything else in it, delivers nothing to the watch, so it costs the frame no pass.

mod support;

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use zgui_geom::{DevicePx, Point};
use zgui_reactive::prelude::{Get, Set};
use zgui_reactive::{RenderEffect, RwSignal};
use zgui_view::{
    BuildCx, IntoView, NodeRef, ScrollBehavior, ScrollPosition, ScrollTarget, ScrollViewport, View,
    ViewHost,
};

/// A list of 20px rows in a 200px scrollport.
const CSS: &str = "
root { display: block; width: 400px; height: 300px }
.list { display: block; width: 400px; height: 200px; overflow-y: auto }
.row { display: block; height: 20px }
";

/// The application under test.
type Harness = zgui_platform_headless::Harness<zgui_runtime::Runtime>;

/// What the view hands out of its build closure.
#[derive(Default)]
struct Probe {
    rows: Cell<Option<RwSignal<usize, zgui_reactive::LocalStorage>>>,
    list: Cell<Option<NodeRef>>,
    viewports: RefCell<Vec<ScrollViewport>>,
    positions: RefCell<Vec<ScrollPosition>>,
}

/// Fifteen rows in the list, already more than it shows, watched for its viewport and, with `position`, for its whole position.
fn listing(position: bool) -> (Harness, Rc<Probe>) {
    let probe = Rc::new(Probe::default());
    let handed = Rc::clone(&probe);
    let harness = support::app(CSS, move |cx: &mut BuildCx<'_>| {
        let rows = RwSignal::new_local(15_usize);
        let list = NodeRef::new();
        handed.rows.set(Some(rows));
        handed.list.set(Some(list));
        let viewport = list.observe_scroll_viewport();
        let seen = Rc::clone(&handed);
        core::mem::forget(RenderEffect::new(move |_| {
            let value = viewport.get();
            if value.scrollport.height.0 > 0.0 {
                seen.viewports.borrow_mut().push(value);
            }
        }));
        if position {
            let whole = list.observe_scroll();
            let seen = Rc::clone(&handed);
            core::mem::forget(RenderEffect::new(move |_| {
                let value = whole.get();
                if value.scrollport.height.0 > 0.0 {
                    seen.positions.borrow_mut().push(value);
                }
            }));
        }
        Box::new(
            zgui_elements::column()
                .class("root")
                .child(zgui_elements::column().class("list").node_ref(list).child(
                    zgui_view::For::new(
                        move || (0..rows.get()).collect::<Vec<_>>(),
                        |n: &usize| *n,
                        |_| zgui_view::AnyView::new(zgui_elements::column().class("row")),
                    ),
                ))
                .into_view()
                .build(cx),
        )
    });
    (harness, probe)
}

/// Scrolls the list to `y` from outside a frame.
fn scroll_list_to(harness: &Harness, probe: &Probe, y: f32) {
    let window = harness.app().windows().first().expect("a window");
    let list = probe.list.get().expect("the list was built");
    window.host().scroll_to(
        list.get().expect("the list is mounted"),
        ScrollTarget::Offset(Point::new(DevicePx(0.0), DevicePx(y))),
        ScrollBehavior::Instant,
    );
}

#[test]
fn content_that_grows_delivers_nothing_to_a_viewport_watch() {
    zgui_reactive::install().ok();
    let (mut harness, probe) = listing(false);
    harness.settle(8);
    assert_eq!(
        probe.viewports.borrow().len(),
        1,
        "the first viewport arrives"
    );
    assert_eq!(probe.viewports.borrow()[0].scrollport.height.0, 200.0);

    probe.rows.get().expect("the rows").set(40);
    harness.settle(8);
    assert_eq!(
        probe.viewports.borrow().len(),
        1,
        "the content grew under an unchanged viewport, and the watch was told: {:?}",
        probe.viewports.borrow()
    );

    scroll_list_to(&harness, &probe, 100.0);
    harness.settle(8);
    let viewports = probe.viewports.borrow();
    assert_eq!(viewports.len(), 2, "a scroll moves the viewport");
    assert_eq!(viewports[1].offset.y.0, 100.0);
    harness.shut_down();
}

#[test]
fn a_position_watch_on_the_same_node_still_sees_the_content_grow() {
    zgui_reactive::install().ok();
    let (mut harness, probe) = listing(true);
    harness.settle(8);
    probe.rows.get().expect("the rows").set(40);
    harness.settle(8);

    let positions = probe.positions.borrow();
    let last = positions.last().expect("the position arrives");
    assert_eq!(last.content_size.height.0, 800.0);
    assert_eq!(
        probe.viewports.borrow().len(),
        1,
        "the position watch measured the content extent, and the viewport watch was told"
    );
    drop(positions);
    harness.shut_down();
}
