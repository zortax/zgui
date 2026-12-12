//! A key pressed after the focused element left the document.
//!
//! An element can leave the document late in a frame, after the frame has checked where focus is:
//! an observation delivered after layout is the case here, and a toast whose exit animation ends
//! is the case in an application. When the next thing to arrive is a key, it has to reach the
//! document rather than the element that has gone.

mod support;

use std::cell::Cell;
use std::rc::Rc;

use zgui_platform::SurfaceEvent;
use zgui_reactive::prelude::{Get, GetUntracked, Set};
use zgui_reactive::{RenderEffect, RwSignal};
use zgui_view::{BuildCx, IntoView, NodeRef, View, ViewHost};
use zgui_vocab::{Key, KeyCode, KeyEvent, KeyState, Modifiers, NamedKey, PhysicalKey, Timestamp};

/// A control, and a box that grows when asked.
const CSS: &str = "
root { display: block; width: 400px; height: 300px }
control { display: block; width: 100px; height: 24px }
.grows { display: block; width: 10px; height: 10px }
.grows.grown { height: 20px }
";

/// Presses one key and lets the frames it produced settle.
fn press(
    harness: &mut zgui_platform_headless::Harness<zgui_runtime::Runtime>,
    key: NamedKey,
    code: KeyCode,
) {
    harness.deliver_to_first(SurfaceEvent::Key {
        state: KeyState::Pressed,
        event: KeyEvent::named(key, PhysicalKey::Code(code)),
        modifiers: Modifiers::NONE,
        timestamp: Timestamp::ORIGIN,
    });
    harness.settle(8);
}

#[test]
fn a_key_after_the_focused_element_left_late_in_a_frame_reaches_the_document() {
    let escapes = Rc::new(Cell::new(0_u32));
    let heard = Rc::clone(&escapes);
    let grow: Rc<Cell<Option<RwSignal<bool, zgui_reactive::LocalStorage>>>> = Rc::default();
    let handed = Rc::clone(&grow);
    let mut harness = support::app_with_text(CSS, move |cx: &mut BuildCx<'_>| {
        let heard = Rc::clone(&heard);
        let grown = RwSignal::new_local(false);
        let shown = RwSignal::new_local(true);
        handed.set(Some(grown));
        // The control goes when the box's new size is observed, which is after layout.
        let grows = NodeRef::new();
        let size = grows.observe_border_size();
        core::mem::forget(RenderEffect::new(move |_| {
            if size.get().is_some_and(|size| size.height.0 > 10.0) {
                shown.set(false);
            }
        }));
        // A key nothing has focus for reaches the root only as a window shortcut.
        let root = NodeRef::new();
        core::mem::forget(RenderEffect::new(move |_| {
            if let Some(shortcut) = root.get().and_then(|_| root.window_shortcut()) {
                core::mem::forget(shortcut);
            }
        }));
        Box::new(
            zgui_elements::column()
                .class("root")
                .node_ref(root)
                .on(
                    zgui_view::events::KEY_DOWN,
                    move |cx: &mut zgui_view::EventCx<'_, _>| {
                        if cx.key == Key::Named(NamedKey::Escape) {
                            heard.set(heard.get() + 1);
                        }
                    },
                )
                .child(zgui_view::Show::new(
                    move || shown.get(),
                    || zgui_view::AnyView::new(zgui_elements::control()),
                ))
                .child(
                    zgui_elements::column()
                        .class("grows")
                        .class_toggle(zgui_view::ClassName::new("grown"), move || grown.get())
                        .node_ref(grows),
                )
                .into_view()
                .build(cx),
        )
    });
    harness.settle(8);
    press(&mut harness, NamedKey::Tab, KeyCode::Tab);
    let window = &harness.app().windows()[0];
    assert!(
        window.host().focused().get_untracked().is_some(),
        "the control did not take focus"
    );

    grow.get().expect("the view was built").set(true);
    harness.settle(8);
    press(&mut harness, NamedKey::Escape, KeyCode::Escape);
    assert_eq!(
        escapes.get(),
        1,
        "the key went to the control that had left the document"
    );
}
