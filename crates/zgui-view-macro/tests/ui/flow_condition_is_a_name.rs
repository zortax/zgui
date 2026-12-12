//! A bare name written as a condition, holding a value that is read once.

extern crate zgui_view as zgui;

use zgui_view::prelude::*;
use zgui_view_macro::view;

fn main() {
    let open = true;
    let _ = view! { if open { "shown" } };
}
