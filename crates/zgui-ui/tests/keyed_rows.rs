//! A list of keyed rows of different heights, driven through a real window.
//!
//! The rows are 20, 35, 50 and 65 px tall in turn, each with 3 px of margin above and below, and
//! the list estimates every row it has not built at 30 px. A 32 px slot sits above the rows inside
//! the scroll container, so the rows do not start at the top of the scrolled content.

mod desktop;

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use zgui::geom::{DevicePx, Point};
use zgui::prelude::*;
use zgui::reactive::{LocalStorage, RwSignal};
use zgui::view;
use zgui::view::{AnyView, NodeRef, ScrollBehavior, ScrollTarget};
use zgui_ui::virtualize::KeyedVirtualize;

use crate::desktop::stage::Stage;

const SHEET: &str = ".app { width: 400px; height: 600px; display: flex; flex-direction: column }
                     .port { height: 400px; flex: none; overflow-y: auto; overflow-x: hidden }
                     .slot { height: 32px; flex: none }
                     .rows { display: flex; flex-direction: column; flex: none }
                     .row { display: flex; flex-direction: column; flex: none }
                     .item { flex: none; margin: 3px 0 }";

/// How many rows beyond each edge of the port the list builds.
const OVERSCAN: usize = 3;

/// The height of the row `key`, without its margins.
fn height(key: i64) -> f32 {
    20.0 + key.rem_euclid(4) as f32 * 15.0
}

/// The height the list measures for the row `key`, margins included.
fn measured(key: i64) -> f32 {
    height(key) + 6.0
}

/// What a fixture reaches into the view with.
#[derive(Clone, Copy)]
struct Handles {
    keys: RwSignal<Vec<i64>, LocalStorage>,
    /// The row that is 100 px taller than its key says.
    tall: RwSignal<Option<i64>, LocalStorage>,
    seen: KeyedVirtualize<i64>,
    port: NodeRef,
}

/// The open list, the handles into it, the measured element of every row built so far, and how
/// many rows exist now.
struct Fixture {
    stage: Stage,
    handles: Handles,
    rows: Rc<RefCell<HashMap<i64, NodeRef>>>,
    live: Rc<Cell<i64>>,
}

impl Fixture {
    /// Opens a list of the rows `0..rows`, following its end when `sticky`.
    fn open(rows: i64, sticky: bool) -> Self {
        let slot: Rc<Cell<Option<Handles>>> = Rc::default();
        let built: Rc<RefCell<HashMap<i64, NodeRef>>> = Rc::default();
        let live = Rc::new(Cell::new(0_i64));
        let view = {
            let (slot, built, live) = (Rc::clone(&slot), Rc::clone(&built), Rc::clone(&live));
            move || {
                let keys = RwSignal::new_local((0..rows).collect::<Vec<i64>>());
                let tall = RwSignal::new_local(None::<i64>);
                let port = NodeRef::new();
                let content = NodeRef::new();
                let seen =
                    KeyedVirtualize::new(port, content, keys.into(), |_: &i64| 30.0, OVERSCAN);
                let seen = if sticky { seen.stick_to_end() } else { seen };
                slot.set(Some(Handles {
                    keys,
                    tall,
                    seen,
                    port,
                }));
                let shown = move || {
                    let window = seen.window();
                    keys.with(|keys| keys[window.indices()].to_vec())
                };
                let (built, live) = (Rc::clone(&built), Rc::clone(&live));
                AnyView::new(view! {
                    column(class = "app") {
                        scroll(class = "port", node_ref = port) {
                            box(class = "slot") {}
                            column(
                                class = "rows",
                                node_ref = content,
                                style:padding-top = move || Some(format!("{}px", seen.window().lead)),
                                style:padding-bottom = move || Some(format!("{}px", seen.window().trail))
                            ) {
                                for key in shown, key = |key: &i64| *key {
                                    Row(key = key, seen = seen, tall = tall, built = Rc::clone(&built), live = Rc::clone(&live))
                                }
                            }
                        }
                    }
                })
            }
        };
        let mut stage = Stage::open(SHEET, view);
        stage.settle();
        let handles = slot.get().expect("the view was built");
        Self {
            stage,
            handles,
            rows: built,
            live,
        }
    }

    /// Scrolls the port to `offset` CSS pixels at once, and runs the frames that asks for.
    fn scroll_to(&mut self, offset: f32) {
        self.handles.port.scroll_to(
            ScrollTarget::Offset(Point::new(DevicePx(0.0), DevicePx(offset))),
            ScrollBehavior::Instant,
        );
        self.stage.settle();
    }

    /// How far the port is scrolled.
    fn offset(&self) -> f32 {
        self.handles.port.scroll_position().offset.y.0
    }

    /// The top of the port, in the window.
    fn port_top(&self) -> f32 {
        self.handles
            .port
            .window_bounds()
            .expect("the port is laid out")
            .origin
            .y
            .0
    }

    /// Where the top and the bottom of the row `key` are in the window, while it is built.
    fn row(&self, key: i64) -> Option<(f32, f32)> {
        let node = *self.rows.borrow().get(&key)?;
        node.get_untracked()?;
        let rect = node.window_bounds()?;
        Some((rect.origin.y.0, rect.origin.y.0 + rect.size.height.0))
    }

    /// The first built row whose top is inside the port, and where its top is.
    fn first_visible(&self) -> (i64, f32) {
        let top = self.port_top();
        let window = self.handles.seen.window_untracked();
        self.handles
            .keys
            .get_untracked()
            .into_iter()
            .skip(window.first)
            .take(window.count)
            .find_map(|key| {
                let (at, _) = self.row(key)?;
                (at >= top).then_some((key, at))
            })
            .expect("a built row is inside the port")
    }
}

/// The row `key`, which records its measured element in `built` and counts itself in `live`.
#[zgui::component]
fn Row(
    key: i64,
    seen: KeyedVirtualize<i64>,
    tall: RwSignal<Option<i64>, LocalStorage>,
    built: Rc<RefCell<HashMap<i64, NodeRef>>>,
    live: Rc<Cell<i64>>,
) -> impl IntoView {
    let node = seen.measure(key);
    built.borrow_mut().insert(key, node);
    live.set(live.get() + 1);
    on_cleanup_local(move || live.set(live.get() - 1));
    let item = move || {
        let extra = if tall.get() == Some(key) { 100.0 } else { 0.0 };
        Some(format!("{}px", height(key) + extra))
    };
    view! {
        column(class = "row", node_ref = node) {
            box(class = "item", style:height = item) {}
        }
    }
}

#[test]
fn only_the_rows_in_the_port_and_the_overscan_are_built() {
    let mut fixture = Fixture::open(1_000, false);
    fixture.scroll_to(20_000.0);

    let window = fixture.handles.seen.window_untracked();
    assert_eq!(
        fixture.live.get(),
        window.count as i64,
        "every built row is in the window"
    );
    // The port is 400 px tall and the shortest row 26 px, so it shows sixteen rows at most.
    assert!(
        window.count <= 16 + 4 * OVERSCAN,
        "{} rows of a thousand are built",
        window.count
    );

    let keys = fixture.handles.keys.get_untracked();
    let (top, bottom) = (fixture.port_top(), fixture.port_top() + 400.0);
    let first = fixture
        .row(keys[window.first])
        .expect("the first row is built");
    let last = fixture
        .row(keys[window.end() - 1])
        .expect("the last row is built");
    assert!(
        first.0 <= top && last.1 >= bottom,
        "the built rows from {} to {} cover the port from {top} to {bottom}",
        first.0,
        last.1
    );
}

#[test]
fn built_rows_are_measured_and_their_heights_kept() {
    let mut fixture = Fixture::open(1_000, false);
    for step in 1..=20 {
        fixture.scroll_to(step as f32 * 300.0);
    }

    let window = fixture.handles.seen.window_untracked();
    assert!(window.first > 100, "the walk built two hundred rows");
    let measured_lead: f32 = (0..window.first as i64).map(measured).sum();
    assert!(
        (window.lead - measured_lead).abs() < 0.5,
        "the rows above the window count {} px, and they measured {measured_lead} px",
        window.lead
    );
    let estimated_trail = (1_000 - window.end()) as f32 * 30.0;
    assert!(
        (window.trail - estimated_trail).abs() < 0.5,
        "the rows below the window were never built, so they count at the estimate"
    );
}

#[test]
fn rows_inserted_above_the_port_leave_the_visible_rows_in_place() {
    let mut fixture = Fixture::open(1_000, false);
    fixture.scroll_to(5_000.0);
    let (key, at) = fixture.first_visible();
    let node = fixture.rows.borrow()[&key].get_untracked();

    fixture
        .handles
        .keys
        .update(|keys| keys.splice(0..0, -200..0).for_each(drop));
    fixture.stage.tick();
    assert_eq!(
        fixture.rows.borrow()[&key].get_untracked(),
        node,
        "the row at the top of the port was built again"
    );
    assert_eq!(
        fixture.row(key).map(|row| row.0),
        Some(at),
        "the frame that inserted the rows moved the row at the top of the port"
    );

    fixture.stage.settle();
    assert_eq!(fixture.row(key).map(|row| row.0), Some(at));
}

#[test]
fn rows_inserted_at_the_very_start_leave_the_visible_rows_in_place() {
    let mut fixture = Fixture::open(1_000, false);
    assert_eq!(fixture.offset(), 0.0);
    let (key, at) = fixture.first_visible();
    assert_eq!(key, 0);

    fixture
        .handles
        .keys
        .update(|keys| keys.splice(0..0, -40..0).for_each(drop));
    fixture.stage.tick();
    assert_eq!(
        fixture.row(key).map(|row| row.0),
        Some(at),
        "rows inserted while the port was at its start pushed the first row down"
    );
    fixture.stage.settle();
    assert_eq!(fixture.row(key).map(|row| row.0), Some(at));
}

#[test]
fn a_list_that_follows_its_end_stays_there_while_rows_arrive() {
    let mut fixture = Fixture::open(1_000, true);
    assert!(
        fixture
            .handles
            .port
            .scroll_position()
            .is_at_end_vertically()
    );
    let bottom = fixture.port_top() + 400.0;
    assert_eq!(fixture.row(999).map(|row| row.1), Some(bottom));
    assert!(
        fixture.live.get() < 40,
        "a list that opens at its end builds the rows at its end"
    );

    for next in 1_000..1_005 {
        fixture.handles.keys.update(|keys| keys.push(next));
        fixture.stage.tick();
        assert_eq!(
            fixture.row(next).map(|row| row.1),
            Some(bottom),
            "the frame that added row {next} did not show it at the bottom of the port"
        );
    }

    // A scroll towards the start lets go of the end.
    let offset = fixture.offset();
    fixture.scroll_to(offset - 200.0);
    fixture.handles.keys.update(|keys| keys.push(1_005));
    fixture.stage.settle();
    assert!(!fixture.handles.seen.is_following());
    assert!(
        (fixture.offset() - (offset - 200.0)).abs() < 0.5,
        "a row added below the port moved it"
    );
}

#[test]
fn rows_built_while_scrolling_are_measured_in_the_frame_that_builds_them() {
    let mut fixture = Fixture::open(1_000, true);
    let port = fixture
        .handles
        .port
        .window_bounds()
        .expect("the port is laid out");
    fixture.stage.move_to(Point::new(
        DevicePx(port.origin.x.0 + 100.0),
        DevicePx(port.origin.y.0 + 200.0),
    ));
    let start = fixture.offset();
    zgui_profile::counter::reset();
    for _ in 0..12 {
        fixture.stage.wheel(-3.0);
    }
    assert!(
        fixture.offset() < start - 1_000.0,
        "the wheel scrolled from {start} to {}",
        fixture.offset()
    );
    assert_eq!(
        zgui_profile::counter::get(zgui_profile::Counter::ObservationsTruncated),
        0,
        "a frame left the heights of the rows it built undelivered"
    );
}

#[test]
fn a_row_that_grows_above_the_port_leaves_the_visible_rows_in_place() {
    let mut fixture = Fixture::open(1_000, false);
    fixture.scroll_to(5_000.0);
    let (key, at) = fixture.first_visible();
    let window = fixture.handles.seen.window_untracked();
    let above = fixture.handles.keys.get_untracked()[window.first];
    assert!(
        fixture
            .row(above)
            .is_some_and(|row| row.1 <= fixture.port_top()),
        "the first built row is above the port"
    );

    fixture.handles.tall.set(Some(above));
    fixture.stage.tick();
    assert_eq!(
        fixture.row(key).map(|row| row.0),
        Some(at),
        "the frame that grew the row above the port moved the rows in it"
    );
    fixture.stage.settle();
    assert_eq!(fixture.row(key).map(|row| row.0), Some(at));
}
