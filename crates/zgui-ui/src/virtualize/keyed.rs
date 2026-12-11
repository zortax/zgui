//! Building only the visible rows of a list whose rows are keyed and differ in height.

use std::collections::HashMap;
use std::hash::Hash;
use std::ops::Range;

use zgui::geom::{Device, DevicePx, Point, Rect, Size};
use zgui::prelude::*;
use zgui::reactive::{LocalStorage, RenderEffect};

use crate::virtualize::measured::{Extents, MeasuredWindow, anchor, follows_end, window_in};

/// The rows of a long list of keyed rows of any height that are worth building, followed live.
///
/// The counterpart of [`Virtualize`](crate::virtualize::Virtualize) for rows whose heights are
/// not known in advance, such as the messages of a chat. Every row has a key, and a row is
/// remembered by its key, so rows inserted before it leave it built and in place.
///
/// Construct one with the scroll container, the element the rows are children of, the keys of
/// every row and an estimated height. Build `window().indices()` of the rows in a keyed list
/// inside that element, give the element [`MeasuredWindow::lead`] and [`MeasuredWindow::trail`]
/// as its top and bottom padding, and bind each row's outermost element to the handle
/// [`KeyedVirtualize::measure`] gives for its key.
///
/// ```
/// use zgui::prelude::*;
/// use zgui::reactive::RwSignal;
/// use zgui::{component, view};
/// use zgui_ui::virtualize::KeyedVirtualize;
///
/// /// Ten thousand notes, of which a few dozen exist.
/// #[component]
/// fn Notes() -> impl IntoView {
///     let port = NodeRef::new();
///     let content = NodeRef::new();
///     let notes = RwSignal::new_local((0..10_000_u32).collect::<Vec<_>>());
///     let seen = KeyedVirtualize::new(port, content, notes.into(), |_: &u32| 48.0, 4);
///     let shown = move || {
///         let window = seen.window();
///         notes.with(|notes| notes[window.indices()].to_vec())
///     };
///
///     view! {
///         scroll(node_ref = port) {
///             column(
///                 node_ref = content,
///                 style:padding-top = move || Some(format!("{}px", seen.window().lead)),
///                 style:padding-bottom = move || Some(format!("{}px", seen.window().trail))
///             ) {
///                 for note in shown, key = |note: &u32| *note {
///                     column(node_ref = seen.measure(note)) {
///                         text {{format!("note {note}")}}
///                     }
///                 }
///             }
///         }
///     }
/// }
/// ```
///
/// # Heights
///
/// A row is counted at its estimate until it has been built once, and at its measured height from
/// then on, also after it is taken down again. The measurement is the row's border box, so the
/// rows are laid out one after the other with no gap or outer margin between them.
///
/// The window follows the scroll position and the rows' heights, and keeps the rows it has built
/// while they still cover the port and some overscan (see
/// [`measured_window`](crate::virtualize::measured_window)).
///
/// # Keeping the rows in place
///
/// When rows are inserted or removed before the row at the top of the port, the window is built
/// around that row, so it stays built. The engine's scroll anchoring then keeps it at the same
/// place on the screen, and the same holds when a built row above the port changes height. A
/// container scrolled to its very start is not anchored by the engine, so the list scrolls it by
/// the height of the inserted rows itself.
///
/// # Following the end
///
/// [`KeyedVirtualize::stick_to_end`] makes the list start at its end and stay there while new rows
/// arrive, until a scroll towards the start. A scroll back to the end follows it again.
pub struct KeyedVirtualize<K: 'static> {
    /// The window and where it was decided, recomputed whenever the inputs change.
    placement: Memo<Placement>,
    /// The window alone, so a scroll inside it wakes no reader.
    window: Memo<MeasuredWindow>,
    /// The measured heights and what the last placement decided.
    state: StoredValue<State<K>, LocalStorage>,
    /// Whether the list follows its end now.
    following: RwSignal<bool, LocalStorage>,
    /// Whether the list follows its end whenever it reaches it.
    sticky: StoredValue<bool, LocalStorage>,
    /// The scroll container.
    viewport: NodeRef,
}

impl<K: 'static> Clone for KeyedVirtualize<K> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<K: 'static> Copy for KeyedVirtualize<K> {}

/// The window and the scroll position, in CSS pixels, it was decided for.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
struct Placement {
    window: MeasuredWindow,
    /// How far the top of the port is below the top of the first row.
    offset: f32,
    /// How far a container at its very start has to be scrolled so that the row at the top of its
    /// port stays in place.
    correction: Option<f32>,
}

/// The container's geometry, as the last frame laid it out, in CSS pixels.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
struct Geometry {
    /// How far the top of the port is below the top of the first row.
    offset: f32,
    /// How far the container is scrolled.
    scrolled: f32,
    /// How tall the port is.
    port: f32,
    /// How tall the scrolled content is.
    content: f32,
}

/// The size of a row's element, once it has been laid out.
type Measured = Signal<Option<Size<DevicePx, Device>>, LocalStorage>;

/// What a [`KeyedVirtualize`] remembers between placements.
struct State<K> {
    /// The measured height of every row that has been built, in CSS pixels.
    heights: HashMap<K, f32>,
    /// Every row's height in the order of the keys, measured or estimated, with the totals that
    /// place the rows. Built again only when the keys change.
    extents: Extents,
    /// The index of every key in the keys [`State::extents`] was built for.
    index: HashMap<K, usize>,
    /// The generation of the keys [`State::extents`] was built for.
    extents_for: Option<u64>,
    /// The size of every row that is built now, as its element observes it, under the number of
    /// the handle that took the observation.
    sizes: HashMap<K, (u64, Measured)>,
    /// The number of the next handle [`KeyedVirtualize::measure`] gives out.
    handles: u64,
    /// The height of a row that has not been built.
    estimate: Box<dyn Fn(&K) -> f32>,
    /// The geometry of the last placement.
    geometry: Option<Geometry>,
    /// The generation of the keys of the last placement.
    generation: u64,
    /// Whether the keys changed since the geometry last did, so the geometry describes rows that
    /// are no longer there.
    stale: bool,
    /// The row at the top of the port, and how far the top of the port is below its top.
    anchor: Option<(K, f32)>,
    /// The window of the last placement.
    built: Option<Range<usize>>,
}

impl<K: Clone + Eq + Hash + 'static> State<K> {
    /// Records the height of every built row whose element has been measured, `scale` device
    /// pixels to the CSS pixel, subscribing to the measurements.
    fn record(&mut self, scale: f32) {
        for (key, (_, size)) in &self.sizes {
            let Some(Some(size)) = size.try_get() else {
                continue;
            };
            let height = size.height.0 / scale;
            if self.heights.insert(key.clone(), height) == Some(height) {
                continue;
            }
            if let Some(&index) = self.index.get(key)
                && index < self.extents.len()
            {
                self.extents.set(index, height);
            }
        }
    }

    /// Builds the extents and the index for `keys` again.
    fn rebuild(&mut self, keys: &[K], generation: u64) {
        self.index = keys
            .iter()
            .enumerate()
            .map(|(index, key)| (key.clone(), index))
            .collect();
        let index = &self.index;
        self.heights.retain(|key, _| index.contains_key(key));
        let (heights, estimate) = (&self.heights, &self.estimate);
        self.extents = Extents::read(
            keys.iter()
                .map(|key| heights.get(key).copied().unwrap_or_else(|| estimate(key))),
        );
        self.extents_for = Some(generation);
    }

    /// Decides the window for `keys` in `geometry`.
    fn place(
        &mut self,
        keys: &[K],
        geometry: Geometry,
        generation: u64,
        following: bool,
        overscan: usize,
    ) -> Placement {
        if self.geometry != Some(geometry) {
            self.geometry = Some(geometry);
            self.stale = false;
        }
        if self.generation != generation {
            self.generation = generation;
            self.stale = true;
            self.built = None;
        }
        if self.extents_for != Some(generation) {
            self.rebuild(keys, generation);
        }
        let extents = &self.extents;

        // While the keys are newer than the geometry, the row that was at the top of the port
        // stays where it was.
        let held = if self.stale && !following {
            self.anchor
                .as_ref()
                .and_then(|(key, below)| Some((*self.index.get(key)?, *below)))
        } else {
            None
        };
        let offset = match held {
            _ if following => (extents.total() - geometry.port).max(0.0),
            Some((index, below)) => extents.start_of(index) + below,
            None => geometry.offset,
        };
        if held.is_none() {
            self.anchor =
                anchor(extents, offset).map(|(index, below)| (keys[index].clone(), below));
        }

        let mut window = window_in(extents, geometry.port, offset, overscan, self.built.take());
        // The engine anchors a scrolled container, and only one at its start needs a hand. The
        // scroll is worked out from the heights the list knows, so no row above the held one is
        // built until it has been carried out.
        let shift = offset - geometry.offset;
        let correction = held
            .filter(|_| geometry.scrolled <= 0.0 && shift > 0.5)
            .map(|(index, _)| (index, shift));
        if let Some((index, _)) = correction
            && window.first < index
        {
            window.lead = extents.start_of(index);
            window.count -= index - window.first;
            window.first = index;
        }
        self.built = Some(window.indices());
        Placement {
            window,
            offset,
            correction: correction.map(|(_, shift)| shift),
        }
    }
}

impl<K: Clone + Eq + Hash + 'static> KeyedVirtualize<K> {
    /// Watches `viewport`, a scroll container whose rows are the children of `content`, one for
    /// each of `keys`.
    ///
    /// `estimate` is the height of a row that has not been built yet, in CSS pixels. `overscan` is
    /// how many rows to build beyond each edge of the port. The keys are unique.
    ///
    /// The handle observes the container and `content`, which is a share in each observation held
    /// for as long as the calling scope lives. It is taken when the handles bind, so calling this
    /// from a component's body is the ordinary way to use it.
    #[must_use]
    pub fn new(
        viewport: NodeRef,
        content: NodeRef,
        keys: Signal<Vec<K>, LocalStorage>,
        estimate: impl Fn(&K) -> f32 + 'static,
        overscan: usize,
    ) -> Self {
        let scroll = viewport.observe_scroll();
        let port = viewport.observe_border_box();
        let rows = content.observe_border_box();
        let state = StoredValue::new_local(State {
            heights: HashMap::new(),
            extents: Extents::default(),
            index: HashMap::new(),
            extents_for: None,
            sizes: HashMap::new(),
            handles: 0,
            estimate: Box::new(estimate),
            geometry: None,
            generation: 0,
            stale: false,
            anchor: None,
            built: None,
        });
        let following = RwSignal::new_local(false);
        let sticky = StoredValue::new_local(false);
        let generation = Memo::new(move |previous: Option<&u64>| {
            keys.track();
            previous.map_or(0, |previous| previous + 1)
        });

        let placement = Memo::new(move |_| {
            let (Some(position), Some(port), Some(rows), Some(generation), Some(following)) = (
                scroll.try_get(),
                port.try_get(),
                rows.try_get(),
                generation.try_get(),
                following.try_get(),
            ) else {
                return Placement::default();
            };
            let scale = scale_of(viewport);
            let geometry = Geometry {
                offset: below(port, rows).unwrap_or(position.offset.y.0) / scale,
                scrolled: position.offset.y.0 / scale,
                port: position.scrollport.height.0 / scale,
                content: position.content_size.height.0 / scale,
            };
            keys.try_with(|keys| {
                state
                    .try_update_value(|state| {
                        state.record(scale);
                        state.place(keys, geometry, generation, following, overscan)
                    })
                    .unwrap_or_default()
            })
            .unwrap_or_default()
        });
        let window = Memo::new(move |_| {
            placement
                .try_with(|placement| placement.window)
                .unwrap_or_default()
        });

        let correction = Memo::new(move |_| {
            placement
                .try_with(|placement| placement.correction)
                .flatten()
        });
        // Relative, because a relayout in the same frame carries an absolute scroll out again
        // after the engine has anchored the rows built by then. A second insertion before the
        // first is laid out grows the correction, and only the growth is scrolled.
        let corrected = StoredValue::new_local(0.0_f32);
        let correcting = RenderEffect::new(move |_| {
            let Some(total) = correction.try_get().flatten() else {
                corrected.set_value(0.0);
                return;
            };
            let by = total - corrected.get_value();
            corrected.set_value(total);
            viewport.scroll_to(
                ScrollTarget::By(Point::new(DevicePx(0.0), DevicePx(by * scale_of(viewport)))),
                ScrollBehavior::Instant,
            );
        });
        let previous = StoredValue::new_local(0.0_f32);
        let pinning = RenderEffect::new(move |_| {
            let Some(position) = scroll.try_get() else {
                return;
            };
            if !sticky.try_get_value().unwrap_or(false) {
                return;
            }
            let scale = scale_of(viewport);
            let offset = position.offset.y.0 / scale;
            let scrollable =
                (position.content_size.height.0 - position.scrollport.height.0) / scale;
            let was = following.get_untracked();
            let now = follows_end(was, previous.get_value(), offset, scrollable);
            previous.set_value(offset);
            if now != was {
                following.set(now);
            }
            if now && !position.is_at_end_vertically() {
                // Clamped to the real end when it is carried out.
                viewport.scroll_to(
                    ScrollTarget::Offset(Point::new(DevicePx(0.0), DevicePx(f32::MAX))),
                    ScrollBehavior::Instant,
                );
            }
        });
        // In the flush that changes the keys, so the rows that arrive are laid out at the end.
        let arriving = RenderEffect::new(move |_| {
            generation.track();
            if following.try_get_untracked().unwrap_or(false) {
                viewport.scroll_to(
                    ScrollTarget::Offset(Point::new(DevicePx(0.0), DevicePx(f32::MAX))),
                    ScrollBehavior::Instant,
                );
            }
        });
        on_cleanup_local(move || drop((correcting, pinning, arriving)));

        Self {
            placement,
            window,
            state,
            following,
            sticky,
            viewport,
        }
    }

    /// Makes the list start at its end and follow it while new rows arrive.
    ///
    /// A scroll towards the start stops following, and a scroll back to the end follows again.
    #[must_use]
    pub fn stick_to_end(self) -> Self {
        self.sticky.set_value(true);
        self.following.set(true);
        self
    }

    /// The rows worth building right now, subscribing to it.
    #[must_use]
    pub fn window(&self) -> MeasuredWindow {
        self.window.try_get().unwrap_or_default()
    }

    /// The same, without subscribing.
    #[must_use]
    pub fn window_untracked(&self) -> MeasuredWindow {
        self.window.try_get_untracked().unwrap_or_default()
    }

    /// Reports whether the list follows its end, subscribing to it.
    #[must_use]
    pub fn is_following(&self) -> bool {
        self.following.try_get().unwrap_or(false)
    }

    /// Scrolls to the end and follows it from now on.
    pub fn scroll_to_end(&self) {
        self.sticky.set_value(true);
        self.following.set(true);
        self.viewport.scroll_to(
            ScrollTarget::Offset(Point::new(DevicePx(0.0), DevicePx(f32::MAX))),
            ScrollBehavior::Instant,
        );
    }

    /// Whether the top of the port is less than `distance` CSS pixels below the start of the rows.
    ///
    /// The signal changes only when the answer does, so it suits loading more rows before the
    /// first one. A list whose rows all fit in the port is near its start.
    #[must_use]
    pub fn near_start(&self, distance: f32) -> Memo<bool> {
        let placement = self.placement;
        Memo::new(move |_| {
            placement
                .try_with(|placement| placement.offset < distance)
                .unwrap_or(false)
        })
    }

    /// A handle for the outermost element of the row `key`, which measures the row while the
    /// calling scope lives.
    ///
    /// Called from the row's own scope, so the observation ends when the row is taken down. The
    /// height it measured last is kept.
    #[must_use]
    pub fn measure(&self, key: K) -> NodeRef {
        let node = NodeRef::new();
        let size = node.observe_border_size();
        let Some(handle) = self.state.try_update_value(|state| {
            state.handles += 1;
            state.sizes.insert(key.clone(), (state.handles, size));
            state.handles
        }) else {
            return node;
        };
        let state = self.state;
        // A row built again under the same key can register before the old one goes.
        on_cleanup_local(move || {
            state.try_update_value(|state| {
                if state
                    .sizes
                    .get(&key)
                    .is_some_and(|(held, _)| *held == handle)
                {
                    state.sizes.remove(&key);
                }
            });
        });
        node
    }
}

/// How far the top of `port` is below the top of `rows`, in device pixels.
fn below(
    port: Option<Rect<DevicePx, Device>>,
    rows: Option<Rect<DevicePx, Device>>,
) -> Option<f32> {
    Some(port?.origin.y.0 - rows?.origin.y.0)
}

/// How many device pixels one CSS pixel is for `node`, or one when that is unknown.
fn scale_of(node: NodeRef) -> f32 {
    let scale = node.scale();
    if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    }
}
