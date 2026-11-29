//! The time of one change, split by frame phase.
//!
//! The frame writes a latency mark at the start of each stage. The gap between two marks belongs
//! to the earlier one, and each stage belongs to one phase of the table.

use zgui_profile::latency::Recorded;

/// The phases of the table, in column order.
pub(crate) const PHASES: [&str; 9] = [
    "flush",
    "restyle",
    "boxes",
    "layout",
    "fragments",
    "paint",
    "a11y",
    "recycle",
    "other",
];

/// The column of the phase that holds the time before the frame is committed.
const RECYCLE: usize = 7;

/// Returns the column of the phase `stage` belongs to.
fn phase_of(stage: &str) -> usize {
    match stage {
        "f.flush" | "f.commands" => 0,
        "f.restyle" | "f.restyled" | "f.brushes" | "t.reshaped" => 1,
        "d.boxes" | "f.boxes" | "b.why" => 2,
        "d.prelayout" | "f.layout" | "w.laidout" => 3,
        stage if stage.starts_with("l.") => 3,
        "f.fragments" | "d.postlayout" => 4,
        "f.paint" | "f.painted" | "draw.in" => 5,
        "f.a11y" => 6,
        "f.recycle" | "f.recycle.layout" | "f.recycle.text" | "f.recycle.document" => RECYCLE,
        stage if stage.starts_with("p.") || stage.starts_with("d.post") => 5,
        _ => 8,
    }
}

/// The time of one change in microseconds, per phase.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Split {
    /// The time of each phase of [`PHASES`].
    pub(crate) phases: [f64; PHASES.len()],
    /// How many frames the change took.
    pub(crate) frames: usize,
}

impl Split {
    /// The time of all phases.
    pub(crate) fn total(&self) -> f64 {
        self.phases.iter().sum()
    }

    /// The time of the phases that run before the frame is committed.
    pub(crate) fn before_commit(&self) -> f64 {
        self.total() - self.phases[RECYCLE]
    }
}

/// Splits the marks of one change by phase.
///
/// The gap after `f.end` is the time between two frames and belongs to no phase.
pub(crate) fn split(marks: &[Recorded]) -> Split {
    let mut split = Split::default();
    for pair in marks.windows(2) {
        let (here, next) = (&pair[0], &pair[1]);
        if here.stage == "f.end" {
            split.frames += 1;
            continue;
        }
        if !here.stage.starts_with(['f', 'd', 'b', 'w', 'p', 't', 'l']) {
            continue;
        }
        let gap = next.at_ns.saturating_sub(here.at_ns);
        #[expect(
            clippy::cast_precision_loss,
            reason = "a gap of one frame, far below the 52 bits a float holds"
        )]
        let micros = gap as f64 / 1000.0;
        split.phases[phase_of(here.stage)] += micros;
    }
    if marks.last().is_some_and(|last| last.stage == "f.end") {
        split.frames += 1;
    }
    split
}

/// Returns the note of the first `stage` mark in `marks`.
pub(crate) fn note<'marks>(marks: &'marks [Recorded], stage: &str) -> &'marks str {
    marks
        .iter()
        .find(|mark| mark.stage == stage && !mark.note.is_empty())
        .map_or("", |mark| mark.note.as_str())
}

/// Returns the median of `samples`.
pub(crate) fn median(mut samples: Vec<f64>) -> f64 {
    if samples.is_empty() {
        return 0.0;
    }
    samples.sort_by(f64::total_cmp);
    samples[samples.len() / 2]
}

/// Returns the time after each stage mark of one change in microseconds, in first-seen order.
pub(crate) fn stages(marks: &[Recorded]) -> Vec<(&'static str, f64)> {
    let mut stages: Vec<(&'static str, f64)> = Vec::new();
    for pair in marks.windows(2) {
        let (here, next) = (&pair[0], &pair[1]);
        if here.stage == "f.end" {
            continue;
        }
        let gap = next.at_ns.saturating_sub(here.at_ns);
        #[expect(
            clippy::cast_precision_loss,
            reason = "a gap of one frame, far below the 52 bits a float holds"
        )]
        let micros = gap as f64 / 1000.0;
        match stages.iter_mut().find(|(stage, _)| *stage == here.stage) {
            Some((_, total)) => *total += micros,
            None => stages.push((here.stage, micros)),
        }
    }
    stages
}
