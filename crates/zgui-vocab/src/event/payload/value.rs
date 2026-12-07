//! A control's value changing.

use core::ops::Range;

use crate::event::kind::EventKind;
use crate::text::SharedString;

/// Whether a value change is provisional or settled.
///
/// The two exist because a field that reported only one of them would be wrong for half its uses.
/// A live search wants every keystroke; a form that validates on the server wants the value once
/// the user has stopped. Reporting both, distinctly, is what lets each ask for what it needs.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ValueChange {
    /// The value changed as the user is working: every keystroke, every drag of a slider.
    Input(TextEdit),
    /// The user has settled on the value: focus left the field, the drag ended, a choice was made.
    ///
    /// It can include many edits, thus it has no [`TextEdit`].
    Committed,
}

impl ValueChange {
    /// The kind of event this change is delivered as.
    pub const fn event_kind(&self) -> EventKind {
        match self {
            Self::Input(_) => EventKind::Input,
            Self::Committed => EventKind::Change,
        }
    }

    /// The edit that made a provisional change.
    pub const fn edit(&self) -> Option<&TextEdit> {
        match self {
            Self::Input(edit) => Some(edit),
            Self::Committed => None,
        }
    }
}

/// What made a value change.
///
/// The causes are in groups. A listener can ask a broad question with
/// [`is_insert`](EditCause::is_insert), [`is_delete`](EditCause::is_delete) or
/// [`is_history`](EditCause::is_history), or match one cause.
///
/// ```
/// use zgui_vocab::{Deletion, EditCause};
///
/// let cause = EditCause::Delete(Deletion::Backward);
/// assert!(cause.is_delete());
/// assert!(!cause.is_insert());
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum EditCause {
    /// Text was put in. Text that was selected is replaced.
    Insert(Insertion),
    /// Text was removed.
    Delete(Deletion),
    /// An undo took back an earlier change.
    Undo,
    /// A redo put back a change that an undo took back.
    Redo,
    /// The value was set as a whole, for example by an application or an assistive technology.
    Set,
}

impl EditCause {
    /// Whether text was put in.
    pub const fn is_insert(self) -> bool {
        matches!(self, Self::Insert(_))
    }

    /// Whether text was removed.
    pub const fn is_delete(self) -> bool {
        matches!(self, Self::Delete(_))
    }

    /// Whether an undo or a redo made the change.
    pub const fn is_history(self) -> bool {
        matches!(self, Self::Undo | Self::Redo)
    }
}

/// How text was put in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Insertion {
    /// The keyboard typed it.
    Typed,
    /// It came from the clipboard.
    Paste,
    /// An input method changed or committed its provisional text.
    ///
    /// This includes the change that removes the provisional text of an abandoned composition.
    Composition,
}

/// How text was removed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Deletion {
    /// The backspace key removed the selection, or the text before the caret.
    Backward,
    /// The delete key removed the selection, or the text after the caret.
    Forward,
    /// A cut moved the selection to the clipboard.
    Cut,
}

/// Where a change replaced text, in byte offsets.
///
/// The two ranges start at the same offset. `replaced` is in the value before the change and
/// `inserted` is in the value after it. An insertion has an empty `replaced`, and a deletion has an
/// empty `inserted`.
///
/// ```
/// use zgui_vocab::TextChange;
///
/// // "abc" became "aXYc".
/// let change = TextChange::new(1, 1, 2);
/// assert_eq!(change.replaced, 1..2);
/// assert_eq!(change.inserted, 1..3);
/// ```
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct TextChange {
    /// The text that was replaced, in the value before the change.
    pub replaced: Range<usize>,
    /// The text that took its place, in the value after the change.
    pub inserted: Range<usize>,
}

impl TextChange {
    /// A change at `at` that replaced `replaced` bytes with `inserted` bytes.
    pub const fn new(at: usize, replaced: usize, inserted: usize) -> Self {
        Self {
            replaced: at..at + replaced,
            inserted: at..at + inserted,
        }
    }
}

/// One edit to a text value.
///
/// ```
/// use zgui_vocab::{EditCause, Insertion, TextChange, TextEdit, ValueChange, ValueEvent};
///
/// // "ab" became "abc".
/// let edit = TextEdit {
///     cause: EditCause::Insert(Insertion::Typed),
///     change: TextChange::new(2, 0, 1),
///     composing: false,
/// };
/// let event = ValueEvent::new("abc", ValueChange::Input(edit));
/// assert!(event.kind.edit().is_some_and(|edit| edit.cause.is_insert()));
/// ```
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct TextEdit {
    /// What made the change.
    pub cause: EditCause,
    /// Where the text changed.
    pub change: TextChange,
    /// Whether an input method is composing after the change.
    ///
    /// While it is, part of the value is provisional text that the input method can still replace.
    /// A listener that changes the value, such as a mask or an autocomplete, waits until this is
    /// false.
    pub composing: bool,
}

/// What a value-change event carries.
///
/// The selection travels with the value because the two are read together: an editor reacting to
/// a change almost always needs to know where the caret ended up, and recovering that separately
/// means reading state that the change may already have invalidated.
///
/// This is also the payload of a value change requested from outside — an assistive technology
/// setting a field's text, or incrementing a slider — so a control that handles the event handles
/// both routes with one piece of code.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ValueEvent {
    /// The control's value after the change.
    pub value: SharedString,
    /// Where the selection sits in the new value, in byte offsets.
    pub selection: Range<usize>,
    /// Whether the change is provisional or settled, with the edit that made a provisional change.
    pub kind: ValueChange,
}

impl ValueEvent {
    /// A change to `value` with the caret at its end.
    pub fn new(value: impl Into<SharedString>, kind: ValueChange) -> Self {
        let value = value.into();
        let end = value.len();
        Self {
            value,
            selection: end..end,
            kind,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Deletion, EditCause, Insertion, TextChange, TextEdit, ValueChange, ValueEvent};
    use crate::event::kind::EventKind;

    /// One typed character at the end of "ab".
    fn typed() -> TextEdit {
        TextEdit {
            cause: EditCause::Insert(Insertion::Typed),
            change: TextChange::new(2, 0, 1),
            composing: false,
        }
    }

    #[test]
    fn the_two_kinds_are_two_events() {
        assert_eq!(ValueChange::Input(typed()).event_kind(), EventKind::Input);
        assert_eq!(ValueChange::Committed.event_kind(), EventKind::Change);
    }

    #[test]
    fn a_new_value_puts_the_caret_at_its_end() {
        let event = ValueEvent::new("hello", ValueChange::Committed);
        assert_eq!(event.selection, 5..5);
        assert_eq!(event.value, "hello");
    }

    #[test]
    fn each_cause_is_in_one_group() {
        let insert = EditCause::Insert(Insertion::Paste);
        let delete = EditCause::Delete(Deletion::Cut);
        assert!(insert.is_insert() && !insert.is_delete() && !insert.is_history());
        assert!(delete.is_delete() && !delete.is_insert() && !delete.is_history());
        assert!(EditCause::Undo.is_history() && EditCause::Redo.is_history());
        assert!(!EditCause::Set.is_insert() && !EditCause::Set.is_delete());
        assert!(!EditCause::Set.is_history());
    }

    #[test]
    fn a_change_starts_both_ranges_at_one_offset() {
        let deletion = TextChange::new(3, 2, 0);
        assert_eq!(deletion.replaced, 3..5);
        assert_eq!(deletion.inserted, 3..3);
    }

    #[test]
    fn only_a_provisional_change_has_an_edit() {
        assert_eq!(ValueChange::Input(typed()).edit(), Some(&typed()));
        assert_eq!(ValueChange::Committed.edit(), None);
    }
}
