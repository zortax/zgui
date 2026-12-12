//! A scroll that moves composed pixels leaves no stale overlay bar.
//!
//! Overlay bars lie over the port and stay in place as the content moves. A frame that moves the
//! port's pixels must draw the bar strips again, or a copy of a bar moves with the content: the
//! horizontal bar of a port that scrolls down, say. The
//! fixture scrolls with the real damage set, lets the bars fade, and compares the composed target
//! with a full repaint of the same moment after each step.

mod desktop;
mod device;
mod painted;

use std::time::Duration;

use zgui::geom::{Device, DevicePx, Rect};
use zgui::view;
use zgui::view::{AnyView, NodeRef};

use crate::painted::stage::Stage;

/// A port of striped rows, each row one opaque colour, so a stale pixel shows.
const SHEET: &str = "
    :root { background-color: #ffffff }
    .port { width: 300px; height: 300px; overflow: auto; background-color: #ffffff }
    .row { width: 400px; height: 24px; flex: none }
    .row:nth-child(odd) { background-color: #d0e0f0 }
    .row:nth-child(even) { background-color: #f0e0d0 }";

/// One refresh, as the stage ticks.
const FRAMES: usize = 30;

fn port(node: NodeRef) -> AnyView {
    let rows: Vec<AnyView> = (0..60)
        .map(|_| AnyView::new(view! { column(class = "row") {} }))
        .collect();
    AnyView::new(view! { column(class = "port", node_ref = node) { {rows} } })
}

/// How many pixels of `area` differ from a full repaint.
fn stale(stage: &mut Stage, area: Rect<DevicePx, Device>) -> usize {
    let live = stage.composed_colours_in(area);
    stage.repaint();
    let whole = stage.composed_colours_in(area);
    live.iter().zip(&whole).filter(|(a, b)| a != b).count()
}

#[test]
fn a_shifted_scroll_and_a_fade_leave_no_stale_overlay_bar() {
    crate::device::use_real_damage();
    let node = NodeRef::new();
    let bars = zgui::Scrollbars::overlay()
        .width(10.0)
        .hide_after(Duration::from_millis(200));
    let Some(mut stage) = Stage::open_with(SHEET, bars, move || port(node)) else {
        return;
    };
    stage.wait(Duration::from_millis(400));
    let area = stage.rect_of(node.get_untracked().expect("the port was built"));
    let mut shifts = 0;
    let mut faults = Vec::new();
    for (gesture, lines) in [1.0, 2.0, -1.0, 3.0, -2.0].into_iter().enumerate() {
        for frame in 0..FRAMES {
            let before = crate::device::shifts();
            if frame == 0 {
                stage.wheel_step(lines);
            } else {
                stage.tick();
            }
            shifts += usize::from(crate::device::shifts() > before);
            // Mid-scroll, and during the fade that follows it.
            if crate::device::shifts() > before || frame == 20 {
                let count = stale(&mut stage, area);
                if count > 0 {
                    faults.push(format!("gesture {gesture}, frame {frame}: {count} pixels"));
                }
            }
        }
    }
    assert!(shifts >= 10, "only {shifts} frames moved composed pixels");
    assert!(faults.is_empty(), "{}", faults.join("\n"));
}
