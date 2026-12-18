//! Which redraws on X11 follow a loss of the window's pixels.
//!
//! X11 discards a window's pixels when it maps the window, and when it uncovers a window that no
//! compositor redirects. winit turns each `Expose` into a redraw, through the same queue as the
//! redraws the application asks for, so a redraw that nobody asked for is an `Expose`. An `Expose`
//! can merge into a requested redraw. The pointer events of a map ask for one, for example. The
//! `VisibilityNotify` that X11 sends before those `Expose` events records the loss in that case.

use std::sync::atomic::{AtomicBool, Ordering};

/// What the next redraw of one X11 window must know about its pixels.
#[derive(Debug, Default)]
pub(crate) struct Exposure {
    /// Whether a redraw was requested since the last one arrived.
    requested: AtomicBool,
    /// Whether the window became visible since the last redraw arrived.
    uncovered: AtomicBool,
}

impl Exposure {
    /// Records a redraw request.
    pub(crate) fn requested(&self) {
        self.requested.store(true, Ordering::Relaxed);
    }

    /// Records that the window became visible, wholly or in part.
    pub(crate) fn uncovered(&self) {
        self.uncovered.store(true, Ordering::Relaxed);
    }

    /// Whether the redraw that arrived now must draw the whole window.
    pub(crate) fn take(&self) -> bool {
        let requested = self.requested.swap(false, Ordering::Relaxed);
        let uncovered = self.uncovered.swap(false, Ordering::Relaxed);
        uncovered || !requested
    }
}

#[cfg(test)]
mod tests {
    use super::Exposure;

    #[test]
    fn only_a_redraw_nobody_asked_for_or_an_uncovered_window_loses_the_pixels() {
        let exposure = Exposure::default();
        exposure.requested();
        assert!(!exposure.take(), "a requested redraw keeps the pixels");
        assert!(exposure.take(), "a redraw nobody asked for is an Expose");

        exposure.uncovered();
        exposure.requested();
        assert!(
            exposure.take(),
            "an Expose merged into a request still loses the pixels"
        );
        exposure.requested();
        assert!(!exposure.take(), "the loss is reported once");
    }
}
