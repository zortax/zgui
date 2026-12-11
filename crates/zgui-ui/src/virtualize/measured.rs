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
    window_in(&Extents::new(heights), viewport, offset, overscan, built)
}

/// [`measured_window`] for rows held in `extents`.
pub(crate) fn window_in(
    extents: &Extents,
    viewport: f32,
    offset: f32,
    overscan: usize,
    built: Option<Range<usize>>,
) -> MeasuredWindow {
    let rows = extents.len();
    if rows == 0 {
        return MeasuredWindow::default();
    }
    let viewport = if viewport.is_finite() {
        viewport.max(0.0)
    } else {
        0.0
    };
    let offset = if offset.is_finite() { offset } else { 0.0 };

    let (shown_first, shown_end) = shown(extents, offset, offset + viewport);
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
        lead: extents.start_of(range.start),
        trail: extents.total() - extents.start_of(range.end),
    }
}

/// The rows between `top` and `bottom`: the first one whose bottom edge is below `top`, up to the
/// first one that starts at or below `bottom`.
///
/// Never empty: a port past the last row shows the last row, and a port of no height shows the
/// row at its top.
fn shown(extents: &Extents, top: f32, bottom: f32) -> (usize, usize) {
    let rows = extents.len();
    let first = extents.ending_after(top).min(rows - 1);
    let end = extents.starting_at(bottom).clamp(first + 1, rows);
    (first, end)
}

/// The row the top of the port is on, and how far the top of the port is below the top of that
/// row, for a port whose top is `offset` CSS pixels below the top of the first row.
///
/// Rows of no height are never chosen. A port that starts above the rows is on the first row that
/// has a height, at a negative distance. Nothing when no row below `offset` has a height.
pub(crate) fn anchor(extents: &Extents, offset: f32) -> Option<(usize, f32)> {
    // Below the start, the first row with a height is the first one that ends after zero.
    let index = extents.ending_after(offset.max(0.0));
    (index < extents.len()).then(|| (index, offset - extents.start_of(index)))
}

/// The heights of a list's rows, with the running totals that place each row.
///
/// A row's start, the row at a given distance from the top and a change of one height each take
/// time in the logarithm of the number of rows. The totals are a Fenwick tree in `f64`, so a long
/// list sums without drift.
#[derive(Clone, Debug, Default)]
pub(crate) struct Extents {
    /// Each row's height, as layout uses it.
    heights: Vec<f32>,
    /// The tree, indexed from one: entry `i` is the sum of the `i & i.wrapping_neg()` rows that end
    /// at row `i`.
    tree: Vec<f64>,
}

impl Extents {
    /// The rows `heights` tall.
    pub(crate) fn new(heights: &[f32]) -> Self {
        Self::read(heights.iter().copied())
    }

    /// The rows `heights` tall, read once.
    pub(crate) fn read(heights: impl IntoIterator<Item = f32>) -> Self {
        let heights: Vec<f32> = heights.into_iter().map(usable).collect();
        let mut tree = vec![0.0; heights.len() + 1];
        for (index, height) in heights.iter().enumerate() {
            let at = index + 1;
            tree[at] += f64::from(*height);
            let parent = at + (at & at.wrapping_neg());
            if parent < tree.len() {
                tree[parent] += tree[at];
            }
        }
        Self { heights, tree }
    }

    /// How many rows there are.
    pub(crate) fn len(&self) -> usize {
        self.heights.len()
    }

    /// Makes row `index` `height` tall.
    pub(crate) fn set(&mut self, index: usize, height: f32) {
        let height = usable(height);
        let delta = f64::from(height) - f64::from(self.heights[index]);
        self.heights[index] = height;
        if delta == 0.0 {
            return;
        }
        let mut at = index + 1;
        while at < self.tree.len() {
            self.tree[at] += delta;
            at += at & at.wrapping_neg();
        }
    }

    /// How far the top of row `index` is below the top of the first row. Past the last row, the
    /// height of the whole list.
    pub(crate) fn start_of(&self, index: usize) -> f32 {
        let mut at = index.min(self.len());
        let mut sum = 0.0;
        while at > 0 {
            sum += self.tree[at];
            at -= at & at.wrapping_neg();
        }
        sum as f32
    }

    /// The height of the whole list.
    pub(crate) fn total(&self) -> f32 {
        self.start_of(self.len())
    }

    /// The first row whose bottom edge is below `y`, or the number of rows when none is.
    pub(crate) fn ending_after(&self, y: f32) -> usize {
        // The most rows whose total is at most `y`: the row after them ends below it.
        self.descend(|total, left| total <= left, y)
    }

    /// The first row that starts at or below `y`, or the number of rows when none does.
    pub(crate) fn starting_at(&self, y: f32) -> usize {
        // The most rows whose total is under `y`: the row after them starts at or below it.
        let under = self.descend(|total, left| total < left, y);
        if under == 0 && f64::from(y) <= 0.0 {
            0
        } else {
            under + 1
        }
    }

    /// The largest count of leading rows whose running total each step of the descent accepts.
    fn descend(&self, accept: impl Fn(f64, f64) -> bool, y: f32) -> usize {
        let rows = self.len();
        let mut at = 0;
        let mut left = f64::from(y);
        let mut step = if rows == 0 {
            0
        } else {
            1 << (usize::BITS - 1 - rows.leading_zeros())
        };
        while step > 0 {
            let next = at + step;
            if next <= rows && accept(self.tree[next], left) {
                at = next;
                left -= self.tree[next];
            }
            step >>= 1;
        }
        at
    }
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
    use super::{Extents, anchor, follows_end, measured_window};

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
        assert_eq!(seen.lead, Extents::new(&heights).start_of(38));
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
        let extents = Extents::new(&heights);
        assert_eq!(anchor(&extents, -10.0), Some((2, -10.0)));
        assert_eq!(anchor(&extents, 30.0), Some((4, 0.0)));
        assert_eq!(anchor(&extents, 60.0), None);
        let seen = measured_window(&heights, 10.0, 0.0, 0, None);
        assert_eq!(seen.first, 2);
    }

    #[test]
    fn the_totals_agree_with_a_plain_sum_after_changes() {
        let mut heights: Vec<f32> = (0..300).map(|row| (row * 7 % 5) as f32 * 10.0).collect();
        let mut extents = Extents::new(&heights);
        for (row, height) in [(0, 35.0), (150, 0.0), (299, 12.5), (64, -4.0)] {
            heights[row] = f32::max(height, 0.0);
            extents.set(row, height);
        }
        let mut at = 0.0;
        for (row, height) in heights.iter().enumerate() {
            assert_eq!(extents.start_of(row), at);
            if *height > 0.0 {
                assert_eq!(
                    extents.ending_after(at),
                    row,
                    "row {row} ends after its own start"
                );
                assert_eq!(
                    extents.starting_at(at + 0.5),
                    row + 1,
                    "row {row} starts before"
                );
            }
            at += height;
        }
        assert_eq!(extents.total(), at);
        assert_eq!(extents.ending_after(at), heights.len());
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
