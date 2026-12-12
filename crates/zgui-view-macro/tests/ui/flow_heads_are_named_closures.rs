//! Heads written as names of closures, which the type check accepts.

extern crate zgui_view as zgui;

use zgui_reactive::RwSignal;
use zgui_reactive::prelude::Get;
use zgui_view::prelude::*;
use zgui_view_macro::view;

fn main() {
    zgui_reactive::install().ok();
    let items: RwSignal<Vec<usize>> = RwSignal::new(Vec::new());
    let shown = RwSignal::new(true);
    let rows = move || items.get();
    let open = move || shown.get();
    let _ = view! {
        if open {
            for item in rows, key = |item: &usize| *item { {item} }
        }
    };
}
