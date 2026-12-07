//! Overlay scrollbars: drawn over the content, shown while the container scrolls or while the
//! pointer is over a bar, and hidden after the application's delay.

use std::sync::Arc;
use std::time::Duration;

use zgui_geom::{Css, CssPx, Point};
use zgui_layout::fragment::ScrollbarPart;
use zgui_layout::{Axis, FragmentKind};
use zgui_platform::{Surface, SurfaceEvent};
use zgui_platform_headless::Harness;
use zgui_render::{RenderTarget, Renderer};
use zgui_runtime::{App, AppError, Runtime, Scrollbars};
use zgui_view::{BuildCx, IntoView, View};
use zgui_vocab::{
    Modifiers, PointerAction, PointerEvent, ScrollDelta, ScrollPhase, Timestamp, WheelEvent,
};

/// A 400 by 300 window whose root scrolls a page twice its height.
const CSS: &str = "
root { display: block; width: 100%; height: 100%; overflow-x: hidden; overflow-y: auto }
.filler { display: block; width: 100%; height: 600px; background-color: #202020 }
.button { display: block; position: absolute; right: 0; top: 0; width: 40px; height: 40px }
";

/// The hide delay the tests state.
const DELAY: Duration = Duration::from_millis(500);

/// One refresh.
const FRAME: Duration = Duration::from_micros(16_667);

fn capture(
    _surface: &Arc<dyn Surface>,
    target: RenderTarget,
) -> Result<Box<dyn Renderer>, AppError> {
    let mut renderer = zgui_testkit_scene::CaptureRenderer::new();
    renderer.configure(target);
    Ok(Box::new(renderer))
}

/// A window with overlay bars of 10 CSS pixels over the page.
fn page() -> Harness<Runtime> {
    let handler = App::new()
        .with_title("test")
        .with_size(400.0, 300.0)
        .with_stylesheet(CSS)
        .with_renderer(Box::new(capture))
        .with_scrollbars(Scrollbars::overlay().width(10.0).hide_after(DELAY))
        .into_handler(|cx: &mut BuildCx<'_>| {
            let view = zgui_elements::column()
                .class("root")
                .child(zgui_elements::column().class("filler"));
            Box::new(view.into_view().build(cx)) as Box<dyn zgui_view::Anchor>
        })
        .expect("the reactive runtime installs");
    let mut harness = Harness::new(handler);
    harness.settle(8);
    harness
}

fn window(harness: &Harness<Runtime>) -> &zgui_runtime::Window {
    harness.app().windows().first().expect("a window")
}

/// The vertical bar's `part`, on the device.
fn bar(harness: &Harness<Runtime>, part: ScrollbarPart) -> [f32; 4] {
    let window = window(harness);
    let layout = window.layout().borrow();
    for key in layout.keys() {
        for frag in layout.fragments_of_box(key) {
            let Some(fragment) = layout.fragment(*frag) else {
                continue;
            };
            if fragment.kind
                == (FragmentKind::Scrollbar {
                    axis: Axis::Vertical,
                    part,
                })
            {
                let rect = fragment.on_device(fragment.border_box, &window.placements());
                return [
                    rect.origin.x.0,
                    rect.origin.y.0,
                    rect.size.width.0,
                    rect.size.height.0,
                ];
            }
        }
    }
    panic!("no vertical {part:?}");
}

/// Whether the last frame drew a quad inside `rect`, and its colour if it did.
fn drawn_in(harness: &Harness<Runtime>, rect: [f32; 4]) -> Option<[f32; 4]> {
    let scene = window(harness).scene();
    scene
        .primitives
        .quads
        .iter()
        .find(|quad| {
            let ink = quad.ink();
            let placed = scene
                .spatial
                .resolve_at(quad.transform)
                .map_or(ink, |matrix| zgui_geom::transformed_bounds(&matrix, ink));
            placed.size.width.0 > 0.0
                && placed.origin.x.0 >= rect[0] - 0.01
                && placed.origin.y.0 >= rect[1] - 0.01
                && placed.origin.x.0 + placed.size.width.0 <= rect[0] + rect[2] + 0.01
                && placed.origin.y.0 + placed.size.height.0 <= rect[1] + rect[3] + 0.01
        })
        .and_then(|quad| quad.fill.id().and_then(|id| scene.paints.get(id)))
        .and_then(|paint| match paint {
            zgui_scene::Paint::Solid(color) => Some(color.to_premultiplied_srgb()),
            _ => None,
        })
}

/// The element that scrolls: the root.
fn root(harness: &Harness<Runtime>) -> zgui_dom::NodeKey {
    let layout = window(harness).layout().borrow();
    let root = layout.root().expect("a root box");
    layout.node(root).source.expect("an element")
}

/// How far the page is scrolled.
fn offset(harness: &Harness<Runtime>) -> f32 {
    window(harness)
        .scroll()
        .borrow()
        .offset_of(root(harness))
        .y
        .0
}

/// How visible the page's bars were drawn in the last frame.
fn alpha(harness: &Harness<Runtime>) -> f32 {
    window(harness).overlay_bar_alpha(root(harness))
}

/// Runs frames for `total`, one refresh at a time.
fn run(harness: &mut Harness<Runtime>, total: Duration) {
    let mut elapsed = Duration::ZERO;
    while elapsed < total {
        harness.advance(FRAME);
        harness.pump();
        elapsed += FRAME;
    }
}

fn wheel(harness: &mut Harness<Runtime>) {
    harness.deliver_to_first(SurfaceEvent::Wheel {
        event: WheelEvent {
            id: zgui_vocab::PointerId::MOUSE,
            kind: zgui_vocab::PointerKind::Mouse,
            position: Point::<CssPx, Css>::new(CssPx(200.0), CssPx(150.0)),
            delta: ScrollDelta::Pixels(zgui_geom::Size::new(CssPx(0.0), CssPx(40.0))),
            phase: ScrollPhase::Discrete,
        },
        modifiers: Modifiers::NONE,
        timestamp: Timestamp::ORIGIN,
    });
}

fn pointer(harness: &mut Harness<Runtime>, action: PointerAction, at: (f32, f32)) {
    harness.deliver_to_first(SurfaceEvent::Pointer {
        action,
        event: PointerEvent::mouse(Point::<CssPx, Css>::new(CssPx(at.0), CssPx(at.1))),
        modifiers: Modifiers::NONE,
        timestamp: Timestamp::ORIGIN,
    });
    harness.settle(4);
}

#[test]
fn an_overlay_bar_lies_over_the_content_and_is_hidden_until_the_page_scrolls() {
    let mut harness = page();
    let track = bar(&harness, ScrollbarPart::Track);
    assert_eq!(
        track,
        [390.0, 0.0, 10.0, 300.0],
        "over the content at the edge"
    );
    assert_eq!(drawn_in(&harness, track), None, "nothing scrolled yet");

    wheel(&mut harness);
    run(&mut harness, Duration::from_millis(100));
    assert!(offset(&harness) > 0.0, "the page scrolled");
    let thumb = bar(&harness, ScrollbarPart::Thumb);
    assert_eq!(
        drawn_in(&harness, thumb),
        Some([0.0, 0.0, 0.0, 0.35]),
        "a scroll shows the thumb"
    );

    // The wheel starts a smooth scroll, and each of its frames shows the bars again.
    let mut last = offset(&harness);
    loop {
        run(&mut harness, FRAME);
        let now = offset(&harness);
        if now == last {
            break;
        }
        last = now;
    }
    run(&mut harness, DELAY - Duration::from_millis(50));
    assert_eq!(alpha(&harness), 1.0, "still shown within the delay");
    run(&mut harness, Duration::from_millis(150));
    let fading = alpha(&harness);
    assert!(fading > 0.0 && fading < 1.0, "fading: {fading}");
    run(&mut harness, Duration::from_millis(200));
    assert_eq!(alpha(&harness), 0.0, "the delay and the fade have passed");
    harness.settle(8);
}

#[test]
fn hovering_the_strip_shows_the_bar_and_a_hidden_bar_takes_no_press() {
    let mut harness = page();
    let track = bar(&harness, ScrollbarPart::Track);
    let strip = (track[0] + 5.0, 200.0);

    pointer(&mut harness, PointerAction::Pressed, strip);
    pointer(&mut harness, PointerAction::Released, strip);
    assert_eq!(
        offset(&harness),
        0.0,
        "a press on a hidden bar pages nothing"
    );

    pointer(&mut harness, PointerAction::Moved, strip);
    assert_eq!(alpha(&harness), 1.0, "hovering shows it");
    run(&mut harness, DELAY * 3);
    assert_eq!(alpha(&harness), 1.0, "it stays while hovered");

    pointer(&mut harness, PointerAction::Pressed, strip);
    pointer(&mut harness, PointerAction::Released, strip);
    assert!(offset(&harness) > 0.0, "a press on a shown track pages");

    pointer(&mut harness, PointerAction::Moved, (100.0, 100.0));
    run(&mut harness, DELAY - Duration::from_millis(50));
    assert_eq!(
        alpha(&harness),
        1.0,
        "the delay counts from the pointer leaving"
    );
    run(&mut harness, Duration::from_millis(300));
    assert_eq!(alpha(&harness), 0.0, "gone after the pointer left");
    harness.settle(8);
}

#[test]
fn a_shown_thumb_drags_and_stays_shown_while_held() {
    let mut harness = page();
    let track = bar(&harness, ScrollbarPart::Track);
    let x = track[0] + 5.0;
    pointer(&mut harness, PointerAction::Moved, (x, 20.0));
    assert_eq!(alpha(&harness), 1.0);
    pointer(&mut harness, PointerAction::Pressed, (x, 20.0));
    pointer(&mut harness, PointerAction::Moved, (x, 80.0));
    assert!(offset(&harness) > 0.0, "the drag scrolled the page");
    run(&mut harness, DELAY * 3);
    assert_eq!(alpha(&harness), 1.0, "a held bar stays shown");
    pointer(&mut harness, PointerAction::Released, (x, 80.0));
    pointer(&mut harness, PointerAction::Moved, (100.0, 100.0));
    run(&mut harness, DELAY + Duration::from_millis(300));
    assert_eq!(alpha(&harness), 0.0);
    harness.settle(8);
}

#[test]
fn a_box_drawn_over_the_bar_takes_the_pointer() {
    const COVERED: &str = "
        root, .root { display: block; width: 100%; height: 100% }
        .port { display: block; width: 100%; height: 100%; overflow-y: auto }
        .filler { display: block; height: 600px }
        .cover { position: fixed; right: 0; top: 0; width: 50px; height: 300px }
    ";
    let handler = App::new()
        .with_title("test")
        .with_size(400.0, 300.0)
        .with_stylesheet(COVERED)
        .with_renderer(Box::new(capture))
        .with_scrollbars(Scrollbars::overlay().width(10.0).hide_after(DELAY))
        .into_handler(|cx: &mut BuildCx<'_>| {
            let view = zgui_elements::column()
                .class("root")
                .child(
                    zgui_elements::column()
                        .class("port")
                        .child(zgui_elements::column().class("filler")),
                )
                .child(zgui_elements::column().class("cover"));
            Box::new(view.into_view().build(cx)) as Box<dyn zgui_view::Anchor>
        })
        .expect("the reactive runtime installs");
    let mut harness = Harness::new(handler);
    harness.settle(8);
    let track = bar(&harness, ScrollbarPart::Track);
    let port = {
        let window = window(&harness);
        let layout = window.layout().borrow();
        layout
            .keys()
            .into_iter()
            .find(|key| {
                layout
                    .fragments_of_box(*key)
                    .iter()
                    .filter_map(|frag| layout.fragment(*frag))
                    .any(|it| matches!(it.kind, FragmentKind::Scrollbar { .. }))
            })
            .and_then(|key| layout.node(key).source)
            .expect("the port has bars")
    };
    pointer(&mut harness, PointerAction::Moved, (track[0] + 5.0, 100.0));
    assert_eq!(
        window(&harness).overlay_bar_alpha(port),
        0.0,
        "the cover is over the bar, so the bar is not hovered"
    );
}
