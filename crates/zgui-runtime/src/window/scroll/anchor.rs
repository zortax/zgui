//! Scroll anchoring: keeping the content a reader sees in place while a layout pass moves it.
//!
//! Before a layout pass, every scrolled container whose content is about to be laid out again
//! chooses an anchor, a box in its scrollport (see [`zgui_layout::scroll_region::anchor`]). After
//! the pass, the container's offset moves by however far its anchor moved. Both happen inside
//! [`Window::lay_out`], before the fragment pass composes the new offset, so the frame that moved
//! the content also shows it back in place.
//!
//! A container scrolled to the start of an axis is not adjusted on that axis. Content that grows
//! above the start of a list therefore pushes the list down, the same as in a browser.
//!
//! A container that a view anchored with [`ScrollTarget::Anchor`](zgui_view::ScrollTarget::Anchor)
//! for the same pass keeps that anchor and chooses none of its own. A frozen container chooses
//! none.

use zgui_dom::NodeKey;
use zgui_dom::side::BoxKey;
use zgui_geom::{Device, DevicePx, Point, Size};
use zgui_layout::scroll_region::anchor::{self, Anchor};

use crate::window::Window;

/// One container's anchor, chosen before a layout pass.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Anchored {
    /// The element that scrolls.
    container: NodeKey,
    /// The box it generates.
    port: BoxKey,
    /// Its offset when the anchor was chosen.
    offset: Point<DevicePx, Device>,
    /// The anchor and where it was.
    anchor: Anchor,
}

impl Window {
    /// Chooses an anchor in every scrolled container that a layout pass is about to change.
    ///
    /// A container gets none when it is not scrolled, is frozen, says `overflow-anchor: none`,
    /// has nothing queued for layout, or holds an anchor a view asked for.
    pub(crate) fn choose_scroll_anchors(&self) -> Vec<Anchored> {
        let mut chosen = Vec::new();
        let asked: Vec<NodeKey> = self
            .owed_anchors
            .iter()
            .filter_map(|(node, _)| self.place_in_content(*node).map(|(container, _)| container))
            .collect();
        let scroll = self.scroll.borrow();
        let offsets = scroll.offsets();
        if offsets.is_empty() {
            return chosen;
        }
        let layout = self.layout.borrow();
        for (container, offset) in offsets.iter() {
            if (offset.x.0 == 0.0 && offset.y.0 == 0.0)
                || self.is_frozen(container)
                || asked.contains(&container)
            {
                continue;
            }
            let Some(&port) = layout.boxes_of(container).first() else {
                continue;
            };
            let Some(node) = layout.get(port) else {
                continue;
            };
            // The flag first: a frame that only scrolled has nothing dirty and stops here.
            if !zgui_layout::tree::dirty::is_dirty(&layout, port) || anchor::excluded(&node.style) {
                continue;
            }
            if let Some(anchor) = anchor::select(&layout, port, offset) {
                chosen.push(Anchored {
                    container,
                    port,
                    offset,
                    anchor,
                });
            }
        }
        chosen
    }

    /// Moves every anchored container by however far its anchor moved, and marks what moved.
    pub(crate) fn follow_scroll_anchors(&mut self, anchored: &[Anchored]) {
        let mut moved: Vec<NodeKey> = Vec::new();
        {
            let layout = self.layout.borrow();
            let mut scroll = self.scroll.borrow_mut();
            for held in anchored {
                let Some(now) = anchor::position(&layout, held.port, held.anchor.key) else {
                    continue;
                };
                // An axis at its start keeps its offset.
                let along = |offset: f32, now: f32, was: f32| {
                    if offset == 0.0 { 0.0 } else { now - was }
                };
                let by = Size::new(
                    DevicePx(along(held.offset.x.0, now.x.0, held.anchor.at.x.0)),
                    DevicePx(along(held.offset.y.0, now.y.0, held.anchor.at.y.0)),
                );
                if scroll.shift(&layout, held.container, by) {
                    moved.push(held.container);
                }
            }
        }
        if moved.is_empty() {
            return;
        }
        zgui_profile::latency::note_with("w.anchored", || moved.len().to_string());
        let mut document = self.document.borrow_mut();
        zgui_scroll::mark::scrolled(&mut document, &moved);
    }
}
