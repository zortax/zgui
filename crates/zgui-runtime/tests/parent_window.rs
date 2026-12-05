//! Windows that belong to another window.
//!
//! The parent is named by its handle and read when the window opens: a parent that is still
//! pending is found, a parent that has closed gives no parent, and a window opened again after a
//! resume names the surface its parent has then.

mod support;

use zgui_platform::Surface;
use zgui_platform_headless::Harness;
use zgui_runtime::Runtime;
use zgui_runtime::windows::{WindowHandle, WindowOptions};
use zgui_view::{Anchor, BuildCx, IntoView, View};

use support::app;

/// The stylesheet every window here is styled by.
const SHEET: &str = "root { display: block } column { display: block }";

/// A view that builds one empty column.
fn empty(cx: &mut BuildCx<'_>) -> Box<dyn Anchor> {
    Box::new(zgui_elements::column().into_view().build(cx))
}

/// An application with its main window open, and the handle of that window.
fn main_window() -> (Harness<Runtime>, WindowHandle) {
    let mut harness = app(SHEET, empty);
    harness.settle(8);
    let main = harness.app().windows()[0].handle().clone();
    (harness, main)
}

/// Asks for a window that `options` describes.
fn open(harness: &Harness<Runtime>, options: WindowOptions) -> WindowHandle {
    harness
        .app()
        .scope()
        .with(|| zgui_runtime::use_windows().open(options, zgui_elements::column))
}

/// The newest surface whose title is `title`.
///
/// The headless platform keeps the surfaces a suspend took away, so the newest one is the one the
/// window draws into.
fn titled(
    harness: &Harness<Runtime>,
    title: &str,
) -> std::sync::Arc<zgui_platform_headless::OffscreenSurface> {
    harness
        .platform()
        .offscreens()
        .into_iter()
        .rev()
        .find(|surface| surface.requested_attributes().title.as_str() == title)
        .unwrap_or_else(|| panic!("no surface is titled {title}"))
}

#[test]
fn a_window_opens_with_its_parent_surface_and_its_modal_hint() {
    let (mut harness, main) = main_window();
    let dialog = open(
        &harness,
        WindowOptions::new("dialog")
            .with_parent(&main)
            .with_modal(true),
    );
    harness.settle(8);
    assert!(dialog.is_open());

    let parent = harness.app().windows()[0].surface().id();
    let attributes = titled(&harness, "dialog").requested_attributes();
    assert_eq!(attributes.parent, Some(parent));
    assert!(attributes.modal);
    harness.shut_down();
}

#[test]
fn a_parent_that_is_still_pending_is_found() {
    let (mut harness, _main) = main_window();
    let tools = open(&harness, WindowOptions::new("tools"));
    let palette = open(&harness, WindowOptions::new("palette").with_parent(&tools));
    harness.settle(8);
    assert!(palette.is_open());

    let attributes = titled(&harness, "palette").requested_attributes();
    assert_eq!(attributes.parent, Some(titled(&harness, "tools").id()));
    assert!(!attributes.modal);
    harness.shut_down();
}

#[test]
fn a_parent_that_has_closed_means_no_parent() {
    let (mut harness, _main) = main_window();
    let tools = open(&harness, WindowOptions::new("tools"));
    harness.settle(8);
    tools.close();
    harness.settle(8);

    let palette = open(&harness, WindowOptions::new("palette").with_parent(&tools));
    harness.settle(8);
    assert!(palette.is_open(), "a window whose parent has closed opens");
    assert_eq!(
        titled(&harness, "palette").requested_attributes().parent,
        None
    );
    harness.shut_down();
}

#[test]
fn a_window_closes_on_its_own_and_leaves_its_parent_open() {
    let (mut harness, main) = main_window();
    let dialog = open(&harness, WindowOptions::new("dialog").with_parent(&main));
    harness.settle(8);

    dialog.close();
    harness.settle(8);
    assert!(!dialog.is_open());
    assert!(main.is_open());
    assert_eq!(harness.platform().offscreens().len(), 1);
    harness.shut_down();
}

#[test]
fn a_window_opened_again_after_a_resume_names_its_parent_new_surface() {
    let (mut harness, main) = main_window();
    let _dialog = open(&harness, WindowOptions::new("dialog").with_parent(&main));
    harness.settle(8);
    let before = titled(&harness, "dialog").requested_attributes().parent;

    harness.suspend();
    harness.resume();
    harness.settle(8);

    let parent = titled(&harness, "test").id();
    let after = titled(&harness, "dialog").requested_attributes().parent;
    assert_eq!(after, Some(parent));
    assert_ne!(after, before, "the parent surface is new after a resume");
    harness.shut_down();
}
