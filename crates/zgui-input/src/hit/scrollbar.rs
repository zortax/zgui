//! A press that landed on a scrollbar.
//!
//! A bar belongs to the element that scrolls, so an ordinary hit test answers with the scroll
//! container and loses the only two things the press was about: which of its bars was pressed, and
//! which piece of that bar. Both are properties of the *fragment*, which the index already names,
//! so this asks the same index the same question and keeps the answer it throws away.

use zgui_dom::{DocumentStore, NodeKey};
use zgui_geom::{Device, DevicePx, Point};
use zgui_layout::fragment::ScrollbarPart;
use zgui_layout::scroll_region::bar::live;
use zgui_layout::{Axis, FragmentKind, HitIndex, LayoutStore};
use zgui_scene::{ClipTable, SpatialTree};

/// Where a press on a scrollbar landed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Press {
    /// The element that scrolls.
    pub container: NodeKey,
    /// Which of its bars was pressed.
    pub axis: Axis,
    /// Which piece of that bar.
    pub part: ScrollbarPart,
    /// Where the press landed along the bar's own axis, in the bar's own space.
    ///
    /// Not in device pixels: the thumb, the track and the travel between them are all in the
    /// scroller's own space, and a press is only ever compared against those. See
    /// [`into_bar_space`](zgui_layout::scroll_region::bar::live::into_bar_space) for what carrying
    /// the pointer there is worth.
    pub along: f32,
    /// Where the thumb's near edge was along the same axis, or nothing when there is no thumb.
    ///
    /// A track with no thumb beside it belongs to a gutter that was reserved for content which
    /// turned out to fit — the strip is filled so that it is not a hole in the window, and there is
    /// nothing in it to page towards.
    pub thumb: Option<f32>,
}

impl Press {
    /// How far the press landed from the thumb's near edge.
    ///
    /// This is what a drag has to keep. Without it the thumb snaps its near edge — or, worse, its
    /// centre — to the pointer the instant the button goes down, so grabbing a thumb anywhere but
    /// its very top throws the content somewhere nobody asked for before the drag has begun.
    pub fn grab(&self) -> Option<f32> {
        self.thumb.map(|thumb| self.along - thumb)
    }

    /// Whether a press on the track is asking to move towards the end rather than the start.
    pub fn pages_forward(&self) -> Option<bool> {
        self.thumb.map(|thumb| self.along >= thumb)
    }
}

/// The scrollbar under `point`, if the topmost thing there is one.
///
/// Topmost and no further: a bar covered by something else is not what was pressed, and the piece
/// of the box behind the bar — the container's own background, which reaches across the gutter —
/// must not be mistaken for it.
pub fn at(
    layout: &LayoutStore,
    index: &HitIndex,
    clips: &ClipTable,
    spatial: &SpatialTree,
    point: Point<DevicePx, Device>,
) -> Option<Press> {
    let frag = index.hit(point, clips, spatial).first().copied()?;
    let fragment = layout.fragment(frag)?;
    let FragmentKind::Scrollbar { axis, part } = fragment.kind else {
        return None;
    };
    // An overlay bar is found by `overlay_at`, which knows whether it is shown.
    if is_overlay(layout, fragment.box_, axis) {
        return None;
    }
    let container = layout.get(fragment.box_)?.source?;
    let local = live::into_bar_space(layout, spatial, fragment.box_, point)?;
    let thumb = live::thumb_of(layout, fragment.box_, axis).map(|thumb| along(axis, thumb.origin));
    Some(Press {
        container,
        axis,
        part,
        along: along(axis, local),
        thumb,
    })
}

/// The overlay bar under `point`, if one lies over the topmost element there.
///
/// An overlay bar is drawn over its container's content, so the topmost element under the point
/// is usually that content. The bar is found on the content's path to the root: the first scroll
/// container on it whose overlay bar holds the point. Something drawn over the container, such as
/// a dialog, has a path without it, so a bar under the dialog takes nothing.
///
/// A bar that `shown` says is hidden takes nothing either, and the press goes to the content under
/// it.
pub fn overlay_at(
    document: &DocumentStore,
    layout: &LayoutStore,
    index: &HitIndex,
    clips: &ClipTable,
    spatial: &SpatialTree,
    point: Point<DevicePx, Device>,
    shown: &dyn Fn(NodeKey) -> bool,
) -> Option<Press> {
    let hit = crate::hit::at(document, layout, index, clips, spatial, point)?;
    for &container in hit.chain.path().iter().rev() {
        let Some(&box_) = layout.boxes_of(container).first() else {
            continue;
        };
        let overlay = layout.overlay_bars(box_);
        if overlay.width.0 <= 0.0 && overlay.height.0 <= 0.0 {
            continue;
        }
        let Some(local) = live::into_bar_space(layout, spatial, box_, point) else {
            continue;
        };
        for frag in layout.fragments_of_box(box_) {
            let Some(fragment) = layout.fragment(*frag) else {
                continue;
            };
            let FragmentKind::Scrollbar { axis, part } = fragment.kind else {
                continue;
            };
            // The track spans the whole bar, and the thumb lies on it: a point on the thumb is
            // reported as the thumb.
            if part != ScrollbarPart::Track || !fragment.border_box.contains(local) {
                continue;
            }
            if !shown(container) {
                return None;
            }
            let thumb = live::thumb_of(layout, box_, axis);
            let on_thumb = thumb.is_some_and(|thumb| thumb.contains(local));
            return Some(Press {
                container,
                axis,
                part: if on_thumb {
                    ScrollbarPart::Thumb
                } else {
                    ScrollbarPart::Track
                },
                along: along(axis, local),
                thumb: thumb.map(|thumb| along(axis, thumb.origin)),
            });
        }
    }
    None
}

/// Whether the bar along `axis` of `box_` is an overlay bar.
fn is_overlay(layout: &LayoutStore, box_: zgui_layout::BoxKey, axis: Axis) -> bool {
    let overlay = layout.overlay_bars(box_);
    match axis {
        Axis::Vertical => overlay.width.0 > 0.0,
        Axis::Horizontal => overlay.height.0 > 0.0,
    }
}

/// Where a device-space point falls along one bar of `container`, in that bar's own space.
///
/// What every move of a drag is measured with, and it asks the fragment tree the question afresh
/// rather than reusing anything the press worked out — for the same reason the travel is read
/// afresh: the scroller may have been resized, moved or animated under the pointer since, and a
/// drag is meant to go on meaning the same fraction of whatever track is there now.
///
/// Answers with nothing for an element that generated no box, which is a drag whose container has
/// gone and which therefore moves nothing.
pub fn along_bar(
    layout: &LayoutStore,
    spatial: &SpatialTree,
    container: NodeKey,
    axis: Axis,
    point: Point<DevicePx, Device>,
) -> Option<f32> {
    let box_ = *layout.boxes_of(container).first()?;
    let local = live::into_bar_space(layout, spatial, box_, point)?;
    Some(along(axis, local))
}

/// One coordinate of a point, taken along `axis`.
///
/// Private, and it is worth saying why: this is the step that throws away which space the point was
/// in, so anything reaching for it from outside would be projecting whatever it happened to hold —
/// and a device pointer projected onto a bar's axis is the whole of the fault this module carries
/// [`along_bar`] to avoid.
fn along(axis: Axis, point: Point<DevicePx, Device>) -> f32 {
    match axis {
        Axis::Vertical => point.y.0,
        Axis::Horizontal => point.x.0,
    }
}
