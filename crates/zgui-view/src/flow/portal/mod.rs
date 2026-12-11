//! Content that renders somewhere else in the window.

mod props;

pub use crate::flow::portal::props::{PortalProps, PortalPropsBuilder};

use core::cell::RefCell;
use std::rc::Rc;

use zgui_reactive::RenderEffect;

use crate::cx::BuildCx;
use crate::dom::{DomHandle, OverlayLayer};
use crate::id::NodeId;
use crate::node_ref::NodeRef;
use crate::view::{Anchor, AnyView, AnyViewState, View};

/// Where a portal's content goes.
#[derive(Clone, Copy, PartialEq)]
enum Target {
    /// An overlay band of the window.
    Layer(OverlayLayer),
    /// An element of the page, named by its handle.
    Node(NodeRef),
}

/// What a portal retains: a place it is written, and content that is somewhere else.
pub struct PortalState {
    /// Where the portal was written, so its siblings keep their order.
    marker: NodeId,
    /// The content and where it is, shared with the effect that follows a target element.
    placed: Rc<RefCell<Placed>>,
    /// Moves the content when the target element is built, replaced or dropped.
    _follow: Option<RenderEffect<()>>,
}

/// The content of a portal, and where it is.
struct Placed {
    /// Where the content goes.
    target: Target,
    /// The content.
    content: AnyViewState,
    /// The marker that closes the place the portal was written. The content of a portal aimed at
    /// an element that is not built goes before it.
    end: Option<NodeId>,
    /// The tree, while the portal is mounted.
    dom: Option<DomHandle>,
    /// The element the content is under, while the portal is mounted.
    host: Option<NodeId>,
}

impl Placed {
    /// Puts the content where the target says, moving it when that changed.
    ///
    /// `again` puts it there even when the host is the same, as a mount that moves the portal must.
    fn settle(&mut self, marker: NodeId, again: bool) {
        let Some(dom) = self.dom.clone() else {
            return;
        };
        let (host, before) = match self.target {
            Target::Layer(layer) => (dom.overlay_root(marker, layer), None),
            // A target that is not built, or is gone, leaves the content where it was written.
            Target::Node(node) => match node.get_untracked().filter(|it| dom.is_live(*it)) {
                Some(node) => (node, None),
                None => match dom.parent(marker) {
                    Some(parent) => (parent, self.end),
                    None => return,
                },
            },
        };
        if again || self.host != Some(host) {
            self.host = Some(host);
            // Mounting a mounted view moves it.
            self.content.mount(&dom, host, before);
        }
    }
}

impl Anchor for PortalState {
    fn mount(&mut self, dom: &DomHandle, parent: NodeId, before: Option<NodeId>) {
        dom.insert(parent, self.marker, before);
        let mut placed = self.placed.borrow_mut();
        if let Some(end) = placed.end {
            dom.insert(parent, end, before);
        }
        placed.dom = Some(dom.clone());
        placed.settle(self.marker, true);
    }

    fn unmount(&mut self, dom: &DomHandle) {
        let mut placed = self.placed.borrow_mut();
        placed.content.unmount(dom);
        dom.detach(self.marker);
        if let Some(end) = placed.end {
            dom.detach(end);
        }
        placed.dom = None;
        placed.host = None;
    }

    fn first_node(&self) -> Option<NodeId> {
        // The marker, not the content: as far as this portal's siblings are concerned, the content
        // is not here.
        Some(self.marker)
    }
}

/// Renders its children on an overlay band, or under another element of the page, rather than
/// where it is written.
///
/// A dialog, a menu, a tooltip and a toast all have to escape whatever clipped, transformed or
/// stacked ancestor they were written inside. Naming the band rather than relying on mount order
/// is what stops a toast raised before a dialog from painting beneath it.
///
/// The portal still occupies its written position with a marker, so its siblings keep their order
/// and the portal can come and go without disturbing them.
///
/// [`Portal::into_node`] names an element of the page instead: a panel's header drawn in a bar
/// the window owns, say. The content is still built in the scope it is written in, so it reads
/// the contexts there and lives as long as that scope. It goes after the target's children. While
/// the target is not built, the content stays where the portal is written. It follows the handle:
/// it moves under the element when the handle binds, and back when the element goes.
///
/// ```
/// use zgui_reactive::{Mounted, install};
/// use zgui_view::stub::{StubDom, StubHost};
/// use zgui_view::{
///     Anchor, AnyView, BuildCxOwned, DocumentId, Dom, DomHandle, HostHandle, OverlayLayer,
///     Portal, View,
/// };
/// use zgui_interned::ElementName;
/// use std::rc::Rc;
///
/// install().unwrap();
/// let backend = Rc::new(StubDom::new(DocumentId::FIRST));
/// let dom = DomHandle::from_rc(backend.clone());
/// let window = Mounted::new();
/// let cx = BuildCxOwned::new(
///     dom.clone(), HostHandle::new(StubHost::default()),
///     window.owner().clone(), DocumentId::FIRST,
/// );
/// let root = dom.create_element(ElementName::new("box"));
///
/// let mut state = Portal::new(|| AnyView::new("in the overlay"))
///     .layer(OverlayLayer::Modal)
///     .build(&mut cx.cx());
/// state.mount(&dom, root, None);
///
/// assert_eq!(backend.text_content(root), "", "nothing landed where it was written");
/// let overlay = dom.overlay_root(root, OverlayLayer::Modal);
/// assert_eq!(backend.text_content(overlay), "in the overlay");
/// window.unmount();
/// ```
pub struct Portal<C> {
    /// The content.
    children: C,
    /// Where it goes.
    target: Target,
}

impl<C: FnOnce() -> AnyView + 'static> Portal<C> {
    /// Renders `children` on the popover band.
    pub fn new(children: C) -> Self {
        Self {
            children,
            target: Target::Layer(OverlayLayer::default()),
        }
    }

    /// Renders on `layer` instead.
    #[must_use]
    pub fn layer(mut self, layer: OverlayLayer) -> Self {
        self.target = Target::Layer(layer);
        self
    }

    /// Renders under the element `node` is bound to instead.
    #[must_use]
    pub fn into_node(mut self, node: NodeRef) -> Self {
        self.target = Target::Node(node);
        self
    }
}

impl<C: FnOnce() -> AnyView + 'static> View for Portal<C> {
    type State = PortalState;

    fn build(self, cx: &mut BuildCx<'_>) -> Self::State {
        let marker = cx.dom().create_marker();
        let content = (self.children)().build(cx);
        let end = matches!(self.target, Target::Node(_)).then(|| cx.dom().create_marker());
        let placed = Rc::new(RefCell::new(Placed {
            target: self.target,
            content,
            end,
            dom: None,
            host: None,
        }));
        let follow = matches!(self.target, Target::Node(_)).then(|| follow(&placed, marker, cx));
        PortalState {
            marker,
            placed,
            _follow: follow,
        }
    }

    fn rebuild(self, state: &mut Self::State, cx: &mut BuildCx<'_>) {
        let mut placed = state.placed.borrow_mut();
        (self.children)().rebuild(&mut placed.content, cx);
        // A rebuild keeps the kind of target the portal was built with: the end marker and the
        // effect are made for it.
        if placed.target != self.target
            && matches!(placed.target, Target::Node(_)) == matches!(self.target, Target::Node(_))
        {
            placed.target = self.target;
            placed.settle(state.marker, false);
        }
    }
}

/// The effect that moves a portal's content when its target element is built, replaced or dropped.
fn follow(placed: &Rc<RefCell<Placed>>, marker: NodeId, cx: &BuildCx<'_>) -> RenderEffect<()> {
    let placed = Rc::downgrade(placed);
    cx.owner().with(|| {
        RenderEffect::new(move |_| {
            let Some(placed) = placed.upgrade() else {
                return;
            };
            let target = placed.borrow().target;
            if let Target::Node(node) = target {
                // Read tracked, so that a later binding runs this again.
                let _ = node.get();
            }
            // The first run is during the build, before there is a place to settle into.
            if let Ok(mut placed) = placed.try_borrow_mut() {
                placed.settle(marker, false);
            }
        })
    })
}

#[cfg(test)]
mod tests {
    use super::Portal;
    use crate::dom::OverlayLayer;
    use crate::fixture::Fixture;
    use crate::view::{Anchor, AnyView, View};

    #[test]
    fn the_content_goes_to_the_named_band_and_the_marker_stays_where_it_was_written() {
        let f = Fixture::new();
        let before = f.dom.create_text("[");
        let after = f.dom.create_text("]");
        f.dom.insert(f.root, before, None);
        f.dom.insert(f.root, after, None);

        let mut state = f.window.with(|| {
            Portal::new(|| AnyView::new("floating"))
                .layer(OverlayLayer::Toast)
                .build(&mut f.cx())
        });
        state.mount(&f.dom, f.root, Some(after));

        assert_eq!(f.text(), "[]");
        let overlay = f.dom.overlay_root(f.root, OverlayLayer::Toast);
        assert_eq!(f.backend.text_content(overlay), "floating");

        state.unmount(&f.dom);
        assert_eq!(f.backend.text_content(overlay), "");
        f.window.unmount();
    }

    #[test]
    fn two_bands_are_two_overlay_roots() {
        let f = Fixture::new();
        let popover = f.dom.overlay_root(f.root, OverlayLayer::Popover);
        let modal = f.dom.overlay_root(f.root, OverlayLayer::Modal);
        assert_ne!(popover, modal);
        f.window.unmount();
    }
}
