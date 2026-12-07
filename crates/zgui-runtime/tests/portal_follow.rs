//! A portal aimed at an element that a reactive hole drops and builds again, in a real document.
//!
//! The document drops a removed element, so the content has to leave the old target before that
//! happens, or it goes with it.

mod support;

use zgui_reactive::RwSignal;
use zgui_reactive::prelude::{Get, Set};
use zgui_view::{AnyView, BuildCx, IntoView, NodeRef, Portal, View};

const CSS: &str = "root { display: block; width: 400px; height: 300px }
                   box { display: block; width: 200px; height: 40px }";

#[test]
fn the_content_survives_its_target_going_and_moves_under_the_new_one() {
    let bar = NodeRef::new();
    let title = NodeRef::new();
    let shown = RwSignal::new_local(true);
    let mut harness = support::app(CSS, move |cx: &mut BuildCx<'_>| {
        Box::new(
            zgui_elements::column()
                .class("root")
                .child(move || shown.get().then(|| zgui_elements::r#box().node_ref(bar)))
                .child(
                    zgui_elements::r#box().child(
                        Portal::new(move || {
                            AnyView::new(zgui_elements::r#box().node_ref(title).child("title"))
                        })
                        .into_node(bar),
                    ),
                )
                .into_view()
                .build(cx),
        )
    });
    harness.settle(8);
    let parent_of_title = |harness: &mut zgui_platform_headless::Harness<zgui_runtime::Runtime>| {
        let node = title.get().expect("the title is built");
        harness.app_mut().windows_mut()[0].dom_handle().parent(node)
    };
    assert_eq!(parent_of_title(&mut harness), bar.get(), "under the target");

    shown.set(false);
    harness.settle(8);
    assert!(bar.get().is_none());
    let title_node = title.get().expect("the title is still built");
    assert!(
        harness.app_mut().windows_mut()[0]
            .dom_handle()
            .is_live(title_node),
        "the content outlives its target"
    );
    assert!(
        parent_of_title(&mut harness).is_some(),
        "the content is back where the portal is written"
    );

    shown.set(true);
    harness.settle(8);
    assert!(bar.get().is_some());
    assert_eq!(
        parent_of_title(&mut harness),
        bar.get(),
        "under the new target"
    );
}
