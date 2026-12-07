//! How an application's scroll containers show their bars.

use core::time::Duration;

/// Where the bars of a scroll container are.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ScrollbarMode {
    /// Each bar has a gutter that layout reserves out of the scroll container, and is always
    /// shown. This is how desktop browsers on Windows and Linux show bars.
    #[default]
    Classic,
    /// The bars take no space. They are drawn over the content at the edge of the scroll
    /// container, show while it scrolls or while the pointer is over a bar, and hide after a
    /// timeout. This is how macOS and mobile platforms show bars.
    Overlay,
}

/// How every window of an application shows its scrollbars.
///
/// ```
/// use core::time::Duration;
/// use zgui_runtime::Scrollbars;
///
/// let thin = Scrollbars::overlay()
///     .width(10.0)
///     .hide_after(Duration::from_millis(800));
/// assert_eq!(thin.width_css(), Some(10.0));
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scrollbars {
    /// Where the bars are.
    mode: ScrollbarMode,
    /// The bar thickness for `scrollbar-width: auto`, in CSS pixels, when the application states it.
    width: Option<f32>,
    /// The bar thickness for `scrollbar-width: thin`, in CSS pixels, when the application states it.
    thin_width: Option<f32>,
    /// How long overlay bars stay shown after the last scroll or hover.
    hide_after: Duration,
}

impl Default for Scrollbars {
    fn default() -> Self {
        Self::classic()
    }
}

impl Scrollbars {
    /// The thickness of a classic bar when the application states none, in device pixels.
    const CLASSIC_WIDTH: f32 = 15.0;
    /// The thickness of a thin classic bar when the application states none, in device pixels.
    const CLASSIC_THIN_WIDTH: f32 = 8.0;
    /// The thickness of an overlay bar when the application states none, in CSS pixels.
    const OVERLAY_WIDTH: f32 = 10.0;
    /// The thickness of a thin bar, as a fraction of the stated width.
    const THIN: f32 = 8.0 / 15.0;
    /// How long overlay bars stay shown when the application states nothing.
    const HIDE_AFTER: Duration = Duration::from_millis(1000);

    /// Classic bars, each in a gutter that layout reserves.
    ///
    /// The default thickness is 15 device pixels at every scale, and 8 for `scrollbar-width: thin`.
    pub const fn classic() -> Self {
        Self {
            mode: ScrollbarMode::Classic,
            width: None,
            thin_width: None,
            hide_after: Self::HIDE_AFTER,
        }
    }

    /// Overlay bars, drawn over the content and hidden while nothing scrolls.
    ///
    /// The default thickness is 10 CSS pixels.
    pub const fn overlay() -> Self {
        Self {
            mode: ScrollbarMode::Overlay,
            width: None,
            thin_width: None,
            hide_after: Self::HIDE_AFTER,
        }
    }

    /// Sets the bar thickness for `scrollbar-width: auto`, in CSS pixels.
    ///
    /// A classic bar's gutter has the same width.
    #[must_use]
    pub const fn width(mut self, width: f32) -> Self {
        self.width = Some(width.max(0.0));
        self
    }

    /// Sets the bar thickness for `scrollbar-width: thin`, in CSS pixels.
    ///
    /// When it is not set, a thin bar is 8/15 of the width. Both widths are rounded to whole device
    /// pixels.
    #[must_use]
    pub const fn thin_width(mut self, width: f32) -> Self {
        self.thin_width = Some(width.max(0.0));
        self
    }

    /// Sets how long overlay bars stay shown after the last scroll, or after the pointer leaves a
    /// bar. Classic bars ignore it.
    #[must_use]
    pub const fn hide_after(mut self, after: Duration) -> Self {
        self.hide_after = after;
        self
    }

    /// Where the bars are.
    pub const fn mode(&self) -> ScrollbarMode {
        self.mode
    }

    /// The thickness stated with [`Scrollbars::width`], if one was stated.
    pub const fn width_css(&self) -> Option<f32> {
        self.width
    }

    /// The thickness stated with [`Scrollbars::thin_width`], if one was stated.
    pub const fn thin_width_css(&self) -> Option<f32> {
        self.thin_width
    }

    /// How long overlay bars stay shown.
    pub const fn hide_delay(&self) -> Duration {
        self.hide_after
    }

    /// Whether the bars are drawn over the content.
    pub const fn is_overlay(&self) -> bool {
        matches!(self.mode, ScrollbarMode::Overlay)
    }

    /// The bar thickness for `scrollbar-width: auto`, in whole device pixels at `scale`.
    pub(crate) fn device_width(&self, scale: f32) -> f32 {
        self.unrounded_width(scale).round()
    }

    /// The bar thickness for `scrollbar-width: auto`, in device pixels at `scale`.
    fn unrounded_width(&self, scale: f32) -> f32 {
        match (self.width, self.mode) {
            (Some(width), _) => width * scale,
            (None, ScrollbarMode::Classic) => Self::CLASSIC_WIDTH,
            (None, ScrollbarMode::Overlay) => Self::OVERLAY_WIDTH * scale,
        }
    }

    /// The bar thickness for `scrollbar-width: thin`, in whole device pixels at `scale`.
    pub(crate) fn device_thin_width(&self, scale: f32) -> f32 {
        let thin = match (self.thin_width, self.width, self.mode) {
            (Some(thin), _, _) => thin * scale,
            (None, None, ScrollbarMode::Classic) => Self::CLASSIC_THIN_WIDTH,
            (None, _, _) => self.unrounded_width(scale) * Self::THIN,
        };
        thin.round()
    }
}

#[cfg(test)]
mod tests {
    use super::Scrollbars;

    #[test]
    fn the_classic_defaults_are_device_pixels_and_a_stated_width_scales() {
        let classic = Scrollbars::classic();
        assert_eq!(classic.device_width(2.0), 15.0);
        assert_eq!(classic.device_thin_width(2.0), 8.0);
        let stated = Scrollbars::classic().width(15.0);
        assert_eq!(stated.device_width(2.0), 30.0);
        assert_eq!(stated.device_thin_width(2.0), 16.0);
        let thin = Scrollbars::overlay().thin_width(4.0);
        assert_eq!(thin.device_width(2.0), 20.0);
        assert_eq!(thin.device_thin_width(2.0), 8.0);
    }
}
