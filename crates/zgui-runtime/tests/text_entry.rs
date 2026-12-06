//! An element that keeps its own editing model, registered as a text entry.
//!
//! The registration is what lets an input method compose over an element the framework does not
//! edit itself: focus on it enables text input at the caret the application reports, and the
//! input method's events reach the element's listeners.

mod support;

use std::cell::RefCell;
use std::rc::Rc;

use zgui_geom::{DevicePx, Point, Rect, Size};
use zgui_platform::SurfaceEvent;
use zgui_reactive::prelude::{Get, Set};
use zgui_view::{BuildCx, IntoView, NodeRef, View, events};
use zgui_vocab::ImeEvent;

const CSS: &str = "root { display: block; width: 400px; height: 300px }
                   box { display: block; width: 200px; height: 40px }";

/// A window with one focusable block, and the commits its listener heard.
fn scripted() -> (
    zgui_platform_headless::Harness<zgui_runtime::Runtime>,
    NodeRef,
    Rc<RefCell<Vec<String>>>,
) {
    let entry = NodeRef::new();
    let heard: Rc<RefCell<Vec<String>>> = Rc::default();
    let sink = Rc::clone(&heard);
    let mut harness = support::app_with_text(CSS, move |cx: &mut BuildCx<'_>| {
        let sink = Rc::clone(&sink);
        Box::new(
            zgui_elements::column()
                .class("root")
                .child(
                    zgui_elements::r#box()
                        .node_ref(entry)
                        .tabindex(zgui_elements::Focus::Sequential)
                        .on(events::IME_COMMIT, move |cx| {
                            if let ImeEvent::Commit(text) = &**cx {
                                sink.borrow_mut().push(text.to_string());
                            }
                        })
                        .child("text"),
                )
                .into_view()
                .build(cx),
        )
    });
    harness.settle(8);
    (harness, entry, heard)
}

/// What the surface was last told about text input.
fn text_input(
    harness: &zgui_platform_headless::Harness<zgui_runtime::Runtime>,
) -> Option<Option<zgui_platform::TextInput>> {
    harness
        .platform()
        .offscreens()
        .first()
        .expect("a surface was created")
        .last_text_input()
}

#[test]
fn a_focused_text_entry_enables_text_input_at_its_caret() {
    let (mut harness, entry, heard) = scripted();
    let guard = entry.text_entry().expect("the block is mounted");
    entry.focus();
    harness.settle(8);
    assert!(
        matches!(text_input(&harness), Some(Some(_))),
        "focus on a text entry enables text input"
    );

    let caret = Rect::new(
        Point::new(DevicePx(60.0), DevicePx(10.0)),
        Size::new(DevicePx(1.0), DevicePx(16.0)),
    );
    guard.set_caret(Some(caret));
    harness.settle(8);
    let told = text_input(&harness)
        .flatten()
        .expect("text input is enabled");
    let scale = entry.scale();
    assert!(
        (told.caret_origin.x.0 * scale - 60.0).abs() < 0.5,
        "{told:?}"
    );
    assert!(
        (told.caret_origin.y.0 * scale - 10.0).abs() < 0.5,
        "{told:?}"
    );

    harness.deliver_to_first(SurfaceEvent::Ime(ImeEvent::Commit("日本".into())));
    harness.settle(8);
    assert_eq!(heard.borrow().as_slice(), ["日本"]);

    drop(guard);
    harness.settle(8);
    assert!(
        matches!(text_input(&harness), Some(None)),
        "dropping the registration disables text input"
    );
}

#[test]
fn a_plain_focusable_element_enables_no_text_input() {
    let (mut harness, entry, _) = scripted();
    entry.focus();
    harness.settle(8);
    assert!(!matches!(text_input(&harness), Some(Some(_))));
}

#[test]
fn a_guard_dropped_after_its_element_still_removes_the_registration() {
    let entry = NodeRef::new();
    let shown = zgui_reactive::RwSignal::new_local(true);
    let mut harness = support::app_with_text(CSS, move |cx: &mut BuildCx<'_>| {
        Box::new(
            zgui_elements::column()
                .class("root")
                .child(move || {
                    shown.get().then(|| {
                        zgui_elements::r#box()
                            .node_ref(entry)
                            .tabindex(zgui_elements::Focus::Sequential)
                            .child("text")
                    })
                })
                .into_view()
                .build(cx),
        )
    });
    harness.settle(8);
    let guard = entry.text_entry().expect("the block is mounted");
    let held = |harness: &mut zgui_platform_headless::Harness<zgui_runtime::Runtime>| {
        harness.app_mut().windows_mut()[0]
            .host()
            .text_entries_held()
    };
    assert_eq!(held(&mut harness), 1);

    shown.set(false);
    harness.settle(8);
    drop(guard);
    assert_eq!(
        held(&mut harness),
        0,
        "the registration does not outlive the guard"
    );
}
