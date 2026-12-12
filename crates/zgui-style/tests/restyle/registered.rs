//! The scrollbar properties the user-agent sheet registers as not inherited.

use crate::support::Harness;

/// The computed text of the custom property `name` on `node`.
fn text(harness: &Harness, node: zgui_dom::NodeIndex, name: &str) -> Option<String> {
    let style = harness
        .document
        .node(node)
        .primary_style()
        .expect("the element is styled");
    zgui_css::values::custom::text(&style, name).map(str::to_owned)
}

#[test]
fn a_registered_scrollbar_width_stays_on_the_element_that_declares_it() {
    let mut harness = Harness::new();
    let parent = harness.append(harness.root, "column");
    let child = harness.append(parent, "box");
    harness.set_classes(parent, &["p"]);
    harness.add_author(".p { --zgui-scrollbar-width: thin; --zgui-scrollbar-color: red blue }");
    harness.frame();
    assert_eq!(
        text(&harness, parent, "zgui-scrollbar-width").as_deref(),
        Some("thin")
    );
    assert_eq!(
        text(&harness, child, "zgui-scrollbar-width"),
        None,
        "the child does not inherit it"
    );
    assert_eq!(
        text(&harness, child, "zgui-scrollbar-color").as_deref(),
        Some("red blue"),
        "the colour inherits"
    );
}
