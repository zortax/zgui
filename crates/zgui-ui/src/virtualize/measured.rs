//! Which rows of a list whose rows differ in height are worth building.

use std::ops::Range;

/// The rows a list of rows of different heights builds, and the space that replaces the others.
///
/// The counterpart of [`VirtualWindow`](crate::virtualize::VirtualWindow) for rows that are
/// measured rather than declared. [`lead`] is the height of every row before the built run and
/// [`trail`] the height of every row after it, each row counted at its measured height or, before
/// it was ever built, at its estimate. Every length is in CSS pixels.
///
/// ```
/// use zgui_ui::virtualize::measured_window;
///
/// // A hundred rows of 20 px and 60 px in turn, a 400 px port scrolled 2 000 px down.
/// let heights: Vec<f32> = (0..100).map(|row| if row % 2 == 0 { 20.0 } else { 60.0 }).collect();
/// let seen = measured_window(&heights, 400.0, 2_000.0, 2, None);
/// assert_eq!(seen.first, 48, "row 50 is at the top of the port, after two rows of slack");
/// assert_eq!(seen.lead, 1_920.0);
/// assert_eq!(seen.total(heights.iter().copied()), 4_000.0);
/// ```
///
/// [`lead`]: MeasuredWindow::lead
/// [`trail`]: MeasuredWindow::trail
#[derive(Copy, Clone, PartialEq, Debug, Default)]
pub struct MeasuredWindow {
    /// How many rows the list has, built and unbuilt alike.
    pub rows: usize,
    /// The index of the first row that is built.
    pub first: usize,
    /// How many rows are built, counting from [`MeasuredWindow::first`].
    pub count: usize,
    /// The height of every row before the first built one, in CSS pixels.
    pub lead: f32,
    /// The height of every row after the last built one, in CSS pixels.
    pub trail: f32,
}

impl MeasuredWindow {
    /// The indices that are built, in order.
    #[must_use]
    pub fn indices(&self) -> Range<usize> {
        self.first..self.end()
    }

    /// Whether `index` is one of the rows that is built.
    #[must_use]
    pub const fn contains(&self, index: usize) -> bool {
        index >= self.first && index < self.first + self.count
    }

    /// The index one past the last built row.
    #[must_use]
    pub const fn end(&self) -> usize {
        self.first + self.count
    }

    /// The height of the whole list when the built rows are as tall as `heights` says.
    #[must_use]
    pub fn total(&self, heights: impl IntoIterator<Item = f32>) -> f32 {
        let built: f32 = heights
            .into_iter()
            .skip(self.first)
            .take(self.count)
            .map(usable)
            .sum();
        self.lead + built + self.trail
    }
}

/// The rows worth building for a list whose rows are `heights` CSS pixels tall.
///
/// `viewport` is how tall the scrollport is and `offset` how far its top is below the top of the
/// first row, both in CSS pixels. A negative offset means the port shows space above the rows.
/// `overscan` is how many rows to build beyond each edge of the port.
///
/// `built` is the window built so far, as a range of indices into the same rows. It is kept as
/// long as both of these hold, so a scroll of a few rows rebuilds nothing:
///
/// 1. It holds every row in the port and all but one of the overscan rows beyond each edge, or
///    every row up to the end of the list where the list ends sooner.
/// 2. It holds no more than twice the overscan beyond either edge.
///
/// Otherwise the window is the rows in the port and `overscan` rows beyond each edge.
///
/// A port of zero height still builds the row at its top, so a list whose container takes its
/// height from the content has something to measure. An offset past the last row builds the last
/// rows. An empty list builds nothing.
#[must_use]
pub fn measured_window(
    heights: &[f32],
    viewport: f32,
    offset: f32,
    overscan: usize,
    built: Option<Range<usize>>,
) -> MeasuredWindow {
    let rows = heights.len();
    if rows == 0 {
        return MeasuredWindow::default();
    }
    let viewport = if viewport.is_finite() {
        viewport.max(0.0)
    } else {
        0.0
    };
    let offset = if offset.is_finite() { offset } else { 0.0 };

    let (shown_first, shown_end) = shown(heights, offset, offset + viewport);
    let margin = overscan.saturating_sub(1);
    let kept = built.filter(|range| {
        range.start <= range.end
            && range.end <= rows
            && range.start <= shown_first.saturating_sub(margin)
            && range.end >= (shown_end + margin).min(rows)
            && range.start + 2 * overscan >= shown_first
            && range.end <= shown_end + 2 * overscan
    });
    let range = kept
        .unwrap_or_else(|| shown_first.saturating_sub(overscan)..(shown_end + overscan).min(rows));

    MeasuredWindow {
        rows,
        first: range.start,
        count: range.len(),
        lead: heights[..range.start].iter().copied().map(usable).sum(),
        trail: heights[range.end..].iter().copied().map(usable).sum(),
    }
}

/// The rows between `top` and `bottom`: the first one whose bottom edge is below `top`, up to the
/// first one that starts at or below `bottom`.
///
/// Never empty: a port past the last row shows the last row, and a port of no height shows the
/// row at its top.
fn shown(heights: &[f32], top: f32, bottom: f32) -> (usize, usize) {
    let last = heights.len() - 1;
    let mut at = 0.0;
    let mut first = None;
    for (index, height) in heights.iter().copied().map(usable).enumerate() {
        if first.is_none() && at + height > top {
            first = Some(index);
        }
        if let Some(first) = first
            && index > first
            && at >= bottom
        {
            return (first, index);
        }
        at += height;
    }
    let first = first.unwrap_or(last);
    (first, heights.len())
}

/// The row the top of the port is on, and how far the top of the port is below the top of that
/// row, for a port whose top is `offset` CSS pixels below the top of the first row.
///
/// Rows of no height are never chosen. A port that starts above the rows is on the first row that
/// has a height, at a negative distance. Nothing when no row below `offset` has a height.
pub(crate) fn anchor(heights: &[f32], offset: f32) -> Option<(usize, f32)> {
    let mut at = 0.0;
    for (index, height) in heights.iter().copied().map(usable).enumerate() {
        if height > 0.0 && at + height > offset {
            return Some((index, offset - at));
        }
        at += height;
    }
    None
}

/// How far the top of row `index` is below the top of the first row.
pub(crate) fn start_of(heights: &[f32], index: usize) -> f32 {
    heights[..index.min(heights.len())]
        .iter()
        .copied()
        .map(usable)
        .sum()
}

/// Whether a list that follows its end still does after a scroll from `previous` to `offset`,
/// with `scrollable` pixels to scroll in all. All three are in CSS pixels.
///
/// Reaching the end makes the list follow it. Short of the end, only a move towards the start
/// stops it. A move away from the start that falls short of the end is content that grew before
/// the scroll to the end was carried out.
pub(crate) fn follows_end(following: bool, previous: f32, offset: f32, scrollable: f32) -> bool {
    if offset >= scrollable - 0.5 {
        true
    } else if offset < previous {
        false
    } else {
        following
    }
}

/// A height as layout uses it: a negative or unreadable one is no height at all.
fn usable(height: f32) -> f32 {
    if height.is_finite() {
        height.max(0.0)
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::{anchor, follows_end, measured_window, start_of};

    /// Rows of 20, 40 and 60 px in turn.
    fn mixed(rows: usize) -> Vec<f32> {
        (0..rows).map(|row| 20.0 * (row % 3 + 1) as f32).collect()
    }

    #[test]
    fn the_spacers_and_the_rows_add_up_to_the_whole_list() {
        let heights = mixed(1_000);
        let whole: f32 = heights.iter().sum();
        for step in 0..100 {
            let seen = measured_window(&heights, 600.0, step as f32 * 397.0, 3, None);
            assert!((seen.total(heights.iter().copied()) - whole).abs() < 0.01);
        }
    }

    #[test]
    fn the_window_is_the_port_and_the_overscan() {
        let heights = mixed(1_000);
        // Row 40 runs from 1 580 to 1 620 px, and the port from 1 610 to 1 710 px.
        let seen = measured_window(&heights, 100.0, 1_610.0, 2, None);
        assert_eq!(
            seen.first, 38,
            "the row under the top of the port, less two"
        );
        // Rows 41 (to 1 680), 42 (to 1 700) and 43 (to 1 740) are in the port too.
        assert_eq!(seen.end(), 46, "the last row in the port, plus two");
        assert_eq!(seen.lead, start_of(&heights, 38));
    }

    #[test]
    fn a_window_that_still_covers_the_port_is_kept() {
        let heights = vec![20.0; 1_000];
        let built = measured_window(&heights, 400.0, 4_000.0, 4, None);
        assert_eq!((built.first, built.end()), (196, 224));

        let nudged = measured_window(&heights, 400.0, 4_020.0, 4, Some(built.indices()));
        assert_eq!(nudged, built, "a scroll of one row rebuilds nothing");

        let moved = measured_window(&heights, 400.0, 4_030.0, 4, Some(built.indices()));
        assert_eq!(
            (moved.first, moved.end()),
            (197, 226),
            "a scroll that leaves two rows of overscan below the port rebuilds the window"
        );

        let far = measured_window(&heights, 400.0, 10_000.0, 4, Some(built.indices()));
        assert_eq!(
            far.first, 496,
            "a window that covers none of the port is replaced"
        );
    }

    #[test]
    fn rows_of_no_height_are_built_but_never_anchor() {
        let heights = [0.0, 0.0, 30.0, 0.0, 30.0];
        assert_eq!(anchor(&heights, -10.0), Some((2, -10.0)));
        assert_eq!(anchor(&heights, 30.0), Some((4, 0.0)));
        assert_eq!(anchor(&heights, 60.0), None);
        let seen = measured_window(&heights, 10.0, 0.0, 0, None);
        assert_eq!(seen.first, 2);
    }

    #[test]
    fn the_end_and_an_empty_list() {
        let heights = mixed(50);
        let past = measured_window(&heights, 400.0, 1_000_000.0, 4, None);
        assert_eq!(past.end(), 50);
        assert_eq!(past.trail, 0.0);
        assert!(past.count > 0);
        assert_eq!(
            measured_window(&[], 400.0, 0.0, 4, None),
            super::MeasuredWindow::default()
        );
    }

    #[test]
    fn a_list_stops_following_its_end_only_when_moved_towards_the_start() {
        assert!(follows_end(false, 6_616.0, 6_635.0, 6_635.0));
        assert!(follows_end(true, 6_616.0, 6_620.0, 6_635.0));
        assert!(!follows_end(true, 6_620.0, 6_600.0, 6_635.0));
        assert!(!follows_end(false, 6_600.0, 6_610.0, 6_635.0));
    }
}
