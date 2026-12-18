//! Where boxes, their results and their fragments live.
//!
//! | Module | Contents |
//! |---|---|
//! | `resolved` | one box's geometry, restated in this framework's own units |
//! | `state` | one box's layout-time state: the engine's cache, and what it produced |
//! | `fragments` | the pieces boxes were painted as |
//! | `inline` | what an inline formatting context resolved to |
//! | `scroll` | which axes reserve a scrollbar gutter |
//! | `laid_out` | the viewport the results now held were produced for |
//! | `roster` | the boxes whose style puts them in a class some pass has to visit |

pub(crate) mod content;
pub(crate) mod engine_styles;
mod fragments;
mod inline;
pub mod laid_out;
mod resolved;
pub(crate) mod roster;
mod scroll;
pub(crate) mod state;
pub(crate) mod styles;

use rustc_hash::FxHashMap;
use zgui_arena::{ArenaKind, ChunkArena, DocumentId, DomainId, PagedVec};
use zgui_css::ComputedStyle;
use zgui_dom::NodeKey;
use zgui_dom::side::{BoxKey, BoxList};
use zgui_profile::{Counter, counter};

use crate::boxtree::absolute::Declared;
use crate::fragment::custom_properties::CustomProperties;
use crate::fragment::{FragKey, FragList, Fragment};
use crate::key::{named, slot};
use crate::node::box_node::BoxNode;
use crate::tree::store::content::{BoxContent, CustomBox, ReplacedBox};
use crate::tree::store::engine_styles::{EngineStyleId, EngineStyles};
use crate::tree::store::roster::{Roster, Rosters};
use crate::tree::store::state::BoxLayout;
use crate::tree::store::styles::{StyleSlot, StyleTable};

pub use crate::tree::store::resolved::ResolvedLayout;

/// Which of a document's arenas holds its boxes.
///
/// Every arena of a document indexes independently, so the same slot number occurs in all of them
/// at once; naming each arena once is what keeps a handle from resolving inside a key space it does
/// not belong to.
pub const BOX_ARENA: ArenaKind = match ArenaKind::new(1) {
    Some(kind) => kind,
    None => panic!("one is a valid arena kind"),
};

/// Which of a document's arenas holds its fragments.
pub const FRAGMENT_ARENA: ArenaKind = match ArenaKind::new(2) {
    Some(kind) => kind,
    None => panic!("two is a valid arena kind"),
};

/// Every box of one document, every box's result, and every fragment those results produced.
///
/// The store outlives a layout pass. What a pass borrows is the store plus whatever it needs to
/// measure content with; the boxes, the caches and the fragments stay put between frames, which is
/// what makes an incremental pass cheaper than a fresh one.
#[derive(Debug)]
pub struct LayoutStore {
    /// The box records.
    boxes: ChunkArena<BoxNode>,
    /// One entry per box, holding the engine's cache and the box's result.
    layout: PagedVec<BoxKey, Option<BoxLayout>, 64>,
    /// Intrinsics and identifiers held only by replaced boxes.
    replaced: PagedVec<BoxKey, Option<ReplacedBox>, 64>,
    /// Registry references held only by custom boxes.
    custom: PagedVec<BoxKey, Option<CustomBox>, 64>,
    /// Where each out-of-flow box was written, held only by re-parented boxes.
    declared: PagedVec<BoxKey, Option<Declared>, 64>,
    /// The boxes whose style puts them in a class some pass has to visit.
    rosters: Rosters,
    /// Every distinct computed style a live box holds, interned once each.
    styles: StyleTable,
    /// Which interned style each box holds.
    style_slots: PagedVec<BoxKey, Option<StyleSlot>, 64>,
    /// The engine styles boxes hold, one entry per distinct value.
    engine_styles: EngineStyles,
    /// Which engine style each box holds.
    engine_style: PagedVec<BoxKey, Option<EngineStyleId>, 64>,
    /// Boxes whose engine style is owed a refresh before the next pass reads it.
    engine_pending: Vec<BoxKey>,
    /// The boxes whose new style since the last fragment pass changed colours and nothing else.
    recoloured: rustc_hash::FxHashSet<BoxKey>,
    /// Containing-block boxes whose out-of-flow tail reordered during a box-tree splice since the
    /// last fragment pass, requiring `HitIndex` rebuild and `subtree_ink` damage.
    restacked_boxes: rustc_hash::FxHashSet<BoxKey>,
    /// Whether a style written since the last fragment pass carried no such proof.
    restyled_unproven: bool,
    /// The boxes queued for recomputation, deepest first.
    pub(crate) scheduler: cephal::schedule::Scheduler,
    /// The layout pass count, which the engine's cache tags its entries with.
    pub(crate) generation: u32,
    /// Boxes whose unrounded result was written this pass, with the result they held before.
    pub(crate) touched: Vec<(BoxKey, cephal::Layout)>,
    /// Boxes whose lines a pass broke, with the key of their shared paragraph.
    ///
    /// A probe may have moved the shaped form off the kept lines, and a kept pass may have broken
    /// a form other contexts share. See [`kept`](crate::inline::kept). Drained at the end of each
    /// layout pass.
    pub(crate) noted: Vec<(BoxKey, zgui_text::ParagraphKey)>,
    /// The buffers the restore at the end of a layout pass uses, kept between passes.
    pub(crate) kept_scratch: crate::inline::kept::Scratch,
    /// Boxes whose unrounded result moved in the last pass.
    changed: Vec<BoxKey>,
    /// Boxes carrying the chain bit, see [`crate::tree::dirty`].
    pub(crate) chain: Vec<BoxKey>,
    /// The box the document is laid out from.
    root: Option<BoxKey>,
    /// Which boxes each element generated, in document order.
    boxes_of_node: PagedVec<NodeKey, BoxList>,
    /// The fragment records.
    fragments: ChunkArena<Fragment>,
    /// The [`FragmentExtra`](crate::fragment::FragmentExtra) of each fragment whose record cannot
    /// state it, see [`LayoutStore::fragment_extra`].
    spilled: FxHashMap<FragKey, crate::fragment::FragmentExtra>,
    /// Fragments destroyed this frame, whose spilled entries go when the frame is recycled.
    spilled_retired: Vec<FragKey>,
    /// Which fragments each element's boxes produced.
    fragments_of_node: PagedVec<NodeKey, FragList>,
    /// The shaped paragraphs the document's inline formatting contexts resolved to.
    ///
    /// A fragment names a paragraph by its position here rather than by the key its glyphs are
    /// cached under, so that the identifier a fragment carries stays small and stays this store's
    /// to issue — there is one paragraph identity in the document, and it is this one.
    paragraphs: Vec<Option<ParagraphRecord>>,
    /// Shaping key to its compact document-local identifier.
    paragraph_index: FxHashMap<zgui_text::ParagraphKey, crate::fragment::ParagraphId>,
    /// Paragraph slots safe to reuse on a later frame.
    free_paragraphs: Vec<u32>,
    /// Paragraphs whose last inline resolution was released since the last fragment diff.
    unused_paragraphs: Vec<crate::fragment::ParagraphId>,
    /// Unique paragraph keys named by at least one current inline resolution.
    active_paragraphs: usize,
    /// Keys whose last current resolution went away since the last drain.
    released_paragraphs: Vec<zgui_text::ParagraphKey>,
    /// Whether more keys were released than `released_paragraphs` keeps.
    released_overflow: bool,
    /// The fragments destroyed since the last pass drained this list.
    ///
    /// A fragment ceases to exist for two quite different reasons — a box produced fewer pieces
    /// than last time, or the box itself was taken out of the tree — and only the first is
    /// something the walk that composes fragments ever sees. Recording both here, at the one place
    /// a fragment is actually destroyed, is what lets that walk take the names out of the hit index
    /// whether or not it ever visited the box they belonged to.
    retired: Vec<FragKey>,
    /// The fragments destroyed since the paint stage drained this list.
    ///
    /// The same names as [`LayoutStore::retired`], recorded twice because each drained list may
    /// have exactly one consumer: the fragment diff drains `retired` into the hit index, and the
    /// runtime drains this one into the paint cache, whose records live until the fragment does.
    /// The two run at different times — the diff inside every layout pass, the paint drain once
    /// before the emit walk — so a shared list would hand each name to whichever ran first.
    retired_paint: Vec<FragKey>,
    /// The boxes taken out of the tree since the last pass drained this list.
    ///
    /// Recorded for the same reason the fragments are, and read by whoever holds something *named
    /// after* a box: a coordinate system is named after the box that establishes it, and a walk that
    /// composes only what changed never visits a box that is no longer there to be told it has gone.
    /// Without this the names of deleted boxes are never given back, and the dense buffer they are
    /// the index of grows for the life of the process.
    retired_boxes: Vec<BoxKey>,
    /// How many boxes were added since the fragment pass last asked.
    born: u32,
    /// Every fragment whose filter chain reads pixels outside every rectangle it writes.
    ///
    /// Sparse: empty in almost every document, a handful of entries in one with a blurred dialog
    /// or a frosted header. It is maintained as fragments gain, lose or are destroyed with such an
    /// extent rather than rebuilt, because a fragment that did not change this frame is never
    /// revisited and rebuilding would lose it exactly when the content beneath it animates.
    read_extents: Vec<FragKey>,
    /// How many inline formatting contexts have been flattened into a shaper's string.
    flattenings: u64,
    /// The viewport the last root layout that ran to completion was asked for, by its bits.
    ///
    /// See [`laid_out`](crate::tree::store::laid_out) for what it is compared against and why it is
    /// held here rather than beside the pass.
    laid_out: Option<(u32, u32)>,
    /// The key of each copy of a shared paragraph, with the key of the paragraph it copies.
    ///
    /// See [`kept`](crate::inline::kept). An entry goes when the record of its copy is reclaimed.
    variant_bases: FxHashMap<zgui_text::ParagraphKey, zgui_text::ParagraphKey>,
}

#[derive(Clone, Copy, Debug)]
struct ParagraphRecord {
    key: zgui_text::ParagraphKey,
    users: u32,
    /// What a layout pass recorded about the lines of the users. Cleared when the last user goes.
    claim: Claim,
    /// The bits [`ParagraphRecord::claim`] names: a [`LinesKey`](crate::inline::kept::LinesKey)
    /// for [`Claim::Lines`], the [`BoxKey`] of the one user for [`Claim::Sole`].
    ///
    /// See [`kept`](crate::inline::kept). Held apart from [`ParagraphRecord::claim`], whose niche
    /// keeps a slot of the table at 24 bytes.
    claimed: u64,
}

/// What a paragraph record holds about the lines its users keep.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Claim {
    /// No layout pass recorded the lines.
    None,
    /// The paragraph has one user, and its lines are the lines that user keeps now.
    ///
    /// The key of those lines is computed only when a caller asks for it. A paragraph with one
    /// user is the common case, and every pass that breaks it again would hash all of its lines.
    Sole,
    /// The key of the lines every current user keeps.
    Lines,
}

const _: () = assert!(core::mem::size_of::<Option<ParagraphRecord>>() == 24);

impl LayoutStore {
    /// An empty store for one document.
    pub fn new(document: DocumentId) -> Self {
        let box_domain = DomainId::new(document, BOX_ARENA);
        let fragment_domain = DomainId::new(document, FRAGMENT_ARENA);
        Self {
            boxes: ChunkArena::new(box_domain),
            layout: PagedVec::for_domain(box_domain),
            replaced: PagedVec::for_domain(box_domain),
            custom: PagedVec::for_domain(box_domain),
            declared: PagedVec::for_domain(box_domain),
            rosters: Rosters::default(),
            styles: StyleTable::default(),
            style_slots: PagedVec::for_domain(box_domain),
            engine_styles: EngineStyles::default(),
            engine_style: PagedVec::for_domain(box_domain),
            engine_pending: Vec::new(),
            recoloured: rustc_hash::FxHashSet::default(),
            restacked_boxes: rustc_hash::FxHashSet::default(),
            restyled_unproven: false,
            scheduler: cephal::schedule::Scheduler::new(),
            generation: 1,
            touched: Vec::new(),
            noted: Vec::new(),
            kept_scratch: Default::default(),
            changed: Vec::new(),
            chain: Vec::new(),
            root: None,
            boxes_of_node: PagedVec::for_domain(zgui_dom::id::document_id::node_domain(document)),
            fragments: ChunkArena::new(fragment_domain),
            spilled: FxHashMap::default(),
            spilled_retired: Vec::new(),
            fragments_of_node: PagedVec::for_domain(zgui_dom::id::document_id::node_domain(
                document,
            )),
            paragraphs: Vec::new(),
            paragraph_index: FxHashMap::default(),
            free_paragraphs: Vec::new(),
            unused_paragraphs: Vec::new(),
            active_paragraphs: 0,
            released_paragraphs: Vec::new(),
            released_overflow: false,
            retired: Vec::new(),
            retired_paint: Vec::new(),
            retired_boxes: Vec::new(),
            born: 0,
            read_extents: Vec::new(),
            flattenings: 0,
            laid_out: None,
            variant_bases: FxHashMap::default(),
        }
    }

    /// The arena boxes are named in.
    pub fn box_domain(&self) -> DomainId {
        self.boxes.domain()
    }

    /// How many boxes are live.
    pub fn len(&self) -> u32 {
        self.boxes.len()
    }

    /// Whether the document generated no boxes.
    pub fn is_empty(&self) -> bool {
        self.boxes.is_empty()
    }

    /// How many box slots the arena is holding, live and awaiting recycling.
    ///
    /// The high-water mark rather than the live count, which is what makes it the figure to watch:
    /// [`LayoutStore::remove`] keeps a box readable until the frame is recycled, so a document that
    /// rebuilds its whole box tree holds two documents' worth of slots until that happens. A leak
    /// here — a removal never recycled — is invisible in [`LayoutStore::len`] and shows up only
    /// as this number climbing frame after frame.
    pub fn box_capacity(&self) -> u32 {
        self.boxes.capacity()
    }

    /// The box the document is laid out from, if the tree has been built.
    pub fn root(&self) -> Option<BoxKey> {
        self.root
    }

    /// The device scale factor the store was last lowered for, in device pixels per CSS pixel.
    pub fn scale(&self) -> f32 {
        self.styles.scale()
    }

    /// Makes `key` the box the document is laid out from.
    pub fn set_root(&mut self, key: BoxKey) {
        self.root = Some(key);
    }

    /// How many boxes were added since the last call, which then starts again from zero.
    ///
    /// The fragment pass reads it to tell the hit index how many pieces are about to arrive.
    pub fn take_born(&mut self) -> u32 {
        core::mem::take(&mut self.born)
    }

    /// Adds a box, and gives it an empty result to be laid out into.
    pub fn insert(&mut self, node: BoxNode) -> BoxKey {
        self.insert_with_content(node, BoxContent::default())
    }

    /// Adds a box together with the rare content payloads established while it was built.
    pub(crate) fn insert_with_content(&mut self, mut node: BoxNode, content: BoxContent) -> BoxKey {
        let source = node.source;
        let style = node.style.clone();
        node.painted = if content.custom.is_some() {
            crate::node::kind::PaintedContent::Custom
        } else if content.draws_vector {
            crate::node::kind::PaintedContent::Vector
        } else if content.replaced.is_some() {
            crate::node::kind::PaintedContent::Replaced
        } else {
            crate::node::kind::PaintedContent::Box
        };
        let key = named(self.boxes.insert(node));
        self.born = self.born.saturating_add(1);
        let slot = self.styles.intern(&style);
        self.style_slots.replace(key, Some(slot));
        self.layout.replace(key, Some(BoxLayout::default()));
        if let Some(replaced) = content.replaced {
            self.replaced.replace(key, Some(replaced));
        }
        if let Some(custom) = content.custom {
            self.custom.replace(key, Some(custom));
        }
        self.classify(key, &style);
        self.engine_pending.push(key);
        if let Some(source) = source {
            self.boxes_of_node.get_mut(source).push(key);
        }
        key
    }

    /// Puts a new computed style on a live box, and reports whether that changed the allocation.
    ///
    /// The only way a box's style is ever replaced, and one of the two places it is ever
    /// established. Assigning `node.style` directly would leave the rosters describing the style
    /// the box used to have: a button restyled from `width: auto` to `width: fit-content` would
    /// never be measured, and one restyled the other way would be measured for ever.
    ///
    /// The test is allocation identity rather than value equality, which is what the caller wants
    /// and is documented where it is relied on — see
    /// [`patch::style`](crate::boxtree::patch::style).
    pub fn set_style(&mut self, key: BoxKey, style: &ComputedStyle) -> bool {
        let Some(node) = self.boxes.get_mut(slot(key)) else {
            return false;
        };
        if crate::style::same_cascade(&node.style, style) {
            return false;
        }
        // A nested inline element paints into the lines it sits on. A run of text does not.
        let nested = node.kind == crate::node::kind::BoxKind::Element && node.is_nested_inline();
        let only_colours =
            !nested && crate::fragment::recolour::only_colours_differ(&node.style, style);
        let declared = self
            .style_slots
            .get(key)
            .copied()
            .flatten()
            .and_then(|slot| self.styles.declared(slot, &node.style));
        let sorted = (!only_colours).then(|| crate::fragment::stacking::sort_inputs(node));
        node.style = style.clone();
        if let Some(sorted) = sorted
            && crate::fragment::stacking::sort_inputs(node) != sorted
            && let Some(parent) = node.parent
        {
            self.forget_layout_order(parent);
        }
        let slot = self.styles.intern(style);
        let none = Some(CustomProperties::NONE);
        let proven = only_colours && declared == none && self.styles.declared(slot, style) == none;
        if let Some(held) = self.style_slots.replace(key, Some(slot)) {
            self.styles.release(held);
        }
        // A proven box keeps its rosters and its fragments. Its engine style is rebuilt all the
        // same: the released style may have taken the `calc()` expressions it names with it.
        self.engine_pending.push(key);
        if proven {
            self.recoloured.insert(key);
        } else {
            self.restyled_unproven = true;
            self.classify(key, style);
        }
        true
    }

    /// Whether every style written since the last fragment pass proved its box's fragments stand.
    pub(crate) fn recolours_stand(&self) -> bool {
        !self.restyled_unproven && !self.recoloured.is_empty()
    }

    /// Whether the style written on `key` changed colours and nothing else.
    pub(crate) fn recoloured(&self, key: BoxKey) -> bool {
        self.recoloured.contains(&key)
    }

    /// Forgets what the styles written so far proved, once a fragment pass has served them.
    pub(crate) fn forget_recolours(&mut self) {
        self.recoloured.clear();
        self.restyled_unproven = false;
    }

    /// Records that `key`'s out-of-flow tail order changed during a box-tree splice.
    pub(crate) fn mark_restacked(&mut self, key: BoxKey) {
        self.restacked_boxes.insert(key);
    }

    /// Whether `key`'s out-of-flow tail order changed since the last fragment pass.
    pub(crate) fn restacked(&self, key: BoxKey) -> bool {
        self.restacked_boxes.contains(&key)
    }

    /// Whether any box's out-of-flow tail order changed since the last fragment pass.
    pub(crate) fn has_restacked(&self) -> bool {
        !self.restacked_boxes.is_empty()
    }

    /// Clears splice-induced restack records once a fragment pass has served them.
    pub(crate) fn forget_restacked(&mut self) {
        self.restacked_boxes.clear();
    }

    /// The framework custom properties `style` declares, where `style` is the style of box `key`.
    ///
    /// Recorded once per distinct style, so that a reader on a per-frame path skips the reads of
    /// properties the style does not declare.
    ///
    /// [`CustomProperties::ALL`] for a box that holds no slot, or whose slot names a style other
    /// than `style`.
    pub fn custom_properties(&self, key: BoxKey, style: &ComputedStyle) -> CustomProperties {
        self.style_slots
            .get(key)
            .copied()
            .flatten()
            .and_then(|slot| self.styles.declared(slot, style))
            .unwrap_or(CustomProperties::ALL)
    }

    /// What the style of `key` says about its scrollbars, once its style has been lowered.
    pub fn bar_style(&self, key: BoxKey) -> Option<crate::style::bar::BarStyle> {
        let slot = self.style_slots.get(key).copied().flatten()?;
        self.styles.bar(slot)
    }

    /// The thickness of the overlay bars `key` draws over its content, per axis: the vertical bar
    /// as the width and the horizontal bar as the height.
    ///
    /// Zero on an axis that has no overlay bar: the bars are classic, the axis is not one a person
    /// scrolls, or its content fits.
    pub fn overlay_bars(
        &self,
        key: BoxKey,
    ) -> zgui_geom::Size<zgui_geom::DevicePx, zgui_geom::Device> {
        use zgui_geom::{DevicePx, Size};
        let none = Size::new(DevicePx(0.0), DevicePx(0.0));
        let Some(bar) = self
            .bar_style(key)
            .filter(|bar| bar.overlay && bar.thickness > 0.0)
        else {
            return none;
        };
        let Some(layout) = self.layout_of(key) else {
            return none;
        };
        let port = layout.content_box().size;
        let content = layout.content_size;
        let epsilon = crate::scroll_region::bar::EPSILON;
        let vertical = bar.scrolls.1 && content.height.0 > port.height.0 + epsilon;
        let horizontal = bar.scrolls.0 && content.width.0 > port.width.0 + epsilon;
        Size::new(
            DevicePx(if vertical { bar.thickness } else { 0.0 }),
            DevicePx(if horizontal { bar.thickness } else { 0.0 }),
        )
    }

    /// The style a box's interned slot names, if the box holds a slot.
    pub(crate) fn interned_style(&self, key: BoxKey) -> Option<&ComputedStyle> {
        let slot = self.style_slots.get(key).copied().flatten()?;
        Some(self.styles.style(slot))
    }

    /// Lowers every interned style that owes a lowering for `device`.
    pub(crate) fn ensure_lowered_styles(&mut self, device: crate::style::DeviceStyle) {
        if self.styles.ensure_lowered(device) {
            // Every template moved with the device, so every engine style is owed a refresh.
            self.engine_pending.clear();
            self.engine_pending.extend(self.keys());
        }
        self.ensure_engine_styles();
    }

    /// Refreshes every engine style owed a refresh.
    ///
    /// Every pass calls this after the lowerings are ensured and after every step that moves a
    /// box's variant — an intrinsic measurement, a gutter decision — so the engine reads what
    /// the box now is.
    pub(crate) fn ensure_engine_styles(&mut self) {
        while let Some(key) = self.engine_pending.pop() {
            self.refresh_engine_style(key);
        }
    }

    /// Turns the pass's touched list into [`LayoutStore::changed`].
    pub(crate) fn finish_pass(&mut self) {
        self.changed.clear();
        let touched = core::mem::take(&mut self.touched);
        for (key, before) in touched {
            if self
                .state(key)
                .is_some_and(|state| state.unrounded != before)
            {
                self.changed.push(key);
            }
        }
        counter::add(Counter::NodesChanged, self.changed.len() as u64);
    }

    /// The boxes whose unrounded result moved in the last pass.
    pub fn changed(&self) -> &[BoxKey] {
        &self.changed
    }

    /// Owes `key` a fresh engine style before the next pass reads it.
    ///
    /// Called wherever a box's variant moves: its formatting context, a replaced ratio, a gutter
    /// decision, or an intrinsic measurement.
    pub(crate) fn touch_engine_style(&mut self, key: BoxKey) {
        self.engine_pending.push(key);
    }

    /// Rebuilds one box's engine style from its lowering and its variant.
    fn refresh_engine_style(&mut self, key: BoxKey) {
        let Some(node) = self.boxes.get(slot(key)) else {
            return;
        };
        let Some(style_slot) = self.style_slots.get(key).copied().flatten() else {
            return;
        };
        let lowered = self.styles.lowered(style_slot);
        let natural_ratio = self.replaced.get(key).and_then(|it| it.as_ref()?.ratio);
        let state = self.layout.get(key).and_then(Option::as_ref);
        let gutter = state.map_or((false, false), |state| {
            let held = state.auto_scroll;
            match state.scroll_lock {
                Some(locked) => (held.0 || locked.0, held.1 || locked.1),
                None => held,
            }
        });
        let measured = state.map_or_else(Default::default, |state| crate::style::MeasuredSizes {
            horizontal: state.intrinsic[0],
            vertical: state.intrinsic[1],
        });
        let variant = crate::style::engine::variant(node, lowered, natural_ratio, gutter, measured);
        let style = crate::style::engine::engine_style(lowered, &variant);
        let scroll_container = style.is_scroll_container();
        let id = self.engine_styles.intern(style);
        if let Some(state) = self.layout.get_mut(key).as_mut() {
            state.scroll_container = scroll_container;
        }
        if let Some(held) = self.engine_style.replace(key, Some(id)) {
            self.engine_styles.release(held);
        }
    }

    /// How many distinct engine styles the boxes hold.
    pub fn interned_engine_styles(&self) -> usize {
        self.engine_styles.live()
    }

    /// The read-only half of the store, beside the layout column borrowed for writing.
    ///
    /// This split is what a parallel batch runs on: the workers' exclusive borrows are carved out
    /// of the returned column, and everything structural — boxes, styles, replaced content — is
    /// shared through [`Structure`], which the borrow checker can see touches no layout state.
    pub(crate) fn split_for_batch(
        &mut self,
    ) -> (&mut PagedVec<BoxKey, Option<BoxLayout>, 64>, Structure<'_>) {
        (
            &mut self.layout,
            Structure {
                boxes: &self.boxes,
                styles: &self.styles,
                engine_styles: &self.engine_styles,
                engine_style: &self.engine_style,
                replaced: &self.replaced,
                root: self.root,
                variant_bases: &self.variant_bases,
            },
        )
    }

    /// The same read surface over a store that is not split, for the serial pass.
    pub(crate) fn structure(&self) -> Structure<'_> {
        Structure {
            boxes: &self.boxes,
            styles: &self.styles,
            engine_styles: &self.engine_styles,
            engine_style: &self.engine_style,
            replaced: &self.replaced,
            root: self.root,
            variant_bases: &self.variant_bases,
        }
    }

    /// How many `calc()` expressions the lowerings hold.
    pub fn interned_calcs(&self) -> usize {
        self.styles.interned_calcs()
    }

    /// How many distinct computed styles are interned.
    pub fn interned_styles(&self) -> usize {
        self.styles.live()
    }

    /// Records which style-defined classes a box belongs to, and enrols it in the ones it has
    /// joined.
    ///
    /// Called from the two places a box's style is established: [`LayoutStore::insert`] and
    /// [`LayoutStore::set_style`]. The membership bits are written unconditionally so that a box
    /// leaving a class is recorded at once; the list is only appended to, because a box that is
    /// already a member is already in it and the entries for boxes that have left are compacted
    /// away by whoever next walks the list.
    fn classify(&mut self, key: BoxKey, style: &ComputedStyle) {
        let content = crate::intrinsic::keywords::axes_of(style);
        let overflow = crate::style::convert::overflow::undecided_axes(style);
        let Some(state) = self.layout.get_mut(key).as_mut() else {
            return;
        };
        let joined_content = content != [false, false] && state.content_axes == [false, false];
        let joined_overflow =
            overflow != (false, false) && state.undecided_overflow == (false, false);
        state.content_axes = content;
        state.undecided_overflow = overflow;
        if joined_content {
            self.rosters.content.push(key);
        }
        if joined_overflow {
            self.rosters.overflow.push(key);
        }
    }

    /// Whether no box in the document is written with a content keyword.
    pub(crate) fn no_content_keywords(&self) -> bool {
        self.rosters.content.is_empty()
    }

    /// Whether no box in the document has an undecided gutter.
    pub(crate) fn no_undecided_overflow(&self) -> bool {
        self.rosters.overflow.is_empty()
    }

    /// Takes the content-keyword roster for the duration of one pass over it.
    pub(crate) fn take_content_roster(&mut self) -> Roster {
        Roster::take(&mut self.rosters.content)
    }

    /// Puts it back, compacted.
    pub(crate) fn restore_content_roster(&mut self, roster: Roster) {
        roster.restore(&mut self.rosters.content);
    }

    /// Takes the undecided-overflow roster for the duration of one pass over it.
    pub(crate) fn take_overflow_roster(&mut self) -> Roster {
        Roster::take(&mut self.rosters.overflow)
    }

    /// Puts it back, compacted.
    pub(crate) fn restore_overflow_roster(&mut self, roster: Roster) {
        roster.restore(&mut self.rosters.overflow);
    }

    /// Which axes of a box are written with a content keyword, as the roster recorded it.
    pub(crate) fn content_axes(&self, key: BoxKey) -> [bool; 2] {
        self.state(key).map_or([false, false], |it| it.content_axes)
    }

    /// Which axes of a box have an undecided gutter, as the roster recorded it.
    pub(crate) fn undecided_overflow(&self, key: BoxKey) -> (bool, bool) {
        self.state(key)
            .map_or((false, false), |it| it.undecided_overflow)
    }

    /// The record for one box.
    pub fn get(&self, key: BoxKey) -> Option<&BoxNode> {
        self.boxes.get(slot(key))
    }

    /// The record for one box, for modification.
    ///
    /// The write can change the box's child list and where the box sorts among its siblings, so
    /// the box and its parent forget whether their children paint in layout order.
    pub fn get_mut(&mut self, key: BoxKey) -> Option<&mut BoxNode> {
        if let Some(parent) = self.boxes.get(slot(key))?.parent {
            self.forget_layout_order(parent);
        }
        let node = self.boxes.get_mut(slot(key))?;
        node.layout_order.clear();
        Some(node)
    }

    /// Clears the memo of whether `key`'s children paint in layout order.
    fn forget_layout_order(&mut self, key: BoxKey) {
        if let Some(node) = self.boxes.get_mut(slot(key)) {
            node.layout_order.clear();
        }
    }

    /// The record for one box, which must exist.
    ///
    /// # Panics
    ///
    /// If the key names no live box.
    pub fn node(&self, key: BoxKey) -> &BoxNode {
        self.get(key).expect("a live box key")
    }

    /// Whether a key names a live box.
    pub fn contains(&self, key: BoxKey) -> bool {
        self.boxes.contains_key(slot(key))
    }

    /// Removes one box. Its record stays readable until the frame is recycled.
    pub fn remove(&mut self, key: BoxKey) -> bool {
        self.retired_boxes.push(key);
        if let Some(parent) = self.get(key).and_then(|node| node.parent) {
            self.forget_layout_order(parent);
        }
        // The pieces this box was painted as cease to exist with it, and everything that named
        // them — the read-extent registry, the element's own list — has to be told.
        self.clear_fragments(key);
        if let Some(source) = self.get(key).and_then(|node| node.source) {
            self.boxes_of_node
                .get_mut(source)
                .retain(|&mut it| it != key);
        }
        self.take_inline_resolution(key);
        if let Some(slot) = self.style_slots.replace(key, None) {
            self.styles.release(slot);
        }
        if let Some(id) = self.engine_style.replace(key, None) {
            self.engine_styles.release(id);
        }
        // A queued box that is gone is skipped by the scheduler through its missing state.
        self.layout.clear(key);
        self.replaced.clear(key);
        self.custom.clear(key);
        self.declared.clear(key);
        if self.root == Some(key) {
            self.root = None;
        }
        self.boxes.remove(slot(key))
    }

    /// Takes the boxes removed since the last call, leaving the list empty.
    ///
    /// Drained rather than read so that each removed box is handed out exactly once: a second
    /// reader would give back a name a third party has since been issued.
    pub fn drain_retired_boxes(&mut self) -> Vec<BoxKey> {
        core::mem::take(&mut self.retired_boxes)
    }

    /// Where an out-of-flow box was written, or `None` for a box that was not re-parented.
    pub fn declared(&self, key: BoxKey) -> Option<Declared> {
        self.declared.get(key).copied().flatten()
    }

    /// Records where an out-of-flow box was written.
    pub(crate) fn set_declared(&mut self, key: BoxKey, declared: Option<Declared>) {
        if let Some(parent) = self.get(key).and_then(|node| node.parent) {
            self.forget_layout_order(parent);
        }
        self.declared.replace(key, declared);
    }

    /// Drops this frame's removed boxes and fragments and returns their slots to the allocator.
    pub fn recycle(&mut self) {
        crate::boxtree::anonymous::forget_synthesised();
        self.boxes.recycle();
        self.fragments.recycle();
        if self.spilled.is_empty() {
            self.spilled_retired.clear();
        } else {
            for key in self.spilled_retired.drain(..) {
                self.spilled.remove(&key);
            }
        }
        self.layout.compact_by(Option::is_none);
        self.replaced.compact_by(Option::is_none);
        self.custom.compact_by(Option::is_none);
        self.declared.compact_by(Option::is_none);
        self.style_slots.compact_by(Option::is_none);
    }

    /// The boxes one element generated, in document order.
    pub fn boxes_of(&self, node: NodeKey) -> &[BoxKey] {
        self.boxes_of_node.get(node).map_or(&[], |list| &list[..])
    }

    /// Walks every live box, in no particular order.
    pub fn keys(&self) -> Vec<BoxKey> {
        self.structure().keys()
    }
}

/// The store without its layout column: what a batch worker may read while the column is carved.
///
/// A view of shared borrows, so it is [`Copy`] and crosses into worker closures freely. Every
/// method here reads structure alone; per-box layout state goes through the worker's own
/// exclusive borrows, which is the whole point of the split.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Structure<'a> {
    /// The box records.
    boxes: &'a ChunkArena<BoxNode>,
    /// The interned styles and their lowerings.
    styles: &'a StyleTable,
    /// The engine styles boxes hold.
    engine_styles: &'a EngineStyles,
    /// Which engine style each box holds.
    engine_style: &'a PagedVec<BoxKey, Option<EngineStyleId>, 64>,
    /// Intrinsics and identifiers held only by replaced boxes.
    replaced: &'a PagedVec<BoxKey, Option<ReplacedBox>, 64>,
    /// The box the document is laid out from.
    root: Option<BoxKey>,
    /// The key each copy of a shared paragraph copies.
    variant_bases: &'a FxHashMap<zgui_text::ParagraphKey, zgui_text::ParagraphKey>,
}

impl<'a> Structure<'a> {
    /// The key of the paragraph that `key` is a copy of, if it is a copy.
    pub(crate) fn variant_base(
        &self,
        key: zgui_text::ParagraphKey,
    ) -> Option<zgui_text::ParagraphKey> {
        self.variant_bases.get(&key).copied()
    }

    /// The record for one box.
    pub(crate) fn get(&self, key: BoxKey) -> Option<&'a BoxNode> {
        self.boxes.get(slot(key))
    }

    /// The record for one box, which must exist.
    ///
    /// # Panics
    ///
    /// If the key names no live box.
    pub(crate) fn node(&self, key: BoxKey) -> &'a BoxNode {
        self.get(key).expect("a live box key")
    }

    /// A live box's style as the incremental engine reads it.
    ///
    /// # Panics
    ///
    /// If the key names no live box, or no pass has refreshed the engine styles yet.
    pub(crate) fn engine_style(&self, key: BoxKey) -> &'a cephal::Style {
        let id = self
            .engine_style
            .get(key)
            .copied()
            .flatten()
            .expect("a live box holds an engine style");
        self.engine_styles.get(id)
    }

    /// The same, with the parent sizes the style resolves against.
    ///
    /// # Panics
    ///
    /// If the key names no live box, or no pass has refreshed the engine styles yet.
    pub(crate) fn engine_style_with_dependency(
        &self,
        key: BoxKey,
    ) -> (&'a cephal::Style, cephal::Size<bool>) {
        let id = self
            .engine_style
            .get(key)
            .copied()
            .flatten()
            .expect("a live box holds an engine style");
        self.engine_styles.with_dependency(id)
    }

    /// A live box's engine style with its lengths resolved, if none of them is relative.
    ///
    /// # Panics
    ///
    /// If the key names no live box, or no pass has refreshed the engine styles yet.
    pub(crate) fn engine_style_plan(
        &self,
        key: BoxKey,
    ) -> Option<&'a cephal::compute::plan::StylePlan> {
        let id = self
            .engine_style
            .get(key)
            .copied()
            .flatten()
            .expect("a live box holds an engine style");
        self.engine_styles.plan(id)
    }

    /// Resolves a `calc()` identifier a template embedded.
    pub(crate) fn resolve_calc_id(&self, id: cephal::style::CalcId, basis: f32) -> f32 {
        self.styles.resolve_calc_id(id, basis)
    }

    /// The handle of `<base>-start` or `<base>-end`, if a grid names such a line.
    pub(crate) fn suffixed_ident(
        &self,
        base: cephal::style::Ident,
        suffix: cephal::tree::IdentSuffix,
    ) -> Option<cephal::style::Ident> {
        self.styles.suffixed_ident(base, suffix)
    }

    /// The replaced-content record one box holds, if it is a replaced box.
    pub(crate) fn replaced(&self, key: BoxKey) -> Option<&'a ReplacedBox> {
        self.replaced.get(key)?.as_ref()
    }

    /// Walks every live box, in no particular order.
    pub(crate) fn keys(&self) -> Vec<BoxKey> {
        let mut keys = Vec::new();
        if let Some(root) = self.root {
            let mut stack = vec![root];
            while let Some(key) = stack.pop() {
                keys.push(key);
                stack.extend(self.node(key).children.iter().copied());
            }
        }
        keys
    }
}

#[cfg(test)]
mod tests;
