//! The declarations attached to a single node rather than to a rule.
//!
//! There is exactly one block per node, and everything that gives an element a declaration of its
//! own writes into it: the `style` text an author wrote, one declaration a view's binding owns,
//! one custom property a theme sets. The block is kept **parsed**, so replacing one declaration
//! replaces one entry rather than re-parsing the rest — which is the difference between a
//! per-frame cost and a per-frame allocation storm when a single value is animating.
//!
//! A second block beside this one would hold values that never reach the screen: the style engine
//! reads an element's own declarations through a single hook, so anything not in this block takes
//! part in no cascade at all.
//!
//! The block is shared with the style engine under the document's lock, which is the same lock
//! every stylesheet in the document uses. One lock is not an implementation detail: the engine
//! takes a read guard covering everything it may consult during a restyle, and a declaration block
//! behind a different lock cannot be read under that guard at all.

use servo_arc::Arc as ServoArc;
use style::properties::PropertyDeclarationBlock;
use style::shared_lock::Locked;

/// A parsed block of declarations, shared with the style engine under the document's lock.
pub type StyleBlock = ServoArc<Locked<PropertyDeclarationBlock>>;

/// The blocks that hold one declaration, shared between the elements that state it.
///
/// A list of a thousand rows gives each avatar one of a few colours and each bar one of a
/// hundred widths. With one block per text, a declaration is parsed once, and the style engine
/// sees the same block on each of those elements. It then shares one rule node and one computed
/// style between them, which a block per element prevents.
///
/// A block in this table can be on many elements, so a write into one takes a copy first: see
/// [`SharedBlocks::is_shared`].
#[derive(Default)]
pub struct SharedBlocks {
    /// The block of each declaration, by property name and value text.
    by_text: rustc_hash::FxHashMap<(Box<str>, Box<str>), StyleBlock>,
    /// The addresses of the blocks in `by_text`. The table holds each block, so no address is
    /// reused while it is listed here.
    addresses: rustc_hash::FxHashSet<usize>,
    /// The size at which the table next drops the blocks no element holds.
    sweep_at: usize,
}

/// The smallest table size that starts a sweep.
const FIRST_SWEEP: usize = 256;

impl SharedBlocks {
    /// The block that states `property: value`, if the table holds one.
    pub(crate) fn get(&self, property: &str, value: &str) -> Option<StyleBlock> {
        // The lookup key borrows nothing, so it is built from the two texts.
        self.by_text
            .get(&(Box::from(property), Box::from(value)))
            .cloned()
    }

    /// Files `block` as the one that states `property: value`.
    pub(crate) fn insert(&mut self, property: &str, value: &str, block: &StyleBlock) {
        if self.by_text.len() >= self.sweep_at.max(FIRST_SWEEP) {
            self.sweep();
        }
        self.addresses.insert(address(block));
        self.by_text
            .insert((Box::from(property), Box::from(value)), block.clone());
    }

    /// Whether `block` is in the table, and can thus be on more than one element.
    pub(crate) fn is_shared(&self, block: &StyleBlock) -> bool {
        self.addresses.contains(&address(block))
    }

    /// Drops each block that only the table holds.
    ///
    /// A block that an element or the rule tree still holds stays listed, so a write into it
    /// still takes a copy.
    fn sweep(&mut self) {
        let addresses = &mut self.addresses;
        self.by_text.retain(|_, block| {
            let held = !block.is_unique();
            if !held {
                addresses.remove(&address(block));
            }
            held
        });
        self.sweep_at = self.by_text.len().saturating_mul(2);
    }
}

/// The address of `block`, which names it while something holds it.
fn address(block: &StyleBlock) -> usize {
    core::ptr::from_ref::<Locked<PropertyDeclarationBlock>>(&**block) as usize
}
