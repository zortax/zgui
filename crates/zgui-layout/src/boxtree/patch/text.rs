//! Putting a text node's new characters into the box that already lays them out.
//!
//! A text run's characters are copied into the box when the box is built, and nothing else in a
//! frame copies them again. Until this existed, the only way to get a new string laid out was to
//! rebuild the whole tree — so a counter incrementing, a label updating and a character typed into
//! a field each replaced every box in the document, which replaced every fragment, which made every
//! fragment compare as changed, which grew the damage to the root's ink. One keystroke repainted the
//! window.
//!
//! Rewriting the box instead keeps every name in the document stable, so the change is confined to
//! the run that changed and the lines it falls on.
//!
//! # The three things a rewrite owes, and what happens without each
//!
//! **The flattened form of the containing inline formatting context has to go.** It is held beside
//! the context's box and checked against the sequence of boxes it was flattened from — and a box
//! rewritten in place is the same box in the same position, so the check passes and the *old*
//! characters are shaped, measured and drawn. This is the failure mode the patch has that a rebuild
//! does not, because a rebuilt tree has new boxes and therefore a new sequence.
//!
//! **The layout of the box and of every ancestor has to be thrown away.** A string of a different
//! width is a different measurement, and every size computed from it upwards is stale.
//!
//! **A change the rewrite cannot express has to be refused rather than approximated.** Text
//! appearing where there was none, or disappearing entirely, changes which boxes exist — an empty
//! text node generates no box at all — and inventing or deleting one here would have to reproduce
//! anonymous wrapping, inline splitting and paint order. Those changes rebuild.
//!
//! # An element whose font moved
//!
//! An element owes a re-shape when what its text is shaped with changed — the face, the size, the
//! spacing, a transform of the characters. Its boxes are the same boxes: the style patch that ran
//! before this stage has already written the new style onto every one of them, and what is stale
//! is what was computed from the old shaping — the flattened form of each inline formatting
//! context below and around the element, the lines it resolved, the baselines and the cached
//! sizes. Those are thrown away through [`reshape::scope`](crate::text::reshape::scope), the same
//! walk a re-brushed element takes, and the tree is kept. A change that makes boxes appear or
//! disappear arrives with its own obligation to rebuild and is spliced before this stage runs.

use zgui_bits::Dirty;
use zgui_dom::side::BoxKey;
use zgui_dom::{Document, NodeIndex, NodeKey, NodeKind};

use crate::boxtree::build::Owed;
use crate::boxtree::patch::subtree;
use crate::node::kind::BoxKind;
use crate::tree::dirty::mark_dirty;
use crate::tree::store::LayoutStore;

/// What trying to rewrite a document's re-shaped text in place produced.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Retext {
    /// Every re-shaped node was serviced where it stood.
    ///
    /// Carries how many boxes were rewritten and subtrees were spliced, which is zero when nothing
    /// owed a re-shape at all.
    Patched(u32),
    /// Something was found that changes which boxes exist, so the tree has to be built again.
    Rebuild,
}

/// Rewrites the characters of every box holding text that a re-shape was marked on.
///
/// A text node that holds text and has no box is serviced by splicing its container, so that one
/// label keeps every other box in the document.
///
/// The obligations themselves are left where they are. This stage is not their only reader — the
/// fragment pass reads a re-shape to decide that a line holding different glyphs has to be painted
/// again where it stands — so retiring them here would take that decision away from the stage that
/// makes it.
///
/// # Panics
///
/// Panics if `root` names no live node of `document`.
pub fn retext(store: &mut LayoutStore, document: &Document, root: NodeIndex) -> Retext {
    let mut walk = Walk::default();
    if !visit(store, document, root, &mut walk) {
        return Retext::Rebuild;
    }
    let Walk {
        mut rewritten,
        reshaped,
        structural,
    } = walk;
    if !reshaped.is_empty() {
        // The paragraph keys the walk reports are the old shaping's, which the new keys no longer
        // name; they are left in the cache for the next flip back to the old font and reclaimed
        // with everything else unused when the frame ends.
        let _ = crate::text::reshape::scope(store, reshaped);
    }
    if !structural.is_empty() {
        let owed = Owed {
            rebuilt: structural,
            children: Vec::new(),
        };
        let Some(spliced) = subtree::rebuild(store, document, &owed) else {
            return Retext::Rebuild;
        };
        rewritten += spliced.subtrees;
    }
    Retext::Patched(rewritten)
}

/// What the walk over the re-shaped nodes found.
#[derive(Default)]
struct Walk {
    /// How many boxes had their characters rewritten.
    rewritten: u32,
    /// The elements whose font moved.
    reshaped: Vec<NodeKey>,
    /// The text nodes that hold text and have no box.
    structural: Vec<NodeIndex>,
}

/// Services one node and everything below it, and reports whether the patch is still expressible.
///
/// The descent is over the invalidation record and retires nothing, which is what separates it from
/// the walk every phase that *owns* a bit uses: this stage shares [`Dirty::RESHAPE`] with the
/// fragment pass, and a descent that cleared it would leave that pass unable to tell a line whose
/// glyphs changed from one that merely sat still.
fn visit(store: &mut LayoutStore, document: &Document, index: NodeIndex, walk: &mut Walk) -> bool {
    let core = document.store().core(index);
    let (own, subtree) = core.dirty().get();
    if !(own | subtree).intersects(Dirty::RESHAPE) {
        return true;
    }
    if own.contains(Dirty::RESHAPE) {
        if core.kind() == NodeKind::Text {
            if !rewrite(store, document, index, walk) {
                return false;
            }
        } else {
            // An element whose font moved keeps its boxes; what was computed from the old
            // shaping below and around them is thrown away once the walk is done, so that a
            // subtree whose elements all moved together is invalidated once.
            walk.reshaped.push(document.store().key_of(index));
        }
    }
    let children: Vec<NodeIndex> = core
        .dirty_children()
        .iter(document.store(), index)
        .collect();
    for child in children {
        if !visit(store, document, child, walk) {
            return false;
        }
    }
    true
}

/// Rewrites the boxes one text node generated, and reports whether that was possible.
fn rewrite(
    store: &mut LayoutStore,
    document: &Document,
    index: NodeIndex,
    walk: &mut Walk,
) -> bool {
    let text = zgui_dom::text::node::text_of(document.store(), index).unwrap_or_default();
    let source = document.store().key_of(index);
    let boxes = store.boxes_of(source);
    // A text node generates a box once it holds a string, and the empty string is a string, so a
    // node that was emptied keeps its box. A node with no box is either one that held nothing at
    // all or one inside a subtree that generates nothing. Its container decides which.
    if boxes.is_empty() {
        if !text.is_empty() {
            walk.structural.push(index);
        }
        return true;
    }
    // A text node built in this frame is marked, and its box already holds its characters. The
    // comparison comes first, so such a node costs no copy.
    if boxes.iter().all(|&key| {
        let node = store.node(key);
        node.kind == BoxKind::TextRun && node.text.as_deref() == Some(text)
    }) {
        return true;
    }
    let boxes = boxes.to_vec();
    let text: Box<str> = text.into();
    for key in boxes {
        if store.node(key).kind != BoxKind::TextRun {
            return false;
        }
        if store.node(key).text.as_deref() == Some(&*text) {
            continue;
        }
        store.get_mut(key).expect("a live box").text = Some(text.clone());
        forget_flattened(store, key, None);
        mark_dirty(store, key);
        walk.rewritten += 1;
    }
    true
}

/// Drops the flattened form held by every box at or above `key`, and reports how many boxes it
/// reached.
///
/// Every ancestor rather than the nearest inline formatting context, because which box establishes
/// the context that holds these characters is not a question with one answer: an inline box nested
/// inside another contributes to the outer one's flattened form, and a run that became a flex item
/// is a context whose whole content is itself. The chain is as long as the tree is deep and each
/// step is one pointer write, so asking the question exactly would cost more than answering it
/// generously.
///
/// With `climbed`, the walk stops at a box in the set and adds each box it reaches, so a patch
/// that walks up from many boxes reaches each box once.
pub(super) fn forget_flattened(
    store: &mut LayoutStore,
    key: BoxKey,
    mut climbed: Option<&mut rustc_hash::FxHashSet<BoxKey>>,
) -> u32 {
    let mut reached = 0;
    let mut next = Some(key);
    while let Some(current) = next {
        if !store.contains(current) {
            break;
        }
        if let Some(climbed) = climbed.as_deref_mut()
            && !climbed.insert(current)
        {
            break;
        }
        store.forget_flattened(current);
        reached += 1;
        next = store.node(current).parent;
    }
    reached
}

#[cfg(test)]
mod tests {
    use zgui_arena::DocumentId;
    use zgui_css::StyleDraft;
    use zgui_dom::side::BoxKey;

    use crate::node::box_node::BoxNode;
    use crate::node::kind::{BoxKind, FormattingContext};
    use crate::tree::store::LayoutStore;

    use super::forget_flattened;

    /// A box of the given kind under `parent`.
    fn insert(store: &mut LayoutStore, parent: Option<BoxKey>, kind: BoxKind) -> BoxKey {
        let key = store.insert(BoxNode::new(
            StyleDraft::initial().build(),
            kind,
            FormattingContext::Inline,
        ));
        if let Some(parent) = parent {
            store.get_mut(key).expect("live").parent = Some(parent);
            let node = store.get_mut(parent).expect("live");
            node.children.push(key);
            node.paint_children.push(key);
        }
        key
    }

    /// The walk reaches every ancestor and not only the box that was rewritten.
    ///
    /// What it does at each one — dropping a held flattening — is asserted where it can be observed
    /// against a shaper, in `tests/patch.rs`: a memo that survived shapes the characters the box was
    /// built with, and the only oracle for that is the string that reached the shaper.
    #[test]
    fn forgetting_climbs_to_the_root_rather_than_stopping_at_the_run() {
        let mut store = LayoutStore::new(DocumentId::FIRST);
        let outer = insert(&mut store, None, BoxKind::Element);
        let wrapper = insert(&mut store, Some(outer), BoxKind::AnonymousInlineRoot);
        let run = insert(&mut store, Some(wrapper), BoxKind::TextRun);
        assert_eq!(forget_flattened(&mut store, run, None), 3);
        assert_eq!(forget_flattened(&mut store, wrapper, None), 2);
    }
}
