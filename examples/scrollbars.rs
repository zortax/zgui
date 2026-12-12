//! Scrollbars: the two modes, and the CSS properties that style a bar.
//!
//! Run it with `cargo run -p zgui-examples --example scrollbars` for classic bars, or with
//! `cargo run -p zgui-examples --example scrollbars -- overlay` for overlay bars. Two more
//! arguments are optional: `--width <css px>` and `--hide <ms>`.
//!
//! What to try:
//!
//! * **classic** bars have a gutter: the rows end before the bar. The pane with
//!   `scrollbar-gutter: stable` keeps its gutter with nothing to scroll;
//! * **overlay** bars take no space. They show while a pane scrolls and while the pointer is over
//!   a bar, and hide after the delay. A press on a hidden bar reaches the row under it;
//! * the **cycle** button moves one pane through `scrollbar-width: auto`, `thin` and `none`;
//! * the **coloured** pane sets `scrollbar-color`, and the pane beside it sets only the thumb
//!   with `--zgui-scrollbar-thumb`.
//!
//! The sheet states `color-scheme: light`, so the default thumb is the dark one that shows on these
//! white panes whatever the desktop prefers.

use std::time::Duration;

use zgui::Scrollbars;
use zgui::prelude::*;

/// How many rows a pane holds.
const ROWS: usize = 40;

/// One pane: a title, and a scroll container of rows.
#[component]
fn Pane(
    /// What the pane shows.
    title: &'static str,
    /// The pane's own class, which the sheet styles.
    class: &'static str,
    /// How many rows the pane holds.
    #[prop(default = ROWS)]
    rows: usize,
) -> impl IntoView {
    view! {
        column(class = "pane") {
            label(class = "pane__title") {{title}}
            column(class = format!("pane__scroll {class}")) {
                for index in move || (0..rows).collect::<Vec<_>>(), key = |index: &usize| *index {
                    row(class = "pane__row") {{format!("{title}: row {}", index + 1)}}
                }
            }
        }
    }
}

/// The pane whose `scrollbar-width` a button cycles.
#[component]
fn Cycled() -> impl IntoView {
    let (width, set_width) = signal(0_u8);
    let name = move || match width.get() {
        0 => "scrollbar-width: auto",
        1 => "scrollbar-width: thin",
        _ => "scrollbar-width: none",
    };
    view! {
        column(class = "pane") {
            row(class = "pane__head") {
                label(class = "pane__title") {{name}}
                spacer()
                control(
                    class = "button",
                    tabindex = Focus::Sequential,
                    on:click = move |_| set_width.update(|width| *width = (*width + 1) % 3)
                ) {
                    "cycle"
                }
            }
            column(
                class = "pane__scroll wide",
                class:thin = move || width.get() == 1,
                class:bare = move || width.get() == 2
            ) {
                for index in move || (0..ROWS).collect::<Vec<_>>(), key = |index: &usize| *index {
                    row(class = "pane__row") {{format!("row {} is wider than its pane", index + 1)}}
                }
            }
        }
    }
}

/// Every pane.
#[component]
fn Gallery() -> impl IntoView {
    view! {
        column(class = "gallery") {
            row(class = "gallery__row") {
                Pane(title = "default", class = "")
                Cycled()
                Pane(title = "stable gutter", class = "stable", rows = 3)
            }
            row(class = "gallery__row") {
                Pane(title = "scrollbar-color", class = "coloured")
                Pane(title = "thumb only", class = "thumb-only")
                Pane(title = "both edges", class = "both-edges", rows = 3)
            }
        }
    }
}

/// How it looks.
const SHEET: &str = css!(
    ":root {
        color-scheme: light;
        background-color: #f4f5f7;
        color: #1d2230;
        font-family: sans-serif;
        font-size: 13px;
    }

    .gallery { gap: 16px; padding: 16px; width: 100%; height: 100%; }
    .gallery__row { gap: 16px; flex: 1 1 0; min-height: 0; }

    .pane {
        flex: 1 1 0;
        min-width: 0;
        gap: 6px;
    }
    .pane__head { align-items: center; gap: 8px; }
    .pane__title { font-size: 12px; color: #5b6478; }

    .pane__scroll {
        flex: 1 1 0;
        min-height: 0;
        overflow-y: auto;
        border: 1px solid #d5d9e2;
        border-radius: 8px;
        background-color: #ffffff;
    }
    .pane__row {
        flex: none;
        height: 28px;
        padding: 0 10px;
        align-items: center;
        border-bottom: 1px solid #eef0f4;
        white-space: nowrap;
    }
    .pane__row:hover { background-color: #eef3ff; }

    .wide { overflow-x: auto; }
    .wide .pane__row { width: 900px; }
    .thin { scrollbar-width: thin; }
    .bare { scrollbar-width: none; }

    .stable { scrollbar-gutter: stable; }
    .both-edges { scrollbar-gutter: stable both-edges; }

    .coloured { scrollbar-color: #3b6cf6 #dfe6fb; }
    .thumb-only { --zgui-scrollbar-thumb: #e0457b; }

    .button {
        padding: 4px 10px;
        border-radius: 6px;
        border: 1px solid #c9cfdb;
        background-color: #ffffff;
    }
    .button:hover { background-color: #eef3ff; }"
);

/// The scrollbars the command line asks for.
fn scrollbars() -> Scrollbars {
    let mut args = std::env::args().skip(1);
    let mut bars = Scrollbars::classic();
    let mut width = None;
    let mut hide = None;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "overlay" => bars = Scrollbars::overlay(),
            "classic" => bars = Scrollbars::classic(),
            "--width" => width = args.next().and_then(|value| value.parse::<f32>().ok()),
            "--hide" => hide = args.next().and_then(|value| value.parse::<u64>().ok()),
            other => eprintln!("ignored argument: {other}"),
        }
    }
    if let Some(width) = width {
        bars = bars.width(width);
    }
    if let Some(hide) = hide {
        bars = bars.hide_after(Duration::from_millis(hide));
    }
    bars
}

fn main() -> Result<(), zgui::Error> {
    let bars = scrollbars();
    let title = if bars.is_overlay() {
        "Scrollbars: overlay"
    } else {
        "Scrollbars: classic"
    };
    app()
        .with_application_id("dev.zgui.Scrollbars")
        .with_title(title)
        .with_size(900.0, 600.0)
        .with_stylesheet(SHEET)
        .with_scrollbars(bars)
        .run(|| view! { Gallery() })
}
