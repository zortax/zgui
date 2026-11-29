//! A diagnostic probe: what a frame costs when it builds or removes many static rows.
//!
//! This probe gates nothing and `cargo xtask` does not run it.
//!
//! ```text
//! cargo run --release -p zgui-bench --bin mount-probe -- --rows 1000 --cycles 7
//! ```
//!
//! The document is an overview page with a card of library components and a keyed table of
//! orders, and a messages page with one card per message. The probe makes three changes, each in
//! both directions, and prints the median time of each frame phase:
//!
//! | Cell | Change |
//! |---|---|
//! | `rows.remove`, `rows.build` | the search hides each order, then shows each order again |
//! | `page.messages`, `page.overview` | the page is replaced |
//! | `filter.hide`, `filter.show` | each fourth order leaves, then comes back between the others |
//!
//! With `--rows 30` the page cells measure the fixed cost of the page, which is mostly the
//! library components.
//!
//! `--stages` lists the time after each stage mark of each cell and the work counters it moved.
//!
//! The accessibility listener of the headless surface is off, as for an application with no
//! accessibility client. `--a11y` turns it on. `ZGUI_STYLE_THREADS` and `ZGUI_LAYOUT_THREADS` set
//! the width of the pools, as for each application.

#![forbid(unsafe_code)]

#[path = "mount-probe/fixture.rs"]
mod fixture;
#[path = "mount-probe/phases.rs"]
mod phases;

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use zgui::app::Fonts;
use zgui::geom::{DevicePx, Size};
use zgui::platform::SurfaceEvent;
use zgui::prelude::*;
use zgui::render::{RenderTarget, Renderer};
use zgui::runtime::{App, AppError, Runtime};
use zgui::view::{Anchor, BuildCx};
use zgui_platform_headless::Harness;
use zgui_ui::prelude::Checked;

use crate::fixture::{Ctx, Page, RootProps};
use crate::phases::{PHASES, Split};

/// The width of the window in CSS pixels.
const WIDTH: f32 = 1280.0;

/// The height of the window in CSS pixels.
const HEIGHT: f32 = 800.0;

/// One refresh at 144 Hz.
const TICK: Duration = Duration::from_micros(6_944);

/// How many marks the ring keeps. One frame writes about 60.
const MARKS: usize = 8192;

/// The options of one run.
struct Args {
    /// How many orders and messages the document holds.
    rows: usize,
    /// How many times each change is made in each direction.
    cycles: usize,
    /// Whether the surface has an accessibility listener.
    a11y: bool,
    /// Whether the report lists each stage mark of each cell.
    stages: bool,
}

impl Args {
    /// Reads the options from the command line.
    fn parse() -> Result<Self, String> {
        let mut args = Self {
            rows: 1000,
            cycles: 7,
            a11y: false,
            stages: false,
        };
        let mut words = std::env::args().skip(1);
        while let Some(word) = words.next() {
            let mut number = |name: &str| -> Result<usize, String> {
                words
                    .next()
                    .and_then(|value| value.parse().ok())
                    .ok_or_else(|| format!("{name} takes a number"))
            };
            match word.as_str() {
                "--rows" => args.rows = number("--rows")?,
                "--cycles" => args.cycles = number("--cycles")?.max(1),
                "--a11y" => args.a11y = true,
                "--stages" => args.stages = true,
                other => return Err(format!("unknown option `{other}`")),
            }
        }
        Ok(args)
    }
}

/// Opens the window over the document and returns the harness and the signals.
fn open(args: &Args) -> Result<(Harness<Runtime>, Ctx), String> {
    let render = |_surface: &std::sync::Arc<dyn zgui::platform::Surface>,
                  target: RenderTarget|
     -> Result<Box<dyn Renderer>, AppError> {
        let mut renderer = zgui_testkit_scene::CaptureRenderer::new();
        renderer.configure(target);
        Ok(Box::new(renderer))
    };
    let fonts = Fonts::system();
    let metrics = fonts.clone();
    let shaping = fonts.clone();
    let raster = fonts;
    let rows = args.rows;
    let ctx_cell: Rc<RefCell<Option<Ctx>>> = Rc::new(RefCell::new(None));
    let ctx_for_view = Rc::clone(&ctx_cell);
    let runtime = App::new()
        .with_title("mount-probe")
        .with_size(WIDTH, HEIGHT)
        .with_stylesheet(fixture::SHEET)
        .with_renderer(Box::new(render))
        .with_metrics(Box::new(move || metrics.metrics()))
        .with_text_engine(Box::new(move || {
            Box::new(zgui_layout::Paragraphs::new(shaping.shaper()))
        }))
        .with_glyph_raster(Box::new(move || raster.raster()))
        .into_handler(move |cx: &mut BuildCx<'_>| -> Box<dyn Anchor> {
            let ctx = ctx_for_view
                .borrow()
                .expect("the probe makes the signals before the window opens");
            Box::new(
                view! { Root(count = rows, ctx = ctx) }
                    .into_view()
                    .build(cx),
            )
        })
        .map_err(|error| format!("zgui runtime: {error:?}"))?;
    let ctx = runtime.scope().with(Ctx::new);
    *ctx_cell.borrow_mut() = Some(ctx);
    let mut harness = Harness::new(runtime);
    for surface in harness.platform().offscreens() {
        surface.set_a11y_listener(args.a11y);
    }
    harness.deliver_to_first(SurfaceEvent::Resized(Size::new(
        DevicePx(WIDTH),
        DevicePx(HEIGHT),
    )));
    rest(&mut harness);
    if let Some(error) = harness.app().failure().take() {
        return Err(format!("zgui runtime: {error:?}"));
    }
    Ok((harness, ctx))
}

/// Runs frames until the window asks for no more, so the next change starts from rest.
fn rest(harness: &mut Harness<Runtime>) {
    harness.settle(256);
    for _ in 0..8 {
        harness.advance(TICK);
        harness.pump();
    }
    harness.settle(256);
}

/// What one change measured.
struct Sample {
    /// The time per phase.
    split: Split,
    /// How many elements the frame restyled.
    restyled: String,
    /// What the box tree did.
    boxes: String,
    /// The time after each stage mark.
    stages: Vec<(&'static str, f64)>,
    /// The work counters the change moved.
    counters: zgui_profile::Counters,
}

/// Makes one change and returns what its frames cost.
fn measure(harness: &mut Harness<Runtime>, change: impl FnOnce()) -> Sample {
    zgui_profile::latency::clear();
    let before = zgui_profile::counter::snapshot();
    change();
    harness.settle(256);
    let counters = before.delta(&zgui_profile::counter::snapshot());
    let marks = zgui_profile::latency::recent();
    rest(harness);
    Sample {
        split: phases::split(&marks),
        restyled: phases::note(&marks, "f.restyled").to_owned(),
        boxes: phases::note(&marks, "b.why").to_owned(),
        stages: phases::stages(&marks),
        counters,
    }
}

/// One change of the document and the change that puts it back.
struct Pair {
    /// The name of the forward cell.
    forward: &'static str,
    /// The name of the backward cell.
    backward: &'static str,
    /// The forward change.
    there: fn(Ctx),
    /// The backward change.
    back: fn(Ctx),
}

/// The pairs, in the order the report lists them.
const PAIRS: [Pair; 3] = [
    Pair {
        forward: "rows.remove",
        backward: "rows.build",
        there: |ctx| ctx.hidden.set(true),
        back: |ctx| ctx.hidden.set(false),
    },
    Pair {
        forward: "page.messages",
        backward: "page.overview",
        there: |ctx| ctx.page.set(Page::Messages),
        back: |ctx| ctx.page.set(Page::Overview),
    },
    Pair {
        forward: "filter.hide",
        backward: "filter.show",
        there: |ctx| ctx.shown[1].set(Checked::No),
        back: |ctx| ctx.shown[1].set(Checked::Yes),
    },
];

/// Prints the median of `samples` per phase as one table row and one machine line per phase.
fn report(cell: &str, rows: usize, samples: &[Sample], stages: bool) {
    let column = |index: usize| {
        phases::median(
            samples
                .iter()
                .map(|sample| sample.split.phases[index])
                .collect(),
        )
    };
    let commit = phases::median(
        samples
            .iter()
            .map(|sample| sample.split.before_commit())
            .collect(),
    );
    let least = samples
        .iter()
        .map(|sample| sample.split.before_commit())
        .fold(f64::INFINITY, f64::min);
    let frames = samples
        .iter()
        .map(|sample| sample.split.frames)
        .max()
        .unwrap_or(0);
    print!("{cell:<14}");
    for index in 0..PHASES.len() {
        print!(" {:>9.2}", column(index) / 1000.0);
    }
    println!(
        " {:>9.2} {:>9.2} {frames:>6}",
        commit / 1000.0,
        least / 1000.0
    );
    for (index, phase) in PHASES.iter().enumerate() {
        println!("MOUNT\t{cell}\t{rows}\t{phase}\t{:.1}", column(index));
    }
    println!("MOUNT\t{cell}\t{rows}\tcommit\t{commit:.1}");
    println!("MOUNT\t{cell}\t{rows}\tcommit_min\t{least:.1}");
    if let Some(first) = samples.first() {
        println!("NOTE\t{cell}\trestyled={}\t{}", first.restyled, first.boxes);
        if stages {
            println!("COUNT\t{cell}\t{:?}", first.counters);
            for (stage, _) in &first.stages {
                let median = phases::median(
                    samples
                        .iter()
                        .filter_map(|sample| sample.stages.iter().find(|(name, _)| name == stage))
                        .map(|(_, micros)| *micros)
                        .collect(),
                );
                if median >= 50.0 {
                    println!("STAGE\t{cell}\t{stage}\t{:.2}", median / 1000.0);
                }
            }
        }
    }
}

fn main() -> Result<(), String> {
    let args = Args::parse()?;
    zgui_profile::latency::retain(MARKS);
    let (mut harness, ctx) = open(&args)?;

    println!(
        "mount-probe rows={} cycles={} a11y={} (median ms per phase)",
        args.rows, args.cycles, args.a11y
    );
    print!("{:<14}", "cell");
    for phase in PHASES {
        print!(" {phase:>9}");
    }
    println!(" {:>9} {:>9} {:>6}", "commit", "min", "frames");

    for pair in &PAIRS {
        let mut there = Vec::with_capacity(args.cycles);
        let mut back = Vec::with_capacity(args.cycles);
        // One unmeasured round, so each measured change repeats content that was mounted before.
        measure(&mut harness, || (pair.there)(ctx));
        measure(&mut harness, || (pair.back)(ctx));
        for _ in 0..args.cycles {
            there.push(measure(&mut harness, || (pair.there)(ctx)));
            back.push(measure(&mut harness, || (pair.back)(ctx)));
        }
        report(pair.forward, args.rows, &there, args.stages);
        report(pair.backward, args.rows, &back, args.stages);
    }
    if let Some(error) = harness.app().failure().take() {
        return Err(format!("zgui runtime: {error:?}"));
    }
    Ok(())
}
