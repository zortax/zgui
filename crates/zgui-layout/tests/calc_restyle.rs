//! A box whose `calc()` length survives a colour-only restyle keeps resolving it.
//!
//! A colour change that leaves every layout value equal keeps the box's engine style, while the
//! old lowering and the `calc()` expressions it interned go away with the old style and the new
//! lowering interns its own. The box must then name the expressions of its new lowering: the old
//! identifiers may be reissued to other expressions or stay free.

mod support;

use support::find::{rect, with_class};
use support::{Element, Fixture, lay_out, measurer};

#[test]
fn a_calc_inset_resolves_after_a_colour_restyle_and_a_removal() {
    let mut fixture = Fixture::new(
        Element::new("root").children(vec![
            Element::new("box").classes(&["kept"]),
            Element::new("box").classes(&["going"]),
        ]),
        "root { display: block }
         box { display: block; height: 20px }",
    );
    let mut store = fixture.box_tree();
    let mut content = measurer();
    let kept = with_class(&fixture, "kept");
    let going = with_class(&fixture, "going");
    fixture.edit_and_sync_boxes(&mut store, |edit| {
        edit.set_style_property(kept, "margin-left", Some("calc(50% + 3px)"));
        edit.set_style_property(kept, "color", Some("red"));
        edit.set_style_property(going, "margin-left", Some("calc(25% + 1px)"));
    });
    lay_out(&mut store, &mut content, 800.0, 600.0);
    assert_eq!(rect(&store, &fixture, "kept").0, 403.0);

    // The recolour lets go of the kept box's expression first, then the removal of the other.
    fixture.edit_restyle_and_patch(&mut store, |edit| {
        edit.set_style_property(kept, "color", Some("blue"));
    });
    fixture.edit_and_sync_boxes(&mut store, |edit| edit.remove(going));
    lay_out(&mut store, &mut content, 400.0, 600.0);
    assert_eq!(rect(&store, &fixture, "kept").0, 203.0);
}
