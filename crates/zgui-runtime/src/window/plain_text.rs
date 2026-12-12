//! Selecting and copying text outside editable elements.
//!
//! Text whose used `user-select` is `text` or `all` can be selected with the pointer, the same way
//! as the text of a field: a press places an empty selection, a drag extends it, two presses select
//! a word and three select the whole paragraph. The paragraph the press landed in is the
//! selection's root, and the selection stays inside it. The copy chord puts the selected text on
//! the clipboard.
//!
//! Text that says nothing is not selectable, because the initial `auto` of the document's root
//! counts as `none` here. An application opts its text in with `user-select: text`.
//!
//! One window holds at most one such selection. A primary press anywhere else, focus moving into
//! an editable element, and the paragraph leaving the document or its text changing length all
//! clear it.

use zgui_dom::NodeKey;
use zgui_dom::side::BoxKey;
use zgui_edit::Affinity;
use zgui_layout::LayoutStore;

use crate::caret::place::text_box;
use crate::window::Window;

/// A selection in the text of one paragraph that is not editable.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PlainSelection {
    /// The element whose inline formatting context holds the text.
    pub(crate) root: NodeKey,
    /// The offset the selection started at, in the paragraph's text.
    pub(crate) anchor: usize,
    /// The offset the selection ends at.
    pub(crate) focus: usize,
    /// Which of the two places at `focus` the selection ends at.
    pub(crate) affinity: Affinity,
    /// How long the paragraph's text was when the selection was made.
    pub(crate) length: usize,
}

impl PlainSelection {
    /// The selected range, start first.
    pub(crate) fn range(&self) -> core::ops::Range<usize> {
        self.anchor.min(self.focus)..self.anchor.max(self.focus)
    }
}

impl Window {
    /// The paragraph whose plain text a press on `target` selects, if the text there is selectable.
    ///
    /// The paragraph is the nearest element at or above `target` whose first inline formatting
    /// context holds the pressed box. A press on an element that lays out its text itself, rather
    /// than inside a child element, also counts.
    pub(crate) fn plain_text_at(&self, target: Option<NodeKey>) -> Option<NodeKey> {
        let target = target?;
        if !self.selects_plain_text(target) {
            return None;
        }
        let document = self.document.borrow();
        let layout = self.layout.borrow();
        let pressed = *layout.boxes_of(target).first()?;
        let mut index = document.store().index_of(target)?;
        loop {
            let key = document.store().key_of(index);
            if let Some(context) = text_box(&layout, key)
                && (is_within(&layout, pressed, context)
                    || (key == target && is_own(&layout, context, pressed)))
            {
                return Some(key);
            }
            index = document.store().core(index).parent()?;
        }
    }

    /// How many bytes of text the paragraph `root` holds.
    fn plain_text_len(&self, root: NodeKey) -> Option<usize> {
        let layout = self.layout.borrow();
        let resolution = layout.inline_resolution(text_box(&layout, root)?)?;
        Some(
            resolution
                .sources
                .iter()
                .filter_map(|source| {
                    layout
                        .get(*source)
                        .and_then(|record| record.text.as_deref())
                })
                .map(str::len)
                .sum(),
        )
    }

    /// The text of the paragraph `root`, as the offsets of its selection count it.
    pub(crate) fn plain_text(&self, root: NodeKey) -> Option<String> {
        let layout = self.layout.borrow();
        let context = text_box(&layout, root)?;
        let resolution = layout.inline_resolution(context)?;
        let mut text = String::new();
        for source in resolution.sources.iter() {
            if let Some(run) = layout
                .get(*source)
                .and_then(|record| record.text.as_deref())
            {
                text.push_str(run);
            }
        }
        Some(text)
    }

    /// Selects from `anchor` to `focus` in the paragraph `root`.
    pub(crate) fn select_plain(
        &mut self,
        root: NodeKey,
        anchor: usize,
        focus: usize,
        affinity: Affinity,
    ) -> bool {
        let Some(length) = self.plain_text_len(root) else {
            return false;
        };
        self.plain_selection = Some(PlainSelection {
            root,
            anchor: anchor.min(length),
            focus: focus.min(length),
            affinity,
            length,
        });
        true
    }

    /// The word or the paragraph around `offset` in the paragraph `root`, without a final line
    /// break.
    pub(crate) fn plain_unit(
        &self,
        root: NodeKey,
        offset: usize,
        affinity: Affinity,
        word: bool,
    ) -> Option<core::ops::Range<usize>> {
        let text = self.plain_text(root)?;
        let text = text.strip_suffix('\n').unwrap_or(&text);
        if word {
            Some(zgui_edit::select::word::at(text, offset, affinity))
        } else {
            Some(0..text.len())
        }
    }

    /// Puts the selected plain text on the clipboard, and reports whether there was any.
    pub(crate) fn copy_plain(&mut self) -> bool {
        let Some(selection) = self.plain_selection else {
            return false;
        };
        let Some(text) = self.plain_text(selection.root) else {
            return false;
        };
        let range = selection.range();
        let Some(copied) = text.get(range) else {
            return false;
        };
        if copied.is_empty() {
            return false;
        }
        self.clipboard.push(copied.to_owned());
        true
    }

    /// Forgets the plain-text selection when its paragraph has left the document or its text has
    /// changed length.
    pub(crate) fn drop_plain_selection_that_went(&mut self) {
        let Some(selection) = self.plain_selection else {
            return;
        };
        let attached = {
            let document = self.document.borrow();
            let store = document.store();
            store.index_of(selection.root).is_some_and(|index| {
                store
                    .core(index)
                    .has_flags(zgui_dom::NodeFlags::IN_DOCUMENT)
            })
        };
        if !attached || self.plain_text_len(selection.root) != Some(selection.length) {
            self.plain_selection = None;
        }
    }
}

/// Whether `context` is the box `element` generates, or an anonymous box directly inside it.
fn is_own(layout: &LayoutStore, context: BoxKey, element: BoxKey) -> bool {
    context == element
        || layout
            .get(context)
            .is_some_and(|record| record.parent == Some(element) && record.source.is_none())
}

/// Whether the box `inner` is `outer` or below it.
fn is_within(layout: &LayoutStore, inner: BoxKey, outer: BoxKey) -> bool {
    let mut key = Some(inner);
    while let Some(at) = key {
        if at == outer {
            return true;
        }
        key = layout.get(at).and_then(|record| record.parent);
    }
    false
}
