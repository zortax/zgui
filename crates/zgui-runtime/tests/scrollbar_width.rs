//! The width an application states for its scrollbars, and the overlay mode that reserves none.
//!
//! A design with thin bars states their width once for the whole application. In classic mode
//! layout reserves that width out of every scroll container, in CSS pixels at every scale, and the
//! bars are drawn in the gutter it reserves. In overlay mode layout reserves nothing.

use std::sync::Arc;

use zgui_geom::{DevicePx, Size};
use zgui_platform::{Surface, SurfaceEvent};
use zgui_platform_headless::Harness;
use zgui_render::{RenderTarget, Renderer};
use zgui_runtime::{App, AppError, Runtime};
use zgui_view::{BuildCx, IntoView, View};

/// A scroll container whose content is taller than it, holding one box that fills its width.
const CSS: &str = "
root { display: block; width: 100%; height: 100% }
.port { display: block; width: 200px; height: 100px; overflow-x: hidden; overflow-y: scroll }
.filler { display: block; height: 400px }
";

/// A renderer that records the display list instead of drawing it.
fn capture(
    _surface: &Arc<dyn Surface>,
    target: RenderTarget,
) -> Result<Box<dyn Renderer>, AppError> {
    let mut renderer = zgui_testkit_scene::CaptureRenderer::new();
    renderer.configure(target);
    Ok(Box::new(renderer))
}

/// A window holding the scroll container, with the gutter width `width` states.
fn port(width: Option<f32>) -> Harness<Runtime> {
    let scrollbars = match width {
        Some(width) => zgui_runtime::Scrollbars::classic().width(width),
        None => zgui_runtime::Scrollbars::classic(),
    };
    with(scrollbars, CSS)
}

/// A window holding the scroll container, with `scrollbars` and the sheet `css`.
fn with(scrollbars: zgui_runtime::Scrollbars, css: &str) -> Harness<Runtime> {
    let app = App::new()
        .with_title("test")
        .with_size(400.0, 300.0)
        .with_stylesheet(css)
        .with_renderer(Box::new(capture))
        .with_scrollbars(scrollbars);
    let handler = app
        .into_handler(|cx: &mut BuildCx<'_>| {
            let view = zgui_elements::column().class("root").child(
                zgui_elements::column()
                    .class("port")
                    .child(zgui_elements::column().class("filler")),
            );
            Box::new(view.into_view().build(cx)) as Box<dyn zgui_view::Anchor>
        })
        .expect("the reactive runtime installs");
    Harness::new(handler)
}

/// The width of the box the content fills, in device pixels, at `scale`.
fn filler_width(harness: &Harness<Runtime>, scale: f32) -> f32 {
    let window = harness.app().windows().first().expect("a window");
    let layout = window.layout().borrow();
    layout
        .keys()
        .into_iter()
        .filter_map(|key| layout.layout_of(key))
        .map(|resolved| resolved.border_box())
        .find(|rect| rect.size.height.0 == 400.0 * scale)
        .map(|rect| rect.size.width.0)
        .expect("the filler was laid out")
}

#[test]
fn the_default_gutter_is_fifteen_device_pixels() {
    let mut harness = port(None);
    harness.settle(8);
    assert_eq!(filler_width(&harness, 1.0), 185.0);
}

#[test]
fn a_stated_width_is_what_every_scroll_container_reserves() {
    let mut harness = port(Some(10.0));
    harness.settle(8);
    assert_eq!(filler_width(&harness, 1.0), 190.0);
}

#[test]
fn a_stated_width_is_in_css_pixels_at_every_scale() {
    let mut harness = port(Some(10.0));
    harness.settle(8);
    harness.deliver_to_first(SurfaceEvent::ScaleFactorChanged {
        scale_factor: 2.0,
        size: Size::new(DevicePx(800.0), DevicePx(600.0)),
    });
    harness.settle(16);
    assert_eq!(filler_width(&harness, 2.0), 380.0);
}

#[test]
fn overlay_bars_reserve_no_gutter() {
    let mut harness = with(zgui_runtime::Scrollbars::overlay(), CSS);
    harness.settle(8);
    assert_eq!(filler_width(&harness, 1.0), 200.0);
}

#[test]
fn scrollbar_width_picks_the_thin_width_or_none() {
    let thin = format!("{CSS} .port {{ scrollbar-width: thin }}");
    let mut harness = with(zgui_runtime::Scrollbars::classic().width(10.0), &thin);
    harness.settle(8);
    let width = filler_width(&harness, 1.0);
    assert_eq!(width, 195.0, "8/15 of 10, in whole device pixels");

    let none = format!("{CSS} .port {{ scrollbar-width: none }}");
    let mut harness = with(zgui_runtime::Scrollbars::classic(), &none);
    harness.settle(8);
    assert_eq!(filler_width(&harness, 1.0), 200.0);
}

#[test]
fn a_stable_gutter_is_reserved_with_nothing_to_scroll() {
    let css = "
        root { display: block; width: 100%; height: 100% }
        .port { display: block; width: 200px; height: 500px; overflow: auto }
        .filler { display: block; height: 400px }
    ";
    let stable = format!("{css} .port {{ scrollbar-gutter: stable }}");
    let mut harness = with(zgui_runtime::Scrollbars::classic(), &stable);
    harness.settle(8);
    assert_eq!(filler_width(&harness, 1.0), 185.0);
    let both = format!("{css} .port {{ scrollbar-gutter: stable both-edges }}");
    let mut harness = with(zgui_runtime::Scrollbars::classic(), &both);
    harness.settle(8);
    assert_eq!(filler_width(&harness, 1.0), 170.0);
}

#[test]
fn a_class_that_only_changes_scrollbar_width_lays_the_port_out_again() {
    let css = format!("{CSS} .port.bare {{ scrollbar-width: none }}");
    let bare = zgui_reactive::RwSignal::new_local(false);
    let handler = App::new()
        .with_title("test")
        .with_size(400.0, 300.0)
        .with_stylesheet(&css)
        .with_renderer(Box::new(capture))
        .into_handler(move |cx: &mut BuildCx<'_>| {
            use zgui_reactive::prelude::Get;
            let view = zgui_elements::column().class("root").child(
                zgui_elements::column()
                    .class("port")
                    .class_toggle(zgui_interned::ClassName::new("bare"), move || bare.get())
                    .child(zgui_elements::column().class("filler")),
            );
            Box::new(view.into_view().build(cx)) as Box<dyn zgui_view::Anchor>
        })
        .expect("the reactive runtime installs");
    let mut harness = Harness::new(handler);
    harness.settle(8);
    assert_eq!(filler_width(&harness, 1.0), 185.0);
    zgui_reactive::prelude::Set::set(&bare, true);
    harness.settle(8);
    assert_eq!(
        filler_width(&harness, 1.0),
        200.0,
        "the gutter went with the bar"
    );
    zgui_reactive::prelude::Set::set(&bare, false);
    harness.settle(8);
    assert_eq!(filler_width(&harness, 1.0), 185.0, "and came back");
}

#[test]
fn an_inline_scrollbar_width_lays_the_port_out_again() {
    let bare = zgui_reactive::RwSignal::new_local(false);
    let handler = App::new()
        .with_title("test")
        .with_size(400.0, 300.0)
        .with_stylesheet(CSS)
        .with_renderer(Box::new(capture))
        .into_handler(move |cx: &mut BuildCx<'_>| {
            use zgui_reactive::prelude::Get;
            let view = zgui_elements::column().class("root").child(
                zgui_elements::column()
                    .class("port")
                    .style_property("scrollbar-width", move || {
                        bare.get().then(|| "none".to_owned())
                    })
                    .child(zgui_elements::column().class("filler")),
            );
            Box::new(view.into_view().build(cx)) as Box<dyn zgui_view::Anchor>
        })
        .expect("the reactive runtime installs");
    let mut harness = Harness::new(handler);
    harness.settle(8);
    assert_eq!(filler_width(&harness, 1.0), 185.0);
    zgui_reactive::prelude::Set::set(&bare, true);
    harness.settle(8);
    assert_eq!(
        filler_width(&harness, 1.0),
        200.0,
        "the inline declaration took"
    );
}
