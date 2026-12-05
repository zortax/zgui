//! What each edit reports about itself: its cause, and the range it replaced.
//!
//! A listener rebuilds the new text from the old text and the change. The property test checks
//! that this gives the editor's text after every step of a random session.

use proptest::prelude::*;
use zgui_edit::Editor;
use zgui_edit::editor::{Command, Response};
use zgui_edit::select::{Granularity, Selection};
use zgui_vocab::{Deletion, EditCause, ImeEvent, Insertion, TextChange};

/// One thing a session does.
#[derive(Clone, Debug)]
enum Step {
    /// Type some text.
    Type(String),
    /// Press backspace.
    Backspace,
    /// Press delete.
    Delete,
    /// Delete the word behind the caret.
    DeleteWord,
    /// Select a range.
    Select(usize, usize),
    /// Paste something.
    Paste(String),
    /// Cut the selection.
    Cut,
    /// Undo.
    Undo,
    /// Redo.
    Redo,
    /// Show provisional text.
    Preedit(String),
    /// Commit a composition.
    Commit(String),
    /// Abandon a composition.
    Abandon,
}

impl Step {
    /// Performs the step.
    fn run(&self, editor: &mut Editor) -> Response {
        let command = match self {
            Self::Type(text) => Command::Insert(text.clone()),
            Self::Backspace => Command::DeleteBackwards(Granularity::Grapheme),
            Self::Delete => Command::DeleteForwards(Granularity::Grapheme),
            Self::DeleteWord => Command::DeleteBackwards(Granularity::Word),
            Self::Select(anchor, focus) => Command::Select(Selection::new(*anchor, *focus)),
            Self::Paste(text) => Command::Paste(text.clone()),
            Self::Cut => Command::Cut,
            Self::Undo => Command::Undo,
            Self::Redo => Command::Redo,
            Self::Preedit(text) => {
                return editor.ime(&ImeEvent::Preedit {
                    text: text.as_str().into(),
                    cursor: None,
                });
            }
            Self::Commit(text) => return editor.ime(&ImeEvent::Commit(text.as_str().into())),
            Self::Abandon => return editor.ime(&ImeEvent::Disabled),
        };
        editor.apply(command)
    }
}

/// Text a step types or pastes, with characters that break naive offsets in it.
fn text() -> impl Strategy<Value = String> {
    proptest::collection::vec(
        prop_oneof![Just('a'), Just(' '), Just('\n'), Just('é'), Just('日')],
        0..4,
    )
    .prop_map(|characters| characters.into_iter().collect())
}

/// One step of a session.
fn step() -> impl Strategy<Value = Step> {
    prop_oneof![
        text().prop_map(Step::Type),
        Just(Step::Backspace),
        Just(Step::Delete),
        Just(Step::DeleteWord),
        (0usize..24, 0usize..24).prop_map(|(anchor, focus)| Step::Select(anchor, focus)),
        text().prop_map(Step::Paste),
        Just(Step::Cut),
        Just(Step::Undo),
        Just(Step::Redo),
        text().prop_map(Step::Preedit),
        text().prop_map(Step::Commit),
        Just(Step::Abandon),
    ]
}

/// The text after `change`, built from the text before it and the new text.
fn rebuild(before: &str, after: &str, change: &TextChange) -> String {
    let mut text = before[..change.replaced.start].to_owned();
    text.push_str(&after[change.inserted.clone()]);
    text.push_str(&before[change.replaced.end..]);
    text
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 4_000,
        max_shrink_iters: 4_000,
        ..ProptestConfig::default()
    })]

    #[test]
    fn every_change_rebuilds_the_new_text_from_the_old(
        steps in proptest::collection::vec(step(), 0..12),
        start in text(),
    ) {
        let mut editor = Editor::new(&start);
        for step in &steps {
            let before = editor.text();
            let response = step.run(&mut editor);
            let after = editor.text();
            match (&response.splice, &response.change) {
                (Some(_), Some(change)) => {
                    prop_assert!(response.cause.is_some(), "a change with no cause");
                    prop_assert_eq!(change.replaced.start, change.inserted.start);
                    prop_assert_eq!(rebuild(&before, &after, change), after);
                }
                (None, None) => {
                    prop_assert_eq!(response.cause, None);
                    prop_assert_eq!(before, after);
                }
                _ => prop_assert!(false, "a splice and a change must come together: {:?}", response),
            }
        }
    }
}

/// An editor holding `text` with `selection`.
fn editor(text: &str, selection: Selection) -> Editor {
    let mut editor = Editor::new(text);
    editor.set_selection(selection);
    editor
}

#[test]
fn typing_is_a_typed_insertion() {
    let mut editor = editor("ab", Selection::caret(1));
    let response = editor.apply(Command::Insert("xy".to_owned()));
    assert_eq!(response.cause, Some(EditCause::Insert(Insertion::Typed)));
    assert_eq!(response.change, Some(TextChange::new(1, 0, 2)));
}

#[test]
fn typing_over_a_selection_replaces_it() {
    let mut editor = editor("abc", Selection::new(0, 2));
    let response = editor.apply(Command::Insert("x".to_owned()));
    assert_eq!(response.cause, Some(EditCause::Insert(Insertion::Typed)));
    assert_eq!(response.change, Some(TextChange::new(0, 2, 1)));
}

#[test]
fn backspace_and_delete_give_their_direction_with_or_without_a_selection() {
    let mut caret = editor("abc", Selection::caret(1));
    let response = caret.apply(Command::DeleteBackwards(Granularity::Grapheme));
    assert_eq!(response.cause, Some(EditCause::Delete(Deletion::Backward)));
    assert_eq!(response.change, Some(TextChange::new(0, 1, 0)));

    let response = caret.apply(Command::DeleteForwards(Granularity::Grapheme));
    assert_eq!(response.cause, Some(EditCause::Delete(Deletion::Forward)));
    assert_eq!(response.change, Some(TextChange::new(0, 1, 0)));

    let mut selected = editor("abc", Selection::new(1, 3));
    let response = selected.apply(Command::DeleteBackwards(Granularity::Grapheme));
    assert_eq!(response.cause, Some(EditCause::Delete(Deletion::Backward)));
    assert_eq!(response.change, Some(TextChange::new(1, 2, 0)));
}

#[test]
fn a_cut_and_a_paste_give_the_clipboard_as_their_cause() {
    let mut editor = editor("abc", Selection::new(0, 1));
    let response = editor.apply(Command::Cut);
    assert_eq!(response.cause, Some(EditCause::Delete(Deletion::Cut)));
    assert_eq!(response.change, Some(TextChange::new(0, 1, 0)));

    let response = editor.apply(Command::Paste("日".to_owned()));
    assert_eq!(response.cause, Some(EditCause::Insert(Insertion::Paste)));
    assert_eq!(response.change, Some(TextChange::new(0, 0, 3)));
}

#[test]
fn an_undo_and_a_redo_give_the_inverse_change_and_the_change_again() {
    let mut editor = editor("ab", Selection::caret(2));
    editor.apply(Command::Insert("c".to_owned()));

    let response = editor.apply(Command::Undo);
    assert_eq!(response.cause, Some(EditCause::Undo));
    assert_eq!(response.change, Some(TextChange::new(2, 1, 0)));

    let response = editor.apply(Command::Redo);
    assert_eq!(response.cause, Some(EditCause::Redo));
    assert_eq!(response.change, Some(TextChange::new(2, 0, 1)));
}

#[test]
fn every_step_of_a_composition_is_a_composition() {
    let composition = Some(EditCause::Insert(Insertion::Composition));
    let mut editor = editor("ab", Selection::caret(2));

    let response = editor.ime(&ImeEvent::Preedit {
        text: "に".into(),
        cursor: None,
    });
    assert_eq!(response.cause, composition);
    assert_eq!(response.change, Some(TextChange::new(2, 0, 3)));

    let response = editor.ime(&ImeEvent::Preedit {
        text: "にほ".into(),
        cursor: None,
    });
    assert_eq!(response.change, Some(TextChange::new(2, 3, 6)));

    let response = editor.ime(&ImeEvent::Commit("日".into()));
    assert_eq!(response.cause, composition);
    assert_eq!(response.change, Some(TextChange::new(2, 6, 3)));
    assert_eq!(editor.text(), "ab日");
}

#[test]
fn an_abandoned_composition_puts_back_what_it_displaced() {
    let mut editor = editor("abc", Selection::new(1, 2));
    editor.ime(&ImeEvent::Preedit {
        text: "にほ".into(),
        cursor: None,
    });

    let response = editor.ime(&ImeEvent::Disabled);
    assert_eq!(
        response.cause,
        Some(EditCause::Insert(Insertion::Composition))
    );
    assert_eq!(response.change, Some(TextChange::new(1, 6, 1)));
    assert_eq!(editor.text(), "abc");
}

#[test]
fn a_load_sets_the_whole_value() {
    let mut editor = Editor::new("abc");
    let response = editor.load("hello");
    assert_eq!(response.cause, Some(EditCause::Set));
    assert_eq!(response.change, Some(TextChange::new(0, 3, 5)));
}

#[test]
fn moving_the_caret_reports_no_change() {
    let mut editor = editor("abc", Selection::caret(0));
    let response = editor.apply(Command::Select(Selection::caret(2)));
    assert_eq!(response.cause, None);
    assert_eq!(response.change, None);
}
