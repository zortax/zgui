//! Several application stylesheets: each call adds one, and they cascade in call order.

mod support;

use zgui_platform_headless::Harness;
use zgui_runtime::App;
use zgui_view::{BuildCx, IntoView, View};

/// The width and height of every laid-out box in the first window.
fn sizes(harness: &Harness<zgui_runtime::Runtime>) -> Vec<(f32, f32)> {
    let window = harness.app().windows().first().expect("a window");
    let layout = window.layout().borrow();
    layout
        .keys()
        .into_iter()
        .filter_map(|key| layout.layout_of(key))
        .map(|resolved| {
            let size = resolved.border_box().size;
            (size.width.0, size.height.0)
        })
        .collect()
}

#[test]
fn every_application_sheet_applies_and_the_later_one_wins() {
    let handler = App::new()
        .with_title("test")
        .with_size(400.0, 300.0)
        .with_stylesheet(
            "root { display: block } .panel { display: block; height: 60px; width: 120px }",
        )
        .with_stylesheet(".panel { width: 250px }")
        .with_renderer(Box::new(support::capture))
        .into_handler(|cx: &mut BuildCx<'_>| {
            let view = zgui_elements::r#box().class("panel").into_view();
            Box::new(view.build(cx)) as Box<dyn zgui_view::Anchor>
        })
        .expect("the reactive runtime installs");
    let mut harness = Harness::new(handler);
    harness.settle(8);

    let laid_out = sizes(&harness);
    // The height comes from the first sheet only; the width of the second sheet wins.
    assert!(
        laid_out.contains(&(250.0, 60.0)),
        "no box is 250x60, so a sheet did not apply in call order: {laid_out:?}"
    );
}

#[test]
fn app_stylesheet_overrides_view_installed_and_lazy_sheets() {
    use std::cell::Cell;
    use std::rc::Rc;

    use zgui_reactive::prelude::{Get, Set};
    use zgui_reactive::{LocalStorage, RenderEffect, RwSignal};

    let trigger_slot: Rc<Cell<Option<RwSignal<u8, LocalStorage>>>> = Rc::new(Cell::new(None));
    let trigger_for_view = Rc::clone(&trigger_slot);
    let handler = App::new()
        .with_title("test")
        .with_size(400.0, 300.0)
        .with_stylesheet(
            "root { display: block } :root { --panel-w: 280px; } .panel { width: var(--panel-w); height: 70px; }",
        )
        .with_renderer(Box::new(support::capture))
        .into_handler(move |cx: &mut BuildCx<'_>| {
            zgui_view::install_stylesheet(
                "zgui-ui-theme",
                ":root { --panel-w: 90px; } .panel { display: block; width: 90px; height: 40px; }",
            );
            let step = RwSignal::new_local(0u8);
            trigger_for_view.set(Some(step));
            let eff = RenderEffect::new(move |_| match step.get() {
                1 => {
                    // Lazy sheet installed on a subsequent frame must insert before app sheets.
                    zgui_view::install_stylesheet(
                        "lazy-widget",
                        ":root { --panel-w: 55px; } .panel { width: 55px; height: 30px; }",
                    );
                }
                2 => {
                    // In-place replacement of the existing theme sheet must also remain before app sheets.
                    zgui_view::install_stylesheet(
                        "zgui-ui-theme",
                        ":root { --panel-w: 111px; --panel-extra: 18px; } .panel { display: block; width: 111px; height: 44px; }",
                    );
                }
                _ => {}
            });
            zgui_reactive::on_cleanup_local(move || drop(eff));
            let view = zgui_elements::r#box().class("panel").into_view();
            Box::new(view.build(cx)) as Box<dyn zgui_view::Anchor>
        })
        .expect("the reactive runtime installs");

    let mut harness = Harness::new(handler);
    harness.settle(8);
    let initial = sizes(&harness);
    assert!(
        initial.contains(&(280.0, 70.0)),
        "app stylesheet should override view-installed tokens and rules on first mount: {initial:?}"
    );

    let step = trigger_slot.get().expect("view built");
    step.set(1);
    harness.settle(8);
    let after_lazy = sizes(&harness);
    assert!(
        after_lazy.contains(&(280.0, 70.0)),
        "app stylesheet must still win after lazily installing a new view sheet: {after_lazy:?}"
    );

    step.set(2);
    harness.settle(8);
    let after_replace = sizes(&harness);
    assert!(
        after_replace.contains(&(280.0, 70.0)),
        "app stylesheet must still win after replacing an existing view sheet in place: {after_replace:?}"
    );
}

#[test]
fn dynamic_view_sheet_replacement_disables_filters_on_same_frame() {
    use std::cell::Cell;
    use std::rc::Rc;

    use zgui_reactive::prelude::{Get, Set};
    use zgui_reactive::{LocalStorage, RenderEffect, RwSignal};

    let attr_slot: Rc<Cell<Option<RwSignal<bool, LocalStorage>>>> = Rc::new(Cell::new(None));
    let sheet_slot: Rc<Cell<Option<RwSignal<bool, LocalStorage>>>> = Rc::new(Cell::new(None));
    let attr_for_view = Rc::clone(&attr_slot);
    let sheet_for_view = Rc::clone(&sheet_slot);
    let handler = App::new()
        .with_title("test")
        .with_size(400.0, 300.0)
        .with_stylesheet("root { display: block }")
        .with_renderer(Box::new(support::capture))
        .into_handler(move |cx: &mut BuildCx<'_>| {
            zgui_view::install_stylesheet(
                "dynamic-card",
                ".card { display: block; width: 100px; height: 50px; }",
            );
            let active = RwSignal::new_local(false);
            let install_rule = RwSignal::new_local(false);
            attr_for_view.set(Some(active));
            sheet_for_view.set(Some(install_rule));
            let eff = RenderEffect::new(move |_| {
                if install_rule.get() {
                    zgui_view::install_stylesheet(
                        "dynamic-card",
                        ".card { display: block; width: 100px; height: 50px; } .card[data-expanded=\"true\"] { width: 220px; }",
                    );
                }
            });
            zgui_reactive::on_cleanup_local(move || drop(eff));
            let view = zgui_elements::r#box()
                .class("card")
                .attribute(
                    zgui_view::AttrName::new("data-expanded"),
                    move || active.get().then(|| "true".to_owned()),
                )
                .into_view();
            Box::new(view.build(cx)) as Box<dyn zgui_view::Anchor>
        })
        .expect("the reactive runtime installs");

    let mut harness = Harness::new(handler);
    harness.settle(8);
    assert!(sizes(&harness).contains(&(100.0, 50.0)));

    // Replace the sheet with a selector referencing a brand-new attribute and flip that attribute
    // on the exact same tick so single-frame filter invalidation is exercised.
    sheet_slot.get().expect("sheet signal").set(true);
    attr_slot.get().expect("attr signal").set(true);
    assert_eq!(
        harness.pump(),
        1,
        "expected exactly one frame for the simultaneous update"
    );
    let after = sizes(&harness);
    assert!(
        after.contains(&(220.0, 50.0)),
        "same-frame command sheet replacement must invalidate stale selector filters: {after:?}"
    );
}
