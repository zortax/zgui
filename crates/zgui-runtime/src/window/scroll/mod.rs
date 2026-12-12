//! Scrolling: the one write in the frame that is allowed to skip everything above the fragments.
//!
//! A scroll offset is state, not layout. Writing one marks `SCROLL` on the container that moved and
//! nothing else, and that single bit is what makes the fragment pass descend through it and compose
//! its descendants against the new offset. Nothing before that pass runs: no selector is matched, no
//! box is measured, no cached paint operation is produced again. The property is asserted rather
//! than hoped for — `scroll_does_not_restyle_relayout_or_reencode` reads the frame counters after a
//! wheel event over a real document — because it is the kind of property that decays silently: one
//! extra bit marked here would restyle a thousand rows per notch and look, on screen, exactly the
//! same.
//!
//! How far a device's scroll actually asked to go is a separate question with three owners, and it
//! is answered in [`asked`](self) rather than here. What a held offset owes when the window is
//! resized or moved to another output is answered in [`extent`](self). How an offset follows content
//! that changes size above the scrollport is answered in [`anchor`](self).
//!
//! `A11Y` rides along on the same container, and only on it. A scrolled list moves five thousand
//! nodes on the screen and changes exactly one thing the accessibility tree cares about — the
//! container's own scroll position — because every descendant's bounds are published relative to it.

mod anchor;
mod asked;
mod bar;
mod extent;
mod frozen;
pub(crate) mod overlay;
pub(crate) mod shift;

use zgui_dom::NodeKey;
use zgui_geom::{CssPx, Point, Rect, Scale};
use zgui_scroll::{Align, Behavior, Stretch};
use zgui_vocab::{EventKind, Payload, ScrollDelta, ScrollPhase, Timestamp, WheelEvent};

use crate::window::Window;

/// How many refresh intervals may separate two frames before the gap stops being a slow frame.
///
/// Below it, a window is drawing late and a motion has to be where the clock puts it. At it and
/// above, what happened is a park — nothing was moving, so nothing was owed a frame, and the window
/// waited — and the gap describes time no motion existed for.
///
/// The same bound the animation deadline draws, for the same reason: see
/// [`AnimationCadence`](crate::AnimationCadence).
const PARKED_FOR: u32 = 8;

impl Window {
    /// Whether anything is scrolling on its own, so that the next frame has a deadline.
    pub(crate) fn is_scrolling(&self) -> bool {
        self.scroll.borrow().is_animating()
    }

    /// Scrolls whatever the wheel was over, and its ancestors when it runs out.
    ///
    /// The chain is why a bottomed-out list lets the page under it move: each container takes what
    /// it has room for and hands the rest outwards, and what the outermost cannot take displaces it
    /// past its end elastically.
    ///
    /// Three separate questions are answered here and each has a different owner. *Which* container
    /// scrolls is the document's; *how far* one detent asks to go is the desktop's, through
    /// [`ScrollSettings`](zgui_platform::ScrollSettings), because three lines to a detent is what
    /// the applications beside this one move; and *how tall a line is* is the scrolled container's
    /// own. A constant standing in for any one of them is a wheel that feels wrong somewhere and is
    /// never obviously broken anywhere.
    ///
    /// A touchpad gesture that reports its phases goes to [`zgui_scroll::Scroller::drag_by`]
    /// instead: it latches to one container and holds its stretch while the fingers are down.
    /// `at` is the event's own stamp, which the gesture measures its speed with. On a platform
    /// that sends no momentum, the lift hands the container the speed of the gesture.
    pub(crate) fn scroll_by(
        &mut self,
        container: NodeKey,
        delta: ScrollDelta,
        phase: ScrollPhase,
        at: Timestamp,
    ) {
        let chain = self.scroll_chain(container);
        let Some(&innermost) = chain.first() else {
            return;
        };
        let moved_by = self.device_delta(innermost, delta);
        // A detent arrived whole and has to be carried; a continuous surface's deltas are already
        // a motion, and a second animation over them is what makes a trackpad feel like treacle.
        let settings = self.scroll_settings();
        let discrete = phase == ScrollPhase::Discrete;
        let travels = discrete && settings.wheel.framework_animates();
        let stretch = self.stretch_for(phase);
        let at = at.since_origin();
        let (touched, returning) = {
            let layout = self.layout.borrow();
            let mut scroller = self.scroll.borrow_mut();
            match phase {
                ScrollPhase::Started => {
                    scroller.touch(&chain);
                    let touched = scroller.drag_by(&layout, &chain, moved_by, at, stretch);
                    (touched, false)
                }
                ScrollPhase::Moved if scroller.is_touching() => {
                    let touched = scroller.drag_by(&layout, &chain, moved_by, at, stretch);
                    (touched, false)
                }
                ScrollPhase::Momentum => {
                    let touched = scroller.coast_by(&layout, &chain, moved_by, at, stretch);
                    (touched, false)
                }
                ScrollPhase::Ended if scroller.is_touching() => {
                    let touched = scroller.drag_by(&layout, &chain, moved_by, at, stretch);
                    if settings.inertia.framework_coasts() {
                        let returning = !scroller.release(&layout, at).is_empty();
                        (touched, returning || scroller.is_animating())
                    } else {
                        (touched, !scroller.lift().is_empty())
                    }
                }
                _ => {
                    let returning = discrete && !scroller.forget_gesture().is_empty();
                    let touched = if travels {
                        scroller.glide_by(&layout, &chain, moved_by, stretch)
                    } else {
                        scroller.scroll_by(&layout, &chain, moved_by, stretch)
                    };
                    (touched, returning)
                }
            }
        };
        // A glide's own movement is reported by the frames that carry it, but the frame it was
        // asked in still has to be one of them, or the wheel does nothing until something else
        // happens to wake the loop. An edge that was let go also needs frames to return.
        self.mark_scrolled(&touched);
        if travels || returning {
            self.request_scroll_frame();
        }
    }

    /// Carries out the part of a wheel event that does not depend on its default.
    ///
    /// The end of a gesture always lets go of its edges, even over nothing that scrolls or when a
    /// listener refused the default: an edge held after the fingers lift stays stretched for ever.
    /// When the default was `allowed` and found no container, a gesture that is latched keeps
    /// moving its container, because the pointer may leave a container while a gesture moves it,
    /// and the lift carries it on as it would over the container.
    pub(crate) fn scroll_without_default(
        &mut self,
        wheel: &WheelEvent,
        at: Timestamp,
        allowed: bool,
    ) {
        let latched = self.scroll.borrow().latched();
        match wheel.phase {
            ScrollPhase::Ended => {
                let coasts = allowed && self.scroll_settings().inertia.framework_coasts();
                let returning = {
                    let layout = self.layout.borrow();
                    let mut scroller = self.scroll.borrow_mut();
                    if coasts {
                        scroller.release(&layout, at.since_origin())
                    } else {
                        scroller.lift()
                    }
                };
                if !returning.is_empty() || (coasts && self.is_scrolling()) {
                    self.request_scroll_frame();
                }
            }
            ScrollPhase::Started if allowed => self.scroll.borrow_mut().touch(&[]),
            ScrollPhase::Moved | ScrollPhase::Momentum if allowed => {
                let Some(container) = latched else {
                    return;
                };
                let moved_by = self.device_delta(container, wheel.delta);
                let stretch = self.stretch_for(wheel.phase);
                let at = at.since_origin();
                let touched = {
                    let layout = self.layout.borrow();
                    let mut scroller = self.scroll.borrow_mut();
                    if wheel.phase == ScrollPhase::Momentum {
                        scroller.coast_by(&layout, &[container], moved_by, at, stretch)
                    } else {
                        scroller.drag_by(&layout, &[container], moved_by, at, stretch)
                    }
                };
                self.mark_scrolled(&touched);
            }
            _ => {}
        }
    }

    /// `delta` in device pixels, measured against the line height of `container`.
    fn device_delta(
        &mut self,
        container: NodeKey,
        delta: ScrollDelta,
    ) -> zgui_geom::Size<zgui_geom::DevicePx, zgui_geom::Device> {
        let units = self.scroll_units(container);
        let asked = self.asked_for(delta);
        zgui_input::normalize::scroll::to_device(asked, units, Scale::new(self.scale))
    }

    /// Whether a scroll in `phase` may pull the end of the content past its end.
    ///
    /// A detent has no gesture behind it to follow, so an edge that springs there bounces once per
    /// click at an end the person has already arrived at and is only pushing against.
    fn stretch_for(&self, phase: ScrollPhase) -> Stretch {
        let elastic = self.scroll_settings().elastic;
        let admitted = if phase == ScrollPhase::Discrete {
            elastic.admits_a_detent()
        } else {
            elastic.admits_a_gesture()
        };
        if admitted {
            Stretch::Permitted
        } else {
            Stretch::Refused
        }
    }

    /// Asks for the frame that shows a motion this call started.
    fn request_scroll_frame(&mut self) {
        if !self.gate.request() {
            self.request_frame();
        }
    }

    /// Queues a scroll a view asked for, to be carried out after the next layout pass.
    ///
    /// The view that asks has often just added what it scrolls to, in the same flush: a row
    /// appended to a log, a message to a thread. The layout that holds it does not exist yet, so
    /// the request waits for [`Window::carry_out_owed_scrolls`], which runs between that layout
    /// pass and the fragment pass that composes it.
    pub(crate) fn owe_scroll(
        &mut self,
        node: zgui_view::NodeId,
        target: zgui_view::ScrollTarget,
        behavior: zgui_view::ScrollBehavior,
    ) {
        let Some(key) = zgui_view_dom::id::to_document(node) else {
            return;
        };
        if target == zgui_view::ScrollTarget::Anchor {
            // Read now, against the layout the last frame left: the next pass is what moves it.
            if let Some((_, at)) = self.place_in_content(key) {
                self.owed_anchors.push((key, at));
            }
            return;
        }
        self.owed_scrolls.push((key, target, behavior));
    }

    /// The scroll container of `node`, and where `node`'s border box starts in that container's
    /// unscrolled content space, by the layout the window holds.
    fn place_in_content(
        &self,
        node: NodeKey,
    ) -> Option<(NodeKey, Point<zgui_geom::DevicePx, zgui_geom::Device>)> {
        let container = {
            let document = self.document.borrow();
            let layout = self.layout.borrow();
            zgui_input::dispatch::defaults::scroll_chain(document.store(), &layout, node)
                .into_iter()
                .find(|found| *found != node)?
        };
        let layout = self.layout.borrow();
        let target_box = *layout.boxes_of(node).first()?;
        let container_box = *layout.boxes_of(container).first()?;
        let (rect, _) =
            zgui_layout::scroll_region::into_view::target_in(&layout, container_box, target_box)?;
        Some((container, rect.origin))
    }

    /// Moves each anchor's container by however far the layout pass that has just run moved the
    /// anchor in its content.
    ///
    /// A container an anchor moved drops the scrolls this pass carried out on it from the ones a
    /// relayout carries out again: they measured content the anchor has since accounted for, and
    /// a destination taken again would undo the anchor.
    ///
    /// A container keeps one anchor per pass, the one asked for last: each anchor alone accounts
    /// for everything the layout moved, so two would move the container twice.
    fn keep_owed_anchors(&mut self) {
        let mut kept: Vec<NodeKey> = Vec::new();
        for (node, was) in core::mem::take(&mut self.owed_anchors).into_iter().rev() {
            let Some((container, now)) = self.place_in_content(node) else {
                continue;
            };
            if kept.contains(&container) {
                continue;
            }
            kept.push(container);
            self.carried_anchors.push((node, now));
            if self.is_frozen(container) {
                continue;
            }
            let by = zgui_geom::Size::new(
                zgui_geom::DevicePx(now.x.0 - was.x.0),
                zgui_geom::DevicePx(now.y.0 - was.y.0),
            );
            let moved = {
                let layout = self.layout.borrow();
                self.scroll.borrow_mut().shift(&layout, container, by)
            };
            if moved {
                {
                    let mut document = self.document.borrow_mut();
                    zgui_scroll::mark::scrolled(&mut document, &[container]);
                }
                let carried = core::mem::take(&mut self.carried_scrolls);
                self.carried_scrolls = carried
                    .into_iter()
                    .filter(|(node, target, _)| {
                        self.scrolled_container(*node, *target) != Some(container)
                    })
                    .collect();
            }
        }
    }

    /// The container a scroll request moves.
    fn scrolled_container(
        &self,
        node: NodeKey,
        target: zgui_view::ScrollTarget,
    ) -> Option<NodeKey> {
        match target {
            zgui_view::ScrollTarget::Offset(_) | zgui_view::ScrollTarget::By(_) => Some(node),
            _ => self.place_in_content(node).map(|(container, _)| container),
        }
    }

    /// Carries out a scroll at once, against the layout the window holds.
    ///
    /// For a request from outside a frame, such as an accessibility action, which names a node
    /// the last frame laid out.
    pub(crate) fn carry_out_scroll(
        &mut self,
        node: zgui_view::NodeId,
        target: zgui_view::ScrollTarget,
        behavior: zgui_view::ScrollBehavior,
    ) {
        let Some(key) = zgui_view_dom::id::to_document(node) else {
            return;
        };
        let Some((container, to)) = self.destination(key, target) else {
            return;
        };
        self.place(container, to, translate(behavior));
    }

    /// Queues again the scrolls the last layout pass carried out, before a relayout in the same
    /// frame.
    ///
    /// A surface that an observation delivery places and caps changes its geometry after the
    /// first layout pass. A scroll into view measured against that first pass can then leave its
    /// node outside the capped scrollport.
    pub(crate) fn owe_carried_scrolls_again(&mut self) {
        if !self.carried_anchors.is_empty() {
            let mut again = core::mem::take(&mut self.carried_anchors);
            again.extend(core::mem::take(&mut self.owed_anchors));
            self.owed_anchors = again;
        }
        if self.carried_scrolls.is_empty() {
            return;
        }
        let mut again = core::mem::take(&mut self.carried_scrolls);
        again.extend(core::mem::take(&mut self.owed_scrolls));
        self.owed_scrolls = again;
    }

    /// Forgets the scrolls carried out this frame, once no relayout of this frame can follow.
    pub(crate) fn forget_carried_scrolls(&mut self) {
        self.carried_scrolls.clear();
        self.carried_anchors.clear();
    }

    /// Whether a scroll a view asked for still waits for a layout pass.
    pub(crate) fn owes_scrolls(&self) -> bool {
        !self.owed_scrolls.is_empty() || !self.owed_anchors.is_empty()
    }

    /// Carries out every queued scroll against the layout pass that has just run.
    ///
    /// Called by [`Window::lay_out`] after the offsets are clamped to the new extents and before
    /// the fragment pass, which composes what this moves. An instant scroll is therefore shown by
    /// this frame and asks for no other; a smooth one asks for the frames its motion takes.
    pub(crate) fn carry_out_owed_scrolls(&mut self) {
        self.carried_scrolls.clear();
        self.carried_anchors.clear();
        self.carry_out_owed_destinations();
        // After the requests that name a place, which measure this layout as it is: an anchor
        // then undoes what this layout moved above it.
        self.keep_owed_anchors();
    }

    /// Carries out every queued scroll that names a place or a distance.
    fn carry_out_owed_destinations(&mut self) {
        if self.owed_scrolls.is_empty() {
            return;
        }
        for (node, target, behavior) in core::mem::take(&mut self.owed_scrolls) {
            // A relative scroll moves again each time it is carried out.
            if !matches!(target, zgui_view::ScrollTarget::By(_)) {
                self.carried_scrolls.push((node, target, behavior));
            }
            let Some((container, to)) = self.destination(node, target) else {
                continue;
            };
            let behavior = translate(behavior);
            if behavior.animates() {
                self.place(container, to, behavior);
            } else {
                self.place_in_frame(container, to);
            }
        }
    }

    /// Carries out what a touch gesture asked for.
    ///
    /// A finger dragging a list is a scroll and nothing else here: the content follows the contact,
    /// so the offset moves *against* the gesture, and lifting the finger hands the container the
    /// speed it left with. Everything else the recogniser reads — a tap, a long press, a pinch — is
    /// a reading a component acts on rather than a scroll, and is delivered rather than performed.
    ///
    /// The container a drag acts on is decided when the drag begins and not looked at again, so a
    /// finger that carries a list past the edge of its own scrollport keeps carrying that list.
    /// One drag at a time: a second contact that begins panning takes the scroll over, which is
    /// what a second finger landing on a list is asking for. The moves and the lift of any other
    /// contact are ignored.
    ///
    /// A captured pointer belongs to the element that captured it, such as a slider or a drawing
    /// surface, and pans nothing. A capture that arrives during a drag ends the drag.
    pub(crate) fn carry_out_gestures(&mut self, read: &[zgui_input::Gesture]) {
        for gesture in read {
            match gesture {
                zgui_input::Gesture::PanStart { pointer, from } => {
                    if self.router.capture().of(*pointer).is_some() {
                        if self.panning_pointer == Some(*pointer) {
                            self.end_pan();
                        }
                        continue;
                    }
                    self.panning_pointer = Some(*pointer);
                    // Decided once, where the finger went down, and held for the whole drag. A
                    // container re-derived from where the finger is *now* is a list that stops
                    // following it the moment the drag leaves the scrollport — which is most
                    // drags, because the content moves under the contact and the contact does not
                    // stop at the edge.
                    self.panning = match self.node_at(*from) {
                        Some(node) => self.scroll_chain(node),
                        None => Vec::new(),
                    };
                }
                zgui_input::Gesture::PanMove { pointer, by } => {
                    if self.panning_pointer != Some(*pointer) {
                        continue;
                    }
                    if self.router.capture().of(*pointer).is_some() {
                        self.end_pan();
                        continue;
                    }
                    if self.panning.is_empty() {
                        continue;
                    }
                    let chain = core::mem::take(&mut self.panning);
                    let scale = self.scale;
                    let moved_by = zgui_geom::Size::new(
                        zgui_geom::DevicePx(-by.width.0 * scale),
                        zgui_geom::DevicePx(-by.height.0 * scale),
                    );
                    // A contact that is still down is the case the spring exists for, so this
                    // asks the gesture question rather than the detent one.
                    let stretch = if self.scroll_settings().elastic.admits_a_gesture() {
                        Stretch::Permitted
                    } else {
                        Stretch::Refused
                    };
                    let touched = {
                        let layout = self.layout.borrow();
                        self.scroll
                            .borrow_mut()
                            .scroll_by(&layout, &chain, moved_by, stretch)
                    };
                    self.panning = chain;
                    self.mark_scrolled(&touched);
                }
                zgui_input::Gesture::PanEnd { pointer, velocity } => {
                    if self.panning_pointer != Some(*pointer) {
                        continue;
                    }
                    let container = self.panning.first().copied();
                    self.end_pan();
                    let Some(container) = container else {
                        continue;
                    };
                    let scale = self.scale;
                    let thrown = zgui_geom::Size::new(
                        zgui_geom::DevicePx(-velocity.x * scale),
                        zgui_geom::DevicePx(-velocity.y * scale),
                    );
                    let layout = self.layout.borrow();
                    self.scroll.borrow_mut().fling(&layout, container, thrown);
                }
                // A tap, a long press and a pinch are readings a component acts on. Performing one
                // here would be this layer deciding what a long press means, which is a decision
                // that belongs to whatever was pressed.
                _ => {}
            }
        }
    }

    /// Stops following the drag in progress.
    fn end_pan(&mut self) {
        self.panning = Vec::new();
        self.panning_pointer = None;
    }

    /// Reports every contact that has now been held long enough to mean something else.
    ///
    /// A long press is the one reading of the touch stream that is produced by time passing rather
    /// than by anything arriving, so the frame has to ask. What it means is the platform's own
    /// convention and not an invention here: on a touch surface, pressing and holding is how a
    /// context menu is opened, and that is the event it is delivered as.
    pub(crate) fn advance_gestures(&mut self, wall: web_time::Instant, now: zgui_vocab::Timestamp) {
        if !self.gestures.awaits_deadline() {
            self.long_press_due = None;
            return;
        }
        let read = self.gestures.elapsed(now);
        // Recomputed from the recogniser after it has been given this frame's time, so a contact
        // that has just fired — or has just stopped being a candidate — leaves nothing installed.
        // The two clocks are reconciled here because this is the one place that holds both.
        self.long_press_due = self.gestures.next_deadline(now).map(|left| wall + left);
        for gesture in read {
            let zgui_input::Gesture::LongPress { at, .. } = gesture else {
                continue;
            };
            let Some(node) = self.node_at(at) else {
                continue;
            };
            self.synthesize(
                zgui_view_dom::id::to_view(node),
                zgui_vocab::EventKind::ContextMenu,
                now,
            );
        }
    }

    /// When a contact being held now becomes a long press, if one can.
    ///
    /// A held finger is **not** an animation, and answering it as one is the difference between a
    /// press-and-hold costing one wake and costing one wake per refresh interval for as long as it
    /// is held: nothing about the contact changes between the press and the half-second mark, so
    /// every frame in between draws the same pixels. This is the moment the recogniser actually
    /// owes an answer at, and it is the only wake a held contact is worth.
    pub(crate) fn gesture_deadline(&self) -> Option<web_time::Instant> {
        self.long_press_due
    }

    /// The innermost element under a point, in CSS pixels from the window's corner.
    fn node_at(&self, at: zgui_geom::Point<CssPx, zgui_geom::Css>) -> Option<NodeKey> {
        let document = self.document.borrow();
        let layout = self.layout.borrow();
        let filter = self.engine.filter();
        let world = zgui_input::World {
            document: &document,
            layout: &layout,
            hit: &self.hit,
            clips: &self.scene.clips,
            spatial: &self.scene.spatial,
            scale: Scale::new(self.scale),
            filter: &filter,
            overlay_shown: &|_| false,
        };
        let point = zgui_geom::Point::new(
            zgui_geom::DevicePx(at.x.0 * self.scale),
            zgui_geom::DevicePx(at.y.0 * self.scale),
        );
        world.chain_at(point).target()
    }

    /// Brings one element into view inside whatever contains it.
    ///
    /// This is what an accessibility action, a focus move and a `scroll_into_view` from a view all
    /// ask for, so it is public rather than reached through the command queue: the caller here
    /// already holds the window and is not inside a handler.
    pub fn scroll_into_view(&mut self, node: NodeKey, align: Align, behavior: Behavior) {
        let Some((container, to)) = self.aligned_offset(node, align) else {
            return;
        };
        self.place(container, to, behavior);
    }

    /// Puts one container at an offset, and marks it when that changed anything.
    ///
    /// A scroll to where the container already is marks nothing. Marking it anyway would damage the
    /// scrollport and redraw it identically, once per call — and a component that keeps a selected
    /// row in view calls this on every keystroke, most of which move nothing.
    fn place(
        &mut self,
        container: NodeKey,
        to: Point<zgui_geom::DevicePx, zgui_geom::Device>,
        behavior: Behavior,
    ) {
        // A frozen window does not move for anything, including a view asking outright and an
        // accessibility action bringing something into view. Leaving those two ways in would make
        // the page jump under a modal surface exactly as restyling the root did, only sometimes.
        if self.is_frozen(container) {
            return;
        }
        let before = self.scroll.borrow().offset_of(container);
        let moved = {
            let layout = self.layout.borrow();
            self.scroll
                .borrow_mut()
                .scroll_to(&layout, container, to, behavior)
        };
        let changed = match moved {
            Some(_) if behavior.animates() => self.scroll.borrow().is_animating(),
            Some(_) => self.scroll.borrow().offset_of(container) != before,
            None => false,
        };
        if changed {
            self.mark_scrolled(&[container]);
        }
    }

    /// Puts one container at an offset at once, from inside the frame that composes it.
    ///
    /// The same as [`Window::place`] with an instant behaviour, less the frame request: the
    /// fragment pass of this frame is still to run, and it composes the mark.
    pub(crate) fn place_in_frame(
        &mut self,
        container: NodeKey,
        to: Point<zgui_geom::DevicePx, zgui_geom::Device>,
    ) {
        if self.is_frozen(container) {
            return;
        }
        let before = self.scroll.borrow().offset_of(container);
        let moved = {
            let layout = self.layout.borrow();
            self.scroll
                .borrow_mut()
                .scroll_to(&layout, container, to, Behavior::Instant)
        };
        if moved.is_some() && self.scroll.borrow().offset_of(container) != before {
            let mut document = self.document.borrow_mut();
            zgui_scroll::mark::scrolled(&mut document, &[container]);
        }
    }

    /// Advances every smooth scroll and every elastic edge, and marks what moved.
    ///
    /// A gap longer than [`PARKED_FOR`] intervals is spent on nothing rather than on the motion,
    /// and that is the whole of what separates a slow frame from a window that had stopped. The
    /// frame that starts a motion is the frame that drained the event which started it, and the
    /// frame before *that* one may be however long ago the window last had anything to do — so a
    /// gap taken at face value hands a motion the whole of a park on its first step. A wheel turned
    /// on a window that has been still for four seconds arrives at its destination in the frame it
    /// was turned in, and an edge dragged past its end springs all the way back before anything is
    /// drawn: the motion happens inside one frame, damages nothing, and is indistinguishable from a
    /// scroll that does not animate at all.
    ///
    /// Below the bound the gap is kept exactly, because there it is a frame that took too long and
    /// the content has to be where the clock says it is. Nothing is clamped or spread: a motion is
    /// a function of the time that passed, and a window under load shows fewer steps of it rather
    /// than a slower one.
    pub(crate) fn advance_scroll(&mut self, now: Timestamp) {
        let since = self
            .last_frame
            .map(|previous| now.saturating_since(previous))
            .unwrap_or_default();
        self.last_frame = Some(now);
        if !self.is_scrolling() {
            return;
        }
        let elapsed = if since > self.refresh_interval() * PARKED_FOR {
            core::time::Duration::ZERO
        } else {
            since
        };
        if elapsed.is_zero() {
            return;
        }
        let touched = {
            let layout = self.layout.borrow();
            self.scroll.borrow_mut().advance(&layout, elapsed)
        };
        self.mark_scrolled(&touched);
    }

    /// Dispatches a `scroll` event on every container that moved during this frame.
    ///
    /// It runs after the fragment pass and before anything is painted, so a handler that
    /// repositions something in response is drawn in its final place in the frame the scroll
    /// happened in rather than one frame behind it.
    ///
    /// A container that moved several times in one frame — a wheel event and a smooth scroll's tick
    /// — is reported once, from where it started to where it ended.
    pub(crate) fn dispatch_scroll(&mut self, timestamp: Timestamp) {
        let moved = self.scroll.borrow_mut().take_moved();
        if moved.is_empty() {
            return;
        }
        // Kept before the log is consumed. What the renderer may be asked to translate is decided
        // at paint time, which is well after this, and this is the only place the frame's own
        // movements are enumerated.
        self.scrolled_this_frame.extend_from_slice(&moved);
        if self.scrollbars.is_overlay() {
            let now = self.clock.now();
            for scrolled in &moved {
                self.overlay.scrolled(scrolled.container, now);
            }
        }
        let scale = Scale::new(self.scale);
        for scrolled in moved {
            let (node, payload) = {
                let layout = self.layout.borrow();
                let node = scrolled.container;
                let Some(event) =
                    zgui_scroll::report::event(&layout, scrolled.container, scrolled.to, scale)
                else {
                    continue;
                };
                (node, Payload::Scroll(event))
            };
            let steps = {
                let document = self.document.borrow();
                let chain = zgui_input::HitChain::to_root(document.store(), node);
                let mut plan = zgui_input::dispatch::Plan::default();
                zgui_input::dispatch::resolve(
                    document.store(),
                    &chain,
                    EventKind::Scroll,
                    &mut plan,
                );
                plan.steps().to_vec()
            };
            if steps.is_empty() {
                continue;
            }
            crate::dispatch::run_discarding(
                self,
                &steps,
                EventKind::Scroll,
                Some(node),
                &payload,
                zgui_vocab::Modifiers::NONE,
                timestamp,
            );
        }
        // A handler's writes have to settle in this frame, exactly as an observation delivery's do,
        // or a virtualised list renders the rows it had before the scroll for one frame.
        self.gate.requests_serviced();
        zgui_reactive::flush();
        self.carry_out_commands(timestamp);
        self.restyle_and_relayout_after_delivery();
    }

    /// The containers a wheel over `from` acts on, innermost first.
    ///
    /// The window's own container is left out of it while the window is frozen, which is what
    /// makes a wheel, a trackpad and a key all leave the page where it is behind a modal surface
    /// without anything about the page having been restyled. Everything else in the chain is
    /// untouched: a list inside the page still takes what is aimed at it.
    fn scroll_chain(&self, from: NodeKey) -> Vec<NodeKey> {
        let mut chain = {
            let document = self.document.borrow();
            let layout = self.layout.borrow();
            zgui_input::dispatch::defaults::scroll_chain(document.store(), &layout, from).to_vec()
        };
        if let Some(frozen) = self.frozen_container() {
            chain.retain(|container| *container != frozen);
        }
        chain
    }

    /// Which container a `scroll_to` moves, and where to.
    fn destination(
        &self,
        node: NodeKey,
        target: zgui_view::ScrollTarget,
    ) -> Option<(NodeKey, Point<zgui_geom::DevicePx, zgui_geom::Device>)> {
        let align = match target {
            zgui_view::ScrollTarget::Offset(to) => {
                return Some((node, to));
            }
            zgui_view::ScrollTarget::By(delta) => {
                let container = node;
                let at = self.scroll.borrow().offset_of(container);
                return Some((
                    container,
                    Point::new(
                        zgui_geom::DevicePx(at.x.0 + delta.x.0),
                        zgui_geom::DevicePx(at.y.0 + delta.y.0),
                    ),
                ));
            }
            // An anchor names no destination of its own; it is kept by the layout pass.
            zgui_view::ScrollTarget::Anchor => return None,
            zgui_view::ScrollTarget::IntoView => Align::Nearest,
            zgui_view::ScrollTarget::IntoViewStart => Align::Start,
            zgui_view::ScrollTarget::IntoViewEnd => Align::End,
            zgui_view::ScrollTarget::IntoViewCenter => Align::Center,
            // A placement this build has never heard of moves as little as possible, which is what
            // every one of the named ones degrades to.
            _ => Align::Nearest,
        };
        self.aligned_offset(node, align)
    }

    /// Which container brings `node` into view, and the offset that does it.
    ///
    /// Measured from the resolved layout, so a node laid out for the first time by this frame's
    /// layout pass is found before the fragment pass has composed it. Sticky offsets and
    /// transforms are ignored. A node placed by line layout, which has no origin of its own, is
    /// measured from the fragments the last frame composed.
    fn aligned_offset(
        &self,
        node: NodeKey,
        align: Align,
    ) -> Option<(NodeKey, Point<zgui_geom::DevicePx, zgui_geom::Device>)> {
        // Bringing a node into view scrolls the thing that contains it, not the node itself.
        let container = {
            let document = self.document.borrow();
            let layout = self.layout.borrow();
            let mut chain =
                zgui_input::dispatch::defaults::scroll_chain(document.store(), &layout, node)
                    .into_iter()
                    .filter(|found| *found != node);
            chain.next()?
        };
        let layout = self.layout.borrow();
        let target_box = *layout.boxes_of(node).first()?;
        let container_box = *layout.boxes_of(container).first()?;
        let at = self.scroll.borrow().offset_of(container);
        let (target, port) = match zgui_layout::scroll_region::into_view::target_in(
            &layout,
            container_box,
            target_box,
        ) {
            Some((target, size)) => (target, Rect::new(at, size)),
            None => {
                let target = layout.fragments_of_box(target_box).first().copied()?;
                let port = layout.fragments_of_box(container_box).first().copied()?;
                (
                    layout.fragment(target)?.border_box,
                    layout.fragment(port)?.content_box(),
                )
            }
        };
        Some((
            container,
            zgui_scroll::into_view::offset_for(at, target, port, align),
        ))
    }

    /// Marks every container that moved, and asks for the frame that shows it.
    ///
    /// The request goes through both routes on purpose. A scroll raised inside a frame — a wheel
    /// event being drained, a motion advancing — is folded into the one request the frame's last
    /// phase makes; one raised from outside a frame, which is what an accessibility action and a
    /// `scroll_into_view` from an application both are, has nobody behind it and must ask the
    /// surface itself.
    fn mark_scrolled(&mut self, containers: &[NodeKey]) {
        if containers.is_empty() {
            return;
        }
        {
            let mut document = self.document.borrow_mut();
            zgui_scroll::mark::scrolled(&mut document, containers);
        }
        if !self.gate.request() {
            self.request_frame();
        }
    }
}

/// The scrolling system's name for a behaviour the view layer named.
///
/// Two enumerations rather than one because the view layer must not depend on the scrolling system,
/// and both are closed sets this one function keeps in step.
fn translate(behavior: zgui_view::ScrollBehavior) -> Behavior {
    match behavior {
        zgui_view::ScrollBehavior::Smooth => Behavior::Smooth,
        // Arriving at once is what every behaviour degrades to, including one this build has never
        // heard of: the content ends up where it was asked to be.
        _ => Behavior::Instant,
    }
}
