//! What a box's style says about its scrollbars, for layout.
//!
//! Two answers come from it. The gutter is the space layout reserves for a classic bar. The bar
//! thickness is how thick the bars are, in both modes. In classic mode the two are the same. In
//! overlay mode layout reserves no gutter, and the bars are drawn over the content.

use zgui_css::ComputedStyle;
use zgui_css::values::scrollbar::{ScrollbarGutter, ScrollbarWidth};
use zgui_css::values::size::OverflowValue;

use crate::style::DeviceStyle;

/// The scrollbar facts of one style, for one device.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BarStyle {
    /// How thick the bars are, in device pixels. Zero for `scrollbar-width: none`.
    pub thickness: f32,
    /// Whether the bars are drawn over the content, with no gutter.
    pub overlay: bool,
    /// Whether each axis can be scrolled by a person, horizontal then vertical: `overflow` is
    /// `auto` or `scroll` on it.
    pub scrolls: (bool, bool),
    /// What `scrollbar-gutter` asks for.
    pub gutter: ScrollbarGutter,
}

impl BarStyle {
    /// The facts of `style` on `device`.
    ///
    /// The scrollbar properties are read only on a box that clips its overflow, because only a
    /// scroll container has bars.
    pub fn of(style: &ComputedStyle, device: DeviceStyle) -> Self {
        let box_ = style.get_box();
        let clips =
            |value: OverflowValue| !matches!(value, OverflowValue::Visible | OverflowValue::Clip);
        if !clips(box_.overflow_x) && !clips(box_.overflow_y) {
            return Self {
                thickness: device.scrollbar_width,
                overlay: device.overlay_scrollbars,
                ..Self::default()
            };
        }
        let scrolls =
            |value: OverflowValue| matches!(value, OverflowValue::Auto | OverflowValue::Scroll);
        Self {
            thickness: match ScrollbarWidth::of(style) {
                ScrollbarWidth::Auto => device.scrollbar_width,
                ScrollbarWidth::Thin => device.scrollbar_thin_width,
                ScrollbarWidth::None => 0.0,
            },
            overlay: device.overlay_scrollbars,
            scrolls: (scrolls(box_.overflow_x), scrolls(box_.overflow_y)),
            gutter: ScrollbarGutter::of(style),
        }
    }

    /// The gutter layout reserves on a scrolling axis, in device pixels: zero for overlay bars.
    pub fn gutter_width(&self) -> f32 {
        if self.overlay { 0.0 } else { self.thickness }
    }
}
