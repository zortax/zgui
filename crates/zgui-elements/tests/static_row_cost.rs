//! What one static row costs the view layer: nodes, live blocks and allocations.
//!
//! The row holds 11 elements and 5 texts, and no reactive hole, handler or signal. A counting
//! allocator charges each allocation on the test's own thread. The test builds [`N`] rows, mounts
//! them under one root and divides by [`N`].
//!
//! The limits are a ratchet: they hold what the view layer costs now, and a change that lowers a
//! cost lowers its limit. The table prints when `ZGUI_ROW_COST` is set:
//!
//! ```text
//! ZGUI_ROW_COST=1 cargo test --release -p zgui-elements --test static_row_cost -- --nocapture
//! ```

extern crate zgui_elements as zgui;

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::rc::Rc;

use zgui_reactive::{Mounted, install};
use zgui_view::prelude::*;
use zgui_view::stub::{StubDom, StubHost};
use zgui_view::{Anchor, BuildCxOwned, DocumentId, DomHandle, ElementName, HostHandle, View};
use zgui_view_macro::view;

/// Rows per measurement.
const N: usize = 500;

/// The elements and texts of one row.
const ROW_CONTENT_NODES: f64 = 16.0;

thread_local! {
    /// Blocks this thread holds.
    static LIVE_BLOCKS: Cell<i64> = const { Cell::new(0) };
    /// Allocations this thread made.
    static ALLOCS: Cell<i64> = const { Cell::new(0) };
}

/// Counts what the current thread allocates.
struct Counting;

// SAFETY: every call goes to `System` with the caller's layout.
#[allow(unsafe_code)]
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let _ = LIVE_BLOCKS.try_with(|b| b.set(b.get() + 1));
        let _ = ALLOCS.try_with(|b| b.set(b.get() + 1));
        // SAFETY: the caller's contract.
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        let _ = LIVE_BLOCKS.try_with(|b| b.set(b.get() - 1));
        // SAFETY: the caller's contract.
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let _ = ALLOCS.try_with(|b| b.set(b.get() + 1));
        // SAFETY: the caller's contract.
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

/// One order row, as the mount probe and the benchmark application write it.
fn order_row(index: usize) -> impl IntoView {
    view! {
        row(class = "order") {
            row(class = "col col-order") {{format!("#{}", 10_200 + index)}}
            row(class = "col col-customer") {
                row(class = "avatar", style:background-color = format!("#{:06x}", index * 4099 % 0xff_ff_ff)) {
                    {"OS"}
                }
                text(class = "customer") {{format!("Customer {index}")}}
            }
            row(class = "col col-status") {
                row(class = "pill paid") {{"Paid"}}
            }
            row(class = "col col-progress") {
                box(class = "progress") {
                    box(class = "progress__fill", style:width = format!("{}%", index % 101))
                }
            }
            row(class = "col col-amount") {{format!("${}.{:02}", index, index % 100)}}
        }
    }
}

/// What one row costs.
struct Cost {
    /// Stub nodes the row makes.
    nodes: f64,
    /// Blocks the mounted row holds.
    blocks: f64,
    /// Allocations to build and mount the row.
    build_allocs: f64,
    /// Allocations to unmount and drop the row.
    unmount_allocs: f64,
}

/// Builds, mounts, unmounts and drops [`N`] rows and returns the cost of one.
fn measure() -> Cost {
    install().ok();
    let backend = Rc::new(StubDom::new(DocumentId::FIRST));
    let dom = DomHandle::from_rc(backend.clone());
    let host = HostHandle::new(StubHost::default());
    let window = Mounted::new();
    window.with(|| zgui_view::provide_host(host.clone()));
    let cx = BuildCxOwned::new(dom.clone(), host, window.owner().clone(), DocumentId::FIRST);
    let root = dom.create_element(ElementName::new("root"));

    // One row first, so state the thread makes once is not charged to the rows.
    let mut warm = window.with(|| order_row(N).into_view().build(&mut cx.cx()));
    warm.mount(&dom, root, None);

    let mut kept = Vec::with_capacity(N);
    let nodes = backend.node_count();
    let blocks = LIVE_BLOCKS.with(Cell::get);
    let allocs = ALLOCS.with(Cell::get);
    for index in 0..N {
        let mut row = window.with(|| order_row(index).into_view().build(&mut cx.cx()));
        row.mount(&dom, root, None);
        kept.push(row);
    }
    let per_row = |count: i64| count as f64 / N as f64;
    let cost_nodes = (backend.node_count() - nodes) as f64 / N as f64;
    let cost_blocks = per_row(LIVE_BLOCKS.with(Cell::get) - blocks);
    let build_allocs = per_row(ALLOCS.with(Cell::get) - allocs);

    let allocs = ALLOCS.with(Cell::get);
    for mut row in kept {
        row.unmount(&dom);
    }
    let unmount_allocs = per_row(ALLOCS.with(Cell::get) - allocs);

    warm.unmount(&dom);
    drop(warm);
    window.unmount();
    Cost {
        nodes: cost_nodes,
        blocks: cost_blocks,
        build_allocs,
        unmount_allocs,
    }
}

#[test]
fn a_static_row_stays_inside_its_cost_limits() {
    let cost = measure();
    if std::env::var_os("ZGUI_ROW_COST").is_some() {
        println!(
            "static row: {:.1} nodes ({:.1} beyond its content), {:.1} live blocks, {:.1} allocations to build, {:.1} to unmount",
            cost.nodes,
            cost.nodes - ROW_CONTENT_NODES,
            cost.blocks,
            cost.build_allocs,
            cost.unmount_allocs,
        );
    }
    assert!(cost.nodes <= NODES, "{} nodes per row", cost.nodes);
    assert!(cost.blocks <= BLOCKS, "{} live blocks per row", cost.blocks);
    assert!(
        cost.build_allocs <= BUILD_ALLOCS,
        "{} allocations to build a row",
        cost.build_allocs
    );
    assert!(
        cost.unmount_allocs <= UNMOUNT_ALLOCS,
        "{} allocations to unmount a row",
        cost.unmount_allocs
    );
}

/// The most nodes one row makes: its 16 content nodes and 15 markers.
const NODES: f64 = 31.0;

/// The most blocks one mounted row holds.
const BLOCKS: f64 = 65.0;

/// The most allocations to build and mount one row.
const BUILD_ALLOCS: f64 = 133.0;

/// The most allocations to unmount and drop one row.
const UNMOUNT_ALLOCS: f64 = 1.0;
