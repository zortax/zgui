//! Selecting and copying text outside editable elements, through the whole loop.
//!
//! A paragraph opts in with `user-select: text`. The pointer selects in it the way it selects in a
//! field, the selection is painted as bands, and the copy chord puts the selected text on the
//! platform's clipboard. Text that does not opt in selects nothing.
//!
//! The fixed face makes one cluster eight device pixels wide, so an offset and an x are the same
//! fact twice.

mod support;

use std::cell::Cell;
use std::rc::Rc;

use zgui_geom::{CssPx, Device, DevicePx, Point, Rect};
use zgui_platform::{ClipboardFormat, ClipboardKind, PlatformCx, SurfaceEvent};
use zgui_view::{BuildCx, IntoView, View};
use zgui_vocab::{
    Key, KeyCode, KeyEvent, KeyState, Modifiers, PhysicalKey, PointerAction, PointerEvent,
    Timestamp,
};

/// The sheet: a selectable paragraph first, a paragraph that says nothing below it.
const CSS: &str = "root { display: block; width: 400px; height: 300px; padding: 12px 20px }
                   text { display: block; color: rgb(0, 102, 204) }
                   .selectable { user-select: text }
                   .link { display: inline }";

/// One cluster's advance in device pixels, from the fixed face at the initial font size.
const ADVANCE: f32 = 8.0;

/// A window with the two paragraphs, and how often the link inside the first one was clicked.
struct Script {
    /// The window being driven.
    harness: zgui_platform_headless::Harness<zgui_runtime::Runtime>,
    /// How many clicks reached the link.
    clicks: Rc<Cell<u32>>,
    /// When the next pointer action is delivered, in milliseconds after the start.
    at: u64,
}

impl Script {
    /// Opens the window: "alpha " then the link "beta", then " gamma", and below it "delta".
    fn open() -> Self {
        let clicks = Rc::new(Cell::new(0_u32));
        let clicked = Rc::clone(&clicks);
        let mut harness = support::app_with_text(CSS, move |cx: &mut BuildCx<'_>| {
            let clicked = Rc::clone(&clicked);
            Box::new(
                zgui_elements::column()
                    .class("root")
                    .child(
                        zgui_elements::text()
                            .class("selectable")
                            .child("alpha ")
                            .child(
                                zgui_elements::text()
                                    .class("link")
                                    .on(zgui_view::events::CLICK, move |_| {
                                        clicked.set(clicked.get() + 1);
                                    })
                                    .child("beta"),
                            )
                            .child(" gamma"),
                    )
                    .child(zgui_elements::text().child("delta"))
                    .into_view()
                    .build(cx),
            )
        });
        harness.settle(8);
        Self {
            harness,
            clicks,
            at: 0,
        }
    }

    /// The line of paragraph `index`, on the device.
    fn line(&self, index: usize) -> Rect<DevicePx, Device> {
        let mut lines = support::lines_on_device(&self.harness.app().windows()[0]);
        lines.sort_by(|a, b| a.origin.y.0.total_cmp(&b.origin.y.0));
        lines[index]
    }

    /// The point at the middle of cluster `cluster` on the line of paragraph `index`.
    fn at(&self, index: usize, cluster: f32) -> (f32, f32) {
        let line = self.line(index);
        (
            line.origin.x.0 + ADVANCE * cluster,
            line.origin.y.0 + line.size.height.0 / 2.0,
        )
    }

    /// Delivers one pointer action, and lets the frames it produced settle.
    fn point(&mut self, action: PointerAction, (x, y): (f32, f32)) {
        self.harness.deliver_to_first(SurfaceEvent::Pointer {
            action,
            event: PointerEvent::mouse(Point::new(CssPx(x), CssPx(y))),
            modifiers: Modifiers::NONE,
            timestamp: Timestamp::ORIGIN + std::time::Duration::from_millis(self.at),
        });
        self.harness.settle(8);
    }

    /// Presses at `from`, drags to `to` and lets go there.
    fn drag(&mut self, from: (f32, f32), to: (f32, f32)) {
        // Far enough apart in time that no two presses count as one double press.
        self.at += 1_000;
        self.point(PointerAction::Moved, from);
        self.point(PointerAction::Pressed, from);
        self.point(PointerAction::Moved, to);
        self.point(PointerAction::Released, to);
    }

    /// Presses and lets go twice at `at`, soon enough to count as a double press.
    fn double_press(&mut self, at: (f32, f32)) {
        self.at += 1_000;
        self.point(PointerAction::Moved, at);
        for _ in 0..2 {
            self.point(PointerAction::Pressed, at);
            self.point(PointerAction::Released, at);
            self.at += 50;
        }
    }

    /// Presses the copy chord.
    fn copy(&mut self) {
        self.harness.deliver_to_first(SurfaceEvent::Key {
            state: KeyState::Pressed,
            event: KeyEvent {
                key: Key::Character("c".into()),
                key_without_modifiers: Key::Character("c".into()),
                physical: PhysicalKey::Code(KeyCode::KeyC),
                location: zgui_vocab::KeyLocation::Standard,
                repeat: false,
            },
            modifiers: Modifiers::PRIMARY,
            timestamp: Timestamp::ORIGIN,
        });
        self.harness.settle(8);
    }

    /// What the platform's clipboard holds.
    fn clipboard(&self) -> Option<String> {
        self.harness
            .platform()
            .clipboard()
            .read_blocking(ClipboardKind::Standard, ClipboardFormat::Text)
            .ok()
            .and_then(|data| data.as_text().map(str::to_owned))
    }

    /// How many quads the display list holds once the whole surface is drawn again.
    ///
    /// A frame emits only what its damage reaches, so the frame that ended a drag holds none of
    /// the bands it left on the screen.
    fn quads(&mut self) -> usize {
        for occluded in [true, false] {
            self.harness
                .deliver_to_first(SurfaceEvent::Occluded(occluded));
            self.harness.advance(std::time::Duration::from_millis(20));
            self.harness.settle(8);
        }
        self.harness.app().windows()[0]
            .scene()
            .primitives
            .quads
            .len()
    }
}

#[test]
fn a_drag_over_text_that_opts_in_paints_a_band_and_the_copy_chord_copies_it() {
    let mut script = Script::open();
    let before = script.quads();
    let (from, to) = (script.at(0, 1.2), script.at(0, 8.2));
    script.drag(from, to);
    assert_eq!(script.quads(), before + 1, "the selection was not painted");

    script.copy();
    assert_eq!(script.clipboard().as_deref(), Some("lpha be"));
}

#[test]
fn a_double_press_selects_the_word_under_it() {
    let mut script = Script::open();
    let at = script.at(0, 13.5);
    script.double_press(at);
    script.copy();
    assert_eq!(script.clipboard().as_deref(), Some("gamma"));
}

#[test]
fn text_that_does_not_opt_in_selects_nothing() {
    let mut script = Script::open();
    let before = script.quads();
    let (from, to) = (script.at(1, 0.5), script.at(1, 4.5));
    script.drag(from, to);
    assert_eq!(script.quads(), before);

    script.copy();
    assert_eq!(script.clipboard(), None);
}

#[test]
fn a_press_elsewhere_clears_the_selection() {
    let mut script = Script::open();
    let before = script.quads();
    let (from, to) = (script.at(0, 1.2), script.at(0, 8.2));
    script.drag(from, to);
    let elsewhere = script.at(1, 2.5);
    script.drag(elsewhere, elsewhere);
    assert_eq!(
        script.quads(),
        before,
        "the band outlived the press elsewhere"
    );

    script.copy();
    assert_eq!(script.clipboard(), None);
}

#[test]
fn a_click_in_selectable_text_still_clicks_and_a_drag_does_not() {
    let mut script = Script::open();
    let link = script.at(0, 7.5);
    script.drag(link, link);
    assert_eq!(
        script.clicks.get(),
        1,
        "a plain click on the link did not reach it"
    );

    let end = script.at(0, 9.5);
    script.drag(link, end);
    assert_eq!(
        script.clicks.get(),
        1,
        "a drag that selected text clicked the link it started on"
    );
}
