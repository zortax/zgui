//! Scroll anchoring: the box a scroll container keeps in place while the content around it changes.
//!
//! When content is inserted, removed or resized above the visible part of a scroll container, the
//! offset alone keeps the same number and the visible content moves. An anchor is a box chosen in
//! the scrollport before a layout pass. After the pass the offset moves by however far the anchor
//! moved, so the anchor and the content near it stay where they were on the screen.
//!
//! # The switch
//!
//! `overflow-anchor` turns it off:
//!
//! - `auto`, the default, lets a scroll container anchor and lets a box be its anchor.
//! - `none` on a scroll container stops it anchoring. `none` on any other box keeps the box and
//!   everything inside it from being chosen.
//!
//! The engine does not parse the property, so a declaration of it is renamed to
//! `--zgui-overflow-anchor` before the parse (see `zgui_css::values::renamed`), and read here.

use zgui_css::ComputedStyle;
use zgui_css::values::custom::Property;
use zgui_css::values::size::PositionValue;
use zgui_dom::side::BoxKey;
use zgui_geom::{Device, DevicePx, Point, Rect};

use crate::tree::store::LayoutStore;

/// The custom property `overflow-anchor` is renamed to, without its `--` prefix.
pub const OVERFLOW_ANCHOR: &str = "zgui-overflow-anchor";

/// [`OVERFLOW_ANCHOR`], interned.
static OVERFLOW_ANCHOR_PROPERTY: Property = Property::new(OVERFLOW_ANCHOR);

/// Whether `style` says `overflow-anchor: none`.
///
/// Any other value, an unreadable one included, is `auto`.
pub fn excluded(style: &ComputedStyle) -> bool {
    OVERFLOW_ANCHOR_PROPERTY
        .text(style)
        .is_some_and(|value| value.trim() == "none")
}

/// A box chosen as a scroll container's anchor, and where it was.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Anchor {
    /// The box.
    pub key: BoxKey,
    /// The corner of its border box in the container's unscrolled content space.
    pub at: Point<DevicePx, Device>,
}

/// Chooses the anchor of the scroll container `container` scrolled to `offset`.
///
/// The candidates are the boxes below the container, in document order. A candidate is skipped
/// when one of these holds:
///
/// 1. It is absolutely or fixed positioned.
/// 2. Its style says `overflow-anchor: none`.
/// 3. It is placed by line layout, as an inline box or a text run is.
/// 4. It has not been laid out.
/// 5. It is outside the scrollport.
///
/// The first candidate that is fully inside the scrollport is the anchor. A candidate that is
/// only partly inside is searched the same way for a deeper anchor, and is the anchor itself when
/// none is found.
///
/// Returns nothing when no box below the container is in the scrollport.
pub fn select(
    store: &LayoutStore,
    container: BoxKey,
    offset: Point<DevicePx, Device>,
) -> Option<Anchor> {
    let port = store.layout_of(container)?;
    let visible = Rect::new(offset, port.content_box().size);
    // Child origins are measured from the parent's border box, and the content space starts at
    // the container's content box.
    let mut base = Point::<DevicePx, Device>::new(
        DevicePx(-(port.border.left.0 + port.padding.left.0)),
        DevicePx(-(port.border.top.0 + port.padding.top.0)),
    );
    let mut parent = container;
    let mut found = None;
    'parents: loop {
        let Some(node) = store.get(parent) else {
            return found;
        };
        for &child in &node.paint_children {
            let Some(record) = store.get(child) else {
                continue;
            };
            if record.is_nested_inline()
                || matches!(
                    record.style.get_box().position,
                    PositionValue::Absolute | PositionValue::Fixed
                )
                || excluded(&record.style)
            {
                continue;
            }
            let Some(layout) = store.layout_of(child) else {
                continue;
            };
            let rect = Rect::new(
                Point::new(
                    DevicePx(base.x.0 + layout.origin.x.0),
                    DevicePx(base.y.0 + layout.origin.y.0),
                ),
                layout.size,
            );
            if !overlaps(rect, visible) {
                continue;
            }
            found = Some(Anchor {
                key: child,
                at: rect.origin,
            });
            if contains(visible, rect) {
                return found;
            }
            base = rect.origin;
            parent = child;
            continue 'parents;
        }
        return found;
    }
}

/// Where `anchor` is now in `container`'s unscrolled content space.
///
/// Nothing when the anchor is no longer below the container or has not been laid out.
pub fn position(
    store: &LayoutStore,
    container: BoxKey,
    anchor: BoxKey,
) -> Option<Point<DevicePx, Device>> {
    crate::scroll_region::into_view::target_in(store, container, anchor)
        .map(|(rect, _)| rect.origin)
}

/// Whether `rect` reaches into `visible`.
fn overlaps(rect: Rect<DevicePx, Device>, visible: Rect<DevicePx, Device>) -> bool {
    rect.left().0 < visible.right().0
        && rect.right().0 > visible.left().0
        && rect.top().0 < visible.bottom().0
        && rect.bottom().0 > visible.top().0
}

/// Whether `rect` lies wholly inside `visible`.
fn contains(visible: Rect<DevicePx, Device>, rect: Rect<DevicePx, Device>) -> bool {
    rect.left().0 >= visible.left().0
        && rect.right().0 <= visible.right().0
        && rect.top().0 >= visible.top().0
        && rect.bottom().0 <= visible.bottom().0
}
