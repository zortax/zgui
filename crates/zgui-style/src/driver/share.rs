//! Computed styles kept by rule chain, so that an element whose cascade result equals a kept one
//! takes the groups of the kept one.
//!
//! The engine shares styles through its sharing cache, which holds the last few elements of one
//! tree level, and through a lookup by rule node, which needs the same parent style. Neither
//! reaches cells under rows of different styles when the rows have more cells than the cache
//! holds: each cell cascades to a style of its own, and each of those holds its own copy of every
//! group its rules wrote. Keyed by rule chain and kept from one restyle to the next, this table
//! finds those cells again, and it finds rows mounted on a later frame too.
//!
//! Only the first cascade of an element is looked up. A restyle keeps the engine's result: a
//! restyle often touches every element of a list, and a comparison for each of them costs more
//! time than the sharing gives back.
//!
//! An element takes kept groups only when the two styles are equal in every field, so the swap
//! changes identities and nothing else. Equal groups paint, lay out and inherit the same, so every
//! key that is read from group identities stays a proof of equality.
//!
//! # A style is given whole to one place
//!
//! The engine shares a style between cousins when their parents hold one style, on the guarantee
//! that every class up both parent chains is the same. Two elements that hold one primary style
//! must thus be in the same place: the same parent style, name, classes, identifier and state.
//!
//! The table keeps that guarantee. Each style it gives whole is filed under the place of the
//! element that took it, and a later element takes it whole only from the same place. An element
//! in another place, whose style has the same values, takes the kept groups in a style of its
//! own. No element is marked, so the engine shares between the cousins under each of them. Rows
//! that are mounted again find the styles of the rows before them, with the same identities, and
//! each key that is read from a style identity then finds what it filed.
//!
//! A parent the engine walked past without a restyle does not speak for its classes through its
//! style. A place under such a parent names the parent element, so only the children of that one
//! element share.
//!
//! A parent with a style of its own, which stands at no place, is held by no later parent. A
//! style filed under it is never found again, so its children file none: each takes the kept
//! groups in a style of its own, and a list of rows that each hold their own style leaves nothing
//! in the table when it goes.
//!
//! A `display: contents` element is never given a style from the table: its children take their
//! layout parent from further up, and the engine's lookup by rule node reads only the parent
//! style.
//!
//! # The text group keeps its identity
//!
//! The group that holds the text colour is the one exception. A run of text claims its brush slot
//! against the identity of that group, and a shaped paragraph is keyed by its brush slot. Two
//! paragraphs with one key share one shaped form, and a shaped form holds the lines of one width
//! at a time. So a style that can hold text keeps its own text group: two equal labels in boxes of
//! different widths then keep two paragraphs, as they did before they were shared. Such a style
//! takes the kept style whole only when the text group is already the same allocation, and a new
//! style made of the kept groups and its own text group otherwise.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, MutexGuard};

use rustc_hash::FxHashMap;
use selectors::Element as _;
use servo_arc::Arc as ServoArc;
use smallvec::SmallVec;
use style::dom::TElement;
use style::properties::{ComputedValues, ComputedValuesInner, style_structs};
use style::rule_tree::StrongRuleNode;
use style::selector_parser::{EAGER_PSEUDO_COUNT, PseudoElement};
use style::style_resolver::ResolvedElementStyles;
use zgui_css::MAX_STYLE_THREADS;
use zgui_dom::Node;

/// How many distinct styles are kept per rule chain.
///
/// One chain cascades to several styles when the elements that match it inherit different values.
/// Each style that arrives compares itself with every kept one, so the bound is also the most
/// comparisons a cascade result pays for.
const PER_CHAIN: usize = 4;

/// The least number of kept styles at which a sweep runs.
const SWEEP_FLOOR: usize = 256;

/// The styles kept for one worker.
#[derive(Default)]
struct Kept {
    /// The styles, by the rule chain they were cascaded from.
    by_rules: FxHashMap<StrongRuleNode, SmallVec<[ServoArc<ComputedValues>; 1]>>,
    /// How many styles the map holds.
    len: usize,
}

/// What an element took from a kept style.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Took {
    /// The kept style itself, which the caller gives on in a style of its own.
    Whole,
    /// A new style made of the kept groups and the element's own text group.
    Groups,
}

impl Kept {
    /// The groups of a kept style equal to `style`, or `None` when `style` stays as it is.
    ///
    /// `holds_text` keeps the identity of the text group, as the module documentation describes.
    /// A kept style equal to `style` that only the table holds is replaced with `style`: taking
    /// its groups frees nothing, and the elements after this one that hold `style` already then
    /// find it as it is.
    fn share(
        &mut self,
        style: &ServoArc<ComputedValues>,
        holds_text: bool,
    ) -> Option<(ServoArc<ComputedValues>, Took)> {
        if style.visited_style().is_some() || style.attribute_references.is_some() {
            return None;
        }
        let rules = style.rules.as_ref()?;
        let Some(chain) = self.by_rules.get_mut(rules) else {
            self.by_rules
                .insert(rules.clone(), smallvec::smallvec![ServoArc::clone(style)]);
            self.len += 1;
            return None;
        };
        if let Some(found) = chain.iter_mut().find(|held| same_values(held, style)) {
            if ServoArc::ptr_eq(found, style) {
                return None;
            }
            if found.is_unique() {
                *found = ServoArc::clone(style);
                return None;
            }
            if !holds_text || core::ptr::eq(found.get_inherited_text(), style.get_inherited_text())
            {
                return Some((ServoArc::clone(found), Took::Whole));
            }
            return Some((with_own_text(found, style), Took::Groups));
        }
        if chain.len() >= PER_CHAIN {
            chain.remove(0);
        } else {
            self.len += 1;
        }
        chain.push(ServoArc::clone(style));
        None
    }
}

/// Where an element stands, as far as a selector can tell two elements apart from above.
///
/// Two elements in one place match each rule of their descendants alike, apart from the rules the
/// engine checks again for each element.
#[derive(Clone, PartialEq, Eq, Hash)]
struct Place {
    /// The rule chain the element's style was cascaded from.
    rules: StrongRuleNode,
    /// The parent, by style or by element.
    parent: Above,
    /// The element's local name.
    name: zgui_dom::node::element::ElementName,
    /// The element's namespace.
    namespace: zgui_interned::NamespaceId,
    /// The element's classes. Equal class lists of one document have one span.
    classes: zgui_dom::node::element::ClassSpan,
    /// The element's identifier.
    id: Option<zgui_interned::Ident>,
    /// The element's interaction state.
    state: u64,
}

/// What stands above a place.
#[derive(Clone, PartialEq, Eq, Hash)]
enum Above {
    /// Each parent that holds the primary style at this address, where the engine shares between
    /// the children of such parents. [`Placed`] holds that style, so the address names it while
    /// the entry stands.
    Style(usize),
    /// One parent element. The engine walked past it without a restyle, so its style does not
    /// speak for its classes, and only its own children share.
    Element(zgui_dom::NodeKey),
    /// Nothing: the element has no styled parent.
    Root,
}

/// The styles given whole, by place.
#[derive(Default)]
struct Places {
    /// The style at each place.
    by_place: FxHashMap<Place, Placed>,
    /// The addresses of the styles in `by_place`. Each is held there, so no address is used
    /// again while it is listed.
    styles: rustc_hash::FxHashSet<usize>,
}

impl Places {
    /// Files `entry` at `place`.
    fn insert(&mut self, place: Place, entry: Placed) {
        self.styles.insert(address(&entry.style));
        if let Some(previous) = self.by_place.insert(place, entry) {
            // One place holds one style and one style stands at one place.
            self.styles.remove(&address(&previous.style));
        }
    }

    /// Keeps the entries `keep` accepts.
    fn retain(&mut self, mut keep: impl FnMut(&Placed) -> bool) {
        let styles = &mut self.styles;
        self.by_place.retain(|_, entry| {
            let kept = keep(entry);
            if !kept {
                styles.remove(&address(&entry.style));
            }
            kept
        });
    }
}

/// The address of `style`, which names it while something holds it.
fn address(style: &ComputedValues) -> usize {
    core::ptr::from_ref(style) as usize
}

/// The style given whole at one place.
struct Placed {
    /// The style.
    style: ServoArc<ComputedValues>,
    /// The parent style the place names by address, held so that address is not used again.
    _parent: Option<ServoArc<ComputedValues>>,
    /// The sweep count at the last use.
    used: u32,
}

/// The kept styles, one table per worker so that no two workers wait on the same lock.
///
/// A style one worker keeps is not found by another. A traversal that splits a list across
/// workers keeps at most one copy per worker of each style.
pub(crate) struct SharedStyles {
    /// The tables, one per worker index the pool can produce plus one for the calling thread.
    workers: Vec<Mutex<Kept>>,
    /// The style given whole at each place. One table for all workers, so a row that is mounted
    /// again finds its style whichever worker cascades it.
    placed: Mutex<Places>,
    /// How many sweeps ran.
    sweeps: AtomicU32,
    /// How many styles were kept after the last sweep.
    swept_to: usize,
}

impl Default for SharedStyles {
    fn default() -> Self {
        Self {
            workers: (0..=MAX_STYLE_THREADS)
                .map(|_| Mutex::new(Kept::default()))
                .collect(),
            placed: Mutex::new(Places::default()),
            sweeps: AtomicU32::new(0),
            swept_to: 0,
        }
    }
}

impl SharedStyles {
    /// Gives each style of `styles`, the first cascade of `element`, the groups of a kept style
    /// equal to it, or keeps it for the elements after this one, and returns how many it replaced.
    ///
    /// The primary style and each eager pseudo-element style are looked up on their own. A
    /// primary style the engine already took from another element through its rule node is left
    /// as it is.
    ///
    /// An element that holds an inline style, runs an animation, is a link, or is not matched
    /// against author rules is left alone: its chain or its style is its own, and keeping it would
    /// only fill the table.
    pub(crate) fn share(
        &self,
        element: Node<'_>,
        context: &style::context::SharedStyleContext<'_>,
        styles: &mut ResolvedElementStyles,
    ) -> usize {
        if element.implemented_pseudo_element().is_some()
            || element.style_attribute().is_some()
            || !element.matches_user_and_content_rules()
            || element.is_link()
        {
            return 0;
        }
        let ui = styles.primary.style().get_ui();
        if (ui.specifies_animations() || ui.specifies_transitions())
            && element.has_animations(context)
        {
            return 0;
        }
        let mut kept = None;
        let mut replaced = 0;

        let primary = &mut styles.primary;
        if !primary.reused_via_rule_node && !primary.style().get_box().clone_display().is_contents()
        {
            replaced += match Standing::of(element, &primary.style.0) {
                Standing::Placed(place, parent) => {
                    self.share_placed(place, parent, primary, &mut kept)
                }
                Standing::Alone => self.share_groups(primary, &mut kept),
            };
        }

        for index in 0..EAGER_PSEUDO_COUNT {
            let pseudo = PseudoElement::from_eager_index(index);
            // Only generated content lays out text of its own.
            let holds_text = matches!(pseudo, PseudoElement::Before | PseudoElement::After);
            let Some(style) = styles.pseudos.as_array()[index].as_ref() else {
                continue;
            };
            if let Some((style, _)) = self.kept(&mut kept).share(style, holds_text) {
                styles.pseudos.set(&pseudo, style);
                replaced += 1;
            }
        }
        replaced
    }

    /// Gives `primary` the style filed at `place`, or files a style there, and returns how many
    /// styles it replaced.
    fn share_placed<'s>(
        &'s self,
        place: Place,
        parent: Option<ServoArc<ComputedValues>>,
        primary: &mut style::style_resolver::PrimaryStyle,
        kept: &mut Option<MutexGuard<'s, Kept>>,
    ) -> usize {
        let sweeps = self.sweeps.load(Ordering::Relaxed);
        let mut placed = self.placed.lock().unwrap_or_else(|held| held.into_inner());
        if let Above::Style(parent) = place.parent
            && !placed.styles.contains(&parent)
        {
            // The parent holds a style of its own, which no later parent holds again. A style
            // filed under it is never found, so none is filed.
            drop(placed);
            return self.share_groups(primary, kept);
        }
        // The values are compared too. The place and the parent style decide the cascade, and a
        // difference here is then a value this key does not read.
        if let Some(entry) = placed.by_place.get_mut(&place)
            && same_values(&entry.style, &primary.style.0)
        {
            entry.used = sweeps;
            if ServoArc::ptr_eq(&entry.style, &primary.style.0) {
                return 0;
            }
            primary.style.0 = ServoArc::clone(&entry.style);
            return 1;
        }
        let replaced = self.share_groups(primary, kept);
        placed.insert(
            place,
            Placed {
                style: ServoArc::clone(&primary.style.0),
                _parent: parent,
                used: sweeps,
            },
        );
        replaced
    }

    /// Gives `primary` the groups of a kept style equal to it in a style of its own, and returns
    /// how many styles it replaced.
    ///
    /// The kept style itself can stand at another place, so it is never given whole here.
    fn share_groups<'s>(
        &'s self,
        primary: &mut style::style_resolver::PrimaryStyle,
        kept: &mut Option<MutexGuard<'s, Kept>>,
    ) -> usize {
        match self.kept(kept).share(&primary.style.0, true) {
            Some((found, Took::Whole)) => {
                let text = found.clone_inherited_text();
                primary.style.0 = with_text(&found, text);
                1
            }
            Some((made, Took::Groups)) => {
                primary.style.0 = made;
                1
            }
            None => 0,
        }
    }

    /// The table of the calling worker, locked on first use.
    fn kept<'s, 'h>(&'s self, held: &'h mut Option<MutexGuard<'s, Kept>>) -> &'h mut Kept {
        held.get_or_insert_with(|| {
            let slot = rayon::current_thread_index()
                .map_or(MAX_STYLE_THREADS, |index| index.min(MAX_STYLE_THREADS));
            self.workers[slot]
                .lock()
                .unwrap_or_else(|held| held.into_inner())
        })
    }

    /// Gives back the styles that nothing else holds, once the table has doubled since the last
    /// time it did.
    pub(crate) fn sweep(&mut self) {
        let len: usize = self
            .workers
            .iter_mut()
            .map(|kept| kept.get_mut().unwrap_or_else(|held| held.into_inner()).len)
            .sum();
        let placed = self
            .placed
            .get_mut()
            .unwrap_or_else(|held| held.into_inner());
        if len + placed.by_place.len() < SWEEP_FLOOR.max(self.swept_to * 2) {
            return;
        }
        // A place that no element used since the last sweep goes first, so the styles that only
        // it held are then unique. A place in use by elements that stay mounted goes too: the
        // next element there files a style of its own.
        let sweeps = self.sweeps.get_mut();
        placed.retain(|entry| entry.used == *sweeps);
        *sweeps = sweeps.wrapping_add(1);
        let mut left = placed.by_place.len();
        for kept in &mut self.workers {
            let kept = kept.get_mut().unwrap_or_else(|held| held.into_inner());
            kept.by_rules.retain(|_, chain| {
                chain.retain(|style| !style.is_unique());
                !chain.is_empty()
            });
            kept.len = kept.by_rules.values().map(SmallVec::len).sum();
            left += kept.len;
        }
        self.swept_to = left;
    }

    /// How many styles are kept.
    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.workers
            .iter()
            .map(|kept| kept.lock().unwrap_or_else(|held| held.into_inner()).len)
            .sum()
    }

    /// Gives back every kept style.
    pub(crate) fn clear(&mut self) {
        for kept in &mut self.workers {
            *kept.get_mut().unwrap_or_else(|held| held.into_inner()) = Kept::default();
        }
        *self
            .placed
            .get_mut()
            .unwrap_or_else(|held| held.into_inner()) = Places::default();
        self.swept_to = 0;
    }
}

/// How an element stands towards the places.
enum Standing {
    /// At a place, with the parent style the place names by address.
    Placed(Place, Option<ServoArc<ComputedValues>>),
    /// With a style that has no rule chain to file it under.
    Alone,
}

impl Standing {
    /// How `element`, with the fresh primary style `style`, stands.
    fn of(element: Node<'_>, style: &ServoArc<ComputedValues>) -> Self {
        let Some(rules) = style.rules.as_ref() else {
            return Self::Alone;
        };
        let parent = element.inheritance_parent();
        let data = parent.as_ref().and_then(|parent| parent.borrow_data());
        let (above, held) = match (&parent, &data) {
            (Some(parent), Some(data)) => match data.styles.get_primary() {
                Some(parent_style) if data.safe_for_cousin_sharing() => {
                    let held = ServoArc::clone(parent_style);
                    (Above::Style(address(&held)), Some(held))
                }
                Some(_) => (Above::Element(parent.record().key()), None),
                None => (Above::Root, None),
            },
            _ => (Above::Root, None),
        };
        let record = element.record();
        let place = Place {
            rules: rules.clone(),
            parent: above,
            name: record.local_name().clone(),
            namespace: record.namespace_id(),
            classes: record.class_span(),
            id: record.id_attr(),
            state: record.state().bits(),
        };
        Self::Placed(place, held)
    }
}

/// A style that holds the groups of `kept` and the text group of `own`.
///
/// The two are equal in every field, so the result is equal to both.
fn with_own_text(kept: &ComputedValues, own: &ComputedValues) -> ServoArc<ComputedValues> {
    with_text(kept, own.clone_inherited_text())
}

/// A style that holds the groups of `kept` and the text group `text`.
///
/// `text` must equal the text group of `kept`.
pub(super) fn with_text(
    kept: &ComputedValues,
    text: ServoArc<style_structs::InheritedText>,
) -> ServoArc<ComputedValues> {
    ComputedValues::new(
        kept.pseudo().as_ref(),
        kept.custom_properties().clone(),
        kept.attribute_references.clone(),
        kept.writing_mode,
        kept.effective_zoom,
        kept.flags,
        kept.rules.clone(),
        None,
        kept.clone_background(),
        kept.clone_border(),
        kept.clone_box(),
        kept.clone_column(),
        kept.clone_counters(),
        kept.clone_effects(),
        kept.clone_font(),
        kept.clone_inherited_box(),
        kept.clone_inherited_table(),
        text,
        kept.clone_inherited_ui(),
        kept.clone_list(),
        kept.clone_margin(),
        kept.clone_outline(),
        kept.clone_padding(),
        ComputedValuesInner::clone_position(kept),
        kept.clone_svg(),
        kept.clone_table(),
        kept.clone_text(),
        kept.clone_ui(),
    )
}

/// Whether two computed styles are equal in every field.
///
/// Each group is compared by address first and by value after, so styles that already share
/// their groups compare in a few instructions.
pub(super) fn same_values(a: &ServoArc<ComputedValues>, b: &ServoArc<ComputedValues>) -> bool {
    if ServoArc::ptr_eq(a, b) {
        return true;
    }
    macro_rules! same {
        ($get:ident) => {
            core::ptr::eq(a.$get(), b.$get()) || a.$get() == b.$get()
        };
    }
    a.rules == b.rules
        && a.pseudo() == b.pseudo()
        && a.flags == b.flags
        && a.writing_mode == b.writing_mode
        && a.effective_zoom == b.effective_zoom
        && a.visited_style().is_none()
        && b.visited_style().is_none()
        && a.attribute_references.is_none()
        && b.attribute_references.is_none()
        && a.custom_properties() == b.custom_properties()
        && same!(get_background)
        && same!(get_border)
        && same!(get_box)
        && same!(get_column)
        && same!(get_counters)
        && same!(get_effects)
        && same!(get_font)
        && same!(get_inherited_box)
        && same!(get_inherited_table)
        && same!(get_inherited_text)
        && same!(get_inherited_ui)
        && same!(get_list)
        && same!(get_margin)
        && same!(get_outline)
        && same!(get_padding)
        && same!(get_position)
        && same!(get_svg)
        && same!(get_table)
        && same!(get_text)
        && same!(get_ui)
}

#[cfg(test)]
mod tests {
    use zgui_css::StyleDraft;

    use super::{same_values, with_own_text};

    /// A style whose text colour and font size are its own.
    fn styled() -> zgui_css::ComputedStyle {
        let mut draft = StyleDraft::initial().with_font_size(zgui_geom::CssPx(23.0));
        draft.inherited_text().color =
            zgui_css::values::color::AbsoluteColor::srgb_legacy(10, 20, 30, 1.0);
        draft.build()
    }

    #[test]
    fn two_styles_built_alike_have_the_same_values() {
        let (one, two) = (styled(), styled());
        assert!(!core::ptr::eq(one.get_font(), two.get_font()));
        assert!(same_values(&one, &two));
    }

    #[test]
    fn a_style_that_differs_in_one_group_is_not_the_same() {
        let one = styled();
        let mut draft = StyleDraft::from_style(&one);
        draft.inherited_text().color =
            zgui_css::values::color::AbsoluteColor::srgb_legacy(10, 20, 31, 1.0);
        assert!(!same_values(&one, &draft.build()));
    }

    #[test]
    fn a_style_with_its_own_text_holds_every_other_group_of_the_kept_one() {
        let (kept, own) = (styled(), styled());
        let made = with_own_text(&kept, &own);

        assert!(core::ptr::eq(
            made.get_inherited_text(),
            own.get_inherited_text()
        ));
        assert!(core::ptr::eq(made.get_font(), kept.get_font()));
        assert!(!core::ptr::eq(made.get_font(), own.get_font()));
        assert!(same_values(&made, &kept) && same_values(&made, &own));
    }
}
