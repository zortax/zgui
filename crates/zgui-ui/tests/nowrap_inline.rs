//! A line that may not wrap stays one line when the text inside it sits in nested inline elements.
//!
//! The shaper marks a break after every inline box, and the edges of a nested inline element reach
//! it as inline boxes. A line that overflows its box must still stay whole, so that
//! `text-overflow` cuts it off at the box edge.

mod desktop;
mod device;
mod painted;

use zgui::geom::{Device, DevicePx, Rect};
use zgui::view;
use zgui::view::NodeRef;
use zgui_ui::prelude::*;
use zgui_ui_tokens::prelude::*;

use crate::desktop::renderer;
use crate::painted::stage::Stage;

const SHEET: &str = ":root { background-color: #ffffff; font-size: 12px }
    .row { display: flex; flex-direction: row; align-items: center; gap: 7px; width: 360px; height: 22px; overflow: hidden }
    .mark { flex: 0 0 auto; width: 12px; height: 12px }
    .label { flex: 0 1 auto; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap }
    .lit { font-weight: 600 }
    .note { flex: 1 1 0; min-width: 0; white-space: nowrap; overflow: hidden; text-align: right }";

/// Text far wider than the row, with a break opportunity after every slash.
const LONG: &str = "try.k8s.io/ingress-nginx/controller:v1.9.4@sha256:abcdef0123456789abcdef";

#[test]
fn an_overflowing_label_of_nested_runs_stays_one_line() {
    let nested = NodeRef::new();
    let single = NodeRef::new();
    let bare = NodeRef::new();
    let Some(stage) = Stage::open(SHEET, move || {
        view! {
            column {
                row(class = "row") {
                    box(class = "mark") {}
                    box(class = "label", node_ref = nested) {
                        text(class = "lit") {"regis"}
                        text {{LONG}}
                    }
                    text(class = "note") {"3 pods"}
                }
                row(class = "row") {
                    box(class = "mark") {}
                    box(class = "label", node_ref = single) {
                        text {{LONG}}
                    }
                }
                row(class = "row") {
                    box(class = "mark") {}
                    text(class = "label", node_ref = bare) {{LONG}}
                }
            }
        }
    }) else {
        return;
    };
    let host = &stage.handles().host;
    let height = |node: NodeRef| {
        let node = node.get_untracked().expect("the label is in the tree");
        host.window_box(node)
            .expect("the label has a box")
            .size
            .height
            .0
    };
    let line = height(bare);
    assert!(line > 0.0);
    assert_eq!(height(single), line, "one nested run stays on one line");
    assert_eq!(height(nested), line, "several nested runs stay on one line");
}

/// The glyphs of the last frame that lie wholly inside `field`, from left to right.
fn glyphs_in(
    sprites: &[Rect<DevicePx, Device>],
    field: Rect<DevicePx, Device>,
) -> Vec<Rect<DevicePx, Device>> {
    let mut inside: Vec<_> = sprites
        .iter()
        .copied()
        .filter(|ink| {
            ink.left() >= field.left()
                && ink.right() <= field.right()
                && ink.top() >= field.top()
                && ink.bottom() <= field.bottom()
        })
        .collect();
    inside.sort_by(|a, b| a.origin.x.0.total_cmp(&b.origin.x.0));
    inside
}

/// A placeholder too wide for its field stays on the line of the text a person types, and ends in
/// an ellipsis before the field's right padding. The two lines stay level when the vertical
/// padding is not the same at the top and the bottom.
#[test]
fn an_overflowing_placeholder_ends_in_an_ellipsis_on_the_text_line() {
    const SHEET: &str = ":root { background-color: #ffffff }
        .field { width: 160px }
        .field .lopsided { padding: 1px 12px 9px }";
    let fields = [
        NodeRef::new(),
        NodeRef::new(),
        NodeRef::new(),
        NodeRef::new(),
    ];
    let stage = crate::desktop::stage::Stage::open(SHEET, move || {
        let typed = || zgui::prelude::RwSignal::new_local("try".to_owned());
        view! {
            ThemeProvider(scheme = ColorScheme::Light) {
                column {
                    box(class = "field") { Input(placeholder = LONG, node_ref = fields[0]) }
                    box(class = "field") { Input(value = typed(), node_ref = fields[1]) }
                    box(class = "field") {
                        Input(placeholder = LONG, class = "lopsided", node_ref = fields[2])
                    }
                    box(class = "field") {
                        Input(value = typed(), class = "lopsided", node_ref = fields[3])
                    }
                }
            }
        }
    });
    let sprites = renderer::last_sprite_bounds();
    let field = |index: usize| {
        let node = fields[index]
            .get_untracked()
            .expect("the field is in the tree");
        stage
            .handles()
            .host
            .window_box(node)
            .expect("the field has a box")
    };
    // The first three glyphs are "try" in both fields, so their ink is the same shape.
    let top_of_line = |index: usize| -> Vec<f32> {
        let field = field(index);
        glyphs_in(&sprites, field)
            .iter()
            .take(3)
            .map(|ink| ink.top().0 - field.top().0)
            .collect()
    };

    let placeholder = field(0);
    assert_eq!(placeholder.size.width.0, 160.0);
    let glyphs = glyphs_in(&sprites, placeholder);
    assert!(glyphs.len() > 3, "the placeholder is drawn: {glyphs:?}");
    // One pixel of border and twelve of padding on each side.
    let start = placeholder.left().0 + 13.0;
    let end = placeholder.right().0 - 13.0;
    assert!(
        glyphs[0].left().0 >= start - 1.0,
        "{glyphs:?} starts before {start}"
    );
    let last = glyphs.last().expect("a glyph");
    assert!(last.right().0 <= end + 0.5, "{glyphs:?} runs past {end}");

    for (placeholder, typed) in [(0, 1), (2, 3)] {
        let line = top_of_line(typed);
        assert_eq!(line.len(), 3, "the typed text is drawn");
        assert_eq!(
            top_of_line(placeholder),
            line,
            "the placeholder is level with typed text"
        );
    }
}
