//! One window: what is drawn into it, what it looks like, and who is listening to it.

pub(crate) mod a11y;
mod attributes;
mod chrome;
mod exposure;
mod handles;

pub(crate) use crate::surface::attributes::owned_by;
pub(crate) use crate::surface::attributes::window as window_attributes;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use accesskit::TreeUpdate;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use winit::dpi::{LogicalPosition, LogicalSize};
use winit::window::Window;
use zgui_geom::{Css, CssPx, Device, DevicePx, Point, Size};
use zgui_platform::{
    ColorScheme, CursorStyle, Decorations, FullscreenMode, GpuSurface, ResizeEdge, Surface,
    SurfaceId, TextInput, TitleButtons, Unsupported, WindowIcon, WindowLevel,
};

use crate::surface::exposure::Exposure;
use crate::waker::ProxyWaker;

/// A window, seen as something to draw into and interact with.
///
/// It is shared and thread-safe because the one operation that has to work from anywhere is asking
/// for a frame: work finishing on a worker thread is one of the four things that can want one, and
/// making it hop to the main thread first would put a scheduling delay in front of every frame the
/// application ever draws.
///
/// That is also why the accessibility adapter is not in here. It cannot leave the thread that made
/// it, so it stays on that thread and this names it by the surface's own number.
///
/// # Two spaces, and they are not interchangeable
///
/// [`Surface::size`] answers in physical pixels because that is what a swap chain is allocated in,
/// and a rounding error there is a visibly stretched frame. Everything a *caller* asks for is in
/// CSS pixels because that is the space a stylesheet is written in. The bridge is this window's own
/// scale — never the monitor's, which can differ, and which is the difference that only shows up on
/// the mixed-density arrangements nobody has to hand.
pub struct WinitSurface {
    /// Which surface this is, in the contract's numbering.
    id: SurfaceId,
    /// The window itself.
    window: Arc<Window>,
    /// Where the window buttons sit, when the application placed them.
    title_buttons: Option<TitleButtons>,
    /// How a frame request reaches the loop when the platform does not deliver it.
    waker: Arc<ProxyWaker>,
    /// Whether the window was shown at least once.
    shown: AtomicBool,
    /// Which redraws must draw the whole window, on X11 only.
    exposure: Option<Exposure>,
}

impl WinitSurface {
    /// A surface over `window`, numbered `id`, with nothing listening to it yet.
    pub(crate) fn new(
        id: SurfaceId,
        window: Arc<Window>,
        title_buttons: Option<TitleButtons>,
        waker: Arc<ProxyWaker>,
    ) -> Self {
        let x11 = matches!(
            window.window_handle().map(|handle| handle.as_raw()),
            Ok(RawWindowHandle::Xlib(_) | RawWindowHandle::Xcb(_))
        );
        Self {
            id,
            window,
            title_buttons,
            waker,
            shown: AtomicBool::new(false),
            exposure: x11.then(Exposure::default),
        }
    }

    /// Records that the window became visible, wholly or in part.
    pub(crate) fn uncovered(&self) {
        if let Some(exposure) = &self.exposure {
            exposure.uncovered();
        }
    }

    /// Whether the redraw that arrived now must draw the whole window.
    ///
    /// Only X11 discards a window's pixels. Every other platform answers false.
    pub(crate) fn exposed(&self) -> bool {
        self.exposure.as_ref().is_some_and(Exposure::take)
    }

    /// Puts the window buttons where the application placed them.
    ///
    /// The desktop lays its title bar out again after a resize, a change of focus and a change of
    /// full screen, so the loop calls this after each.
    pub(crate) fn place_title_buttons(&self) {
        #[cfg(target_os = "macos")]
        if let Some(buttons) = self.title_buttons {
            crate::macos::place_title_buttons(&self.window, buttons);
        }
        // The other desktops draw their buttons in a frame of their own.
        #[cfg(not(target_os = "macos"))]
        let _ = self.title_buttons;
    }

    /// The window underneath, for the parts of the loop that have to name it.
    pub(crate) fn window(&self) -> &Arc<Window> {
        &self.window
    }

    /// The scale this window is presented at, never zero.
    ///
    /// A compositor is allowed to answer with nonsense while a window is being mapped, and every
    /// conversion out of physical pixels divides by this. One is the only answer that leaves the
    /// numbers finite.
    pub(crate) fn scale(&self) -> f64 {
        let scale = self.window.scale_factor();
        if scale > 0.0 { scale } else { 1.0 }
    }
}

impl core::fmt::Debug for WinitSurface {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter
            .debug_struct("WinitSurface")
            .field("id", &self.id)
            .field("a11y", &a11y::is_attached(self.id))
            .finish_non_exhaustive()
    }
}

impl Surface for WinitSurface {
    fn id(&self) -> SurfaceId {
        self.id
    }

    fn size(&self) -> Size<DevicePx, Device> {
        let size = self.window.inner_size();
        Size::new(DevicePx(size.width as f32), DevicePx(size.height as f32))
    }

    fn scale_factor(&self) -> f64 {
        self.scale()
    }

    fn subpixel_layout(&self) -> zgui_platform::SubpixelLayout {
        crate::subpixel::layout()
    }

    fn refresh_rate_millihertz(&self) -> Option<u32> {
        self.window
            .current_monitor()
            .and_then(|monitor| monitor.refresh_rate_millihertz())
            .filter(|rate| *rate > 0)
    }

    fn request_size(&self, size: Size<CssPx, Css>) -> Option<Size<DevicePx, Device>> {
        self.window
            .request_inner_size(LogicalSize::new(size.width.0, size.height.0))
            .map(|taken| Size::new(DevicePx(taken.width as f32), DevicePx(taken.height as f32)))
    }

    fn set_min_size(&self, size: Option<Size<CssPx, Css>>) {
        self.window
            .set_min_inner_size(size.map(|size| LogicalSize::new(size.width.0, size.height.0)));
    }

    fn set_max_size(&self, size: Option<Size<CssPx, Css>>) {
        self.window
            .set_max_inner_size(size.map(|size| LogicalSize::new(size.width.0, size.height.0)));
    }

    fn request_redraw(&self) {
        if let Some(exposure) = &self.exposure {
            exposure.requested();
        }
        // Windows paints only visible windows, and a surface stays hidden until its first frame
        // presents. Until the window is shown, the loop delivers the request itself. A window that
        // is hidden later waits for the paint that shows it again.
        if cfg!(windows) && !self.shown.load(Ordering::Relaxed) {
            self.waker.redraw(self.window.id());
        } else {
            self.window.request_redraw();
        }
    }

    fn pre_present_notify(&self) {
        self.window.pre_present_notify();
    }

    fn set_title(&self, title: &str) {
        self.window.set_title(title);
    }

    fn set_visible(&self, visible: bool) {
        if visible {
            self.shown.store(true, Ordering::Relaxed);
        }
        self.window.set_visible(visible);
    }

    fn set_decorations(&self, decorations: Decorations) {
        self.window.set_decorations(chrome::decorated(decorations));
    }

    fn set_resizable(&self, resizable: bool) {
        self.window.set_resizable(resizable);
    }

    fn set_maximized(&self, maximized: bool) {
        self.window.set_maximized(maximized);
    }

    fn set_minimized(&self, minimized: bool) {
        self.window.set_minimized(minimized);
    }

    fn set_fullscreen(&self, mode: Option<FullscreenMode>) {
        self.window
            .set_fullscreen(mode.map(|mode| chrome::fullscreen(&self.window, mode)));
    }

    fn set_position(&self, position: Point<CssPx, Css>) {
        // Winit answers a compositor that places windows itself by doing nothing here, which is the
        // no-op this contract asks for; nothing extra is needed to make it silent.
        self.window
            .set_outer_position(LogicalPosition::new(position.x.0, position.y.0));
    }

    fn position(&self) -> Option<Point<CssPx, Css>> {
        let scale = self.window.scale_factor();
        self.window.outer_position().ok().map(|position| {
            let position: LogicalPosition<f64> = position.to_logical(scale);
            Point::new(CssPx(position.x as f32), CssPx(position.y as f32))
        })
    }

    fn is_maximized(&self) -> bool {
        self.window.is_maximized()
    }

    fn is_minimized(&self) -> Option<bool> {
        self.window.is_minimized()
    }

    fn fullscreen(&self) -> Option<FullscreenMode> {
        self.window.fullscreen().map(|mode| match mode {
            winit::window::Fullscreen::Exclusive(_) => FullscreenMode::Exclusive,
            winit::window::Fullscreen::Borderless(_) => FullscreenMode::Borderless,
        })
    }

    fn set_window_level(&self, level: WindowLevel) {
        self.window.set_window_level(chrome::level(level));
    }

    fn set_icon(&self, icon: Option<&WindowIcon>) {
        self.window.set_window_icon(icon.and_then(chrome::icon));
    }

    fn set_theme(&self, theme: Option<ColorScheme>) {
        self.window.set_theme(theme.map(crate::theme::theme));
    }

    fn focus(&self) {
        self.window.focus_window();
    }

    fn request_attention(&self, urgent: bool) {
        // Critical rather than informational, because the only caller is an application saying
        // something needs the user now; a desktop that draws only one kind of attention draws that.
        self.window
            .request_user_attention(urgent.then_some(winit::window::UserAttentionType::Critical));
    }

    #[cfg(target_os = "macos")]
    fn title_bar_double_click(&self) {
        crate::macos::title_bar_double_click(&self.window);
    }

    fn begin_move_drag(&self) -> Result<(), Unsupported> {
        self.window.drag_window().map_err(|_| Unsupported)
    }

    fn begin_resize_drag(&self, edge: ResizeEdge) -> Result<(), Unsupported> {
        self.window
            .drag_resize_window(chrome::resize(edge))
            .map_err(|_| Unsupported)
    }

    fn set_cursor(&self, cursor: CursorStyle) {
        match chrome::cursor(cursor) {
            Some(icon) => {
                self.window.set_cursor(icon);
                self.window.set_cursor_visible(true);
            }
            None => self.window.set_cursor_visible(false),
        }
    }

    fn set_pointer_passthrough(&self, passthrough: bool) -> Result<(), Unsupported> {
        self.window
            .set_cursor_hittest(!passthrough)
            .map_err(|_| Unsupported)
    }

    fn set_text_input(&self, state: Option<TextInput>) {
        // The order matters in one direction only: an input method told where the caret is while
        // it believes the field is closed places its candidate window over the text being composed.
        // Setting the area first and the flag second is the order that cannot produce that.
        if let Some(state) = state {
            self.window.set_ime_cursor_area(
                winit::dpi::LogicalPosition::new(state.caret_origin.x.0, state.caret_origin.y.0),
                LogicalSize::new(state.caret_size.width.0, state.caret_size.height.0),
            );
            self.window
                .set_ime_purpose(crate::input::ime::purpose(state.purpose));
        }
        self.window.set_ime_allowed(state.is_some());
    }

    fn reset_dead_keys(&self) {
        self.window.reset_dead_keys();
    }

    /// Publishes through the adapter this window's loop holds for it.
    ///
    /// Nothing is published, and nothing is built, from any other thread: the adapters belong to
    /// the thread the loop runs on, and a caller elsewhere finds none. That is the same answer a
    /// machine with no assistive technology gives, and the frame's publishing phase — the only
    /// caller — runs on the loop's thread anyway.
    fn push_a11y_update(&self, build: &mut dyn FnMut() -> TreeUpdate) {
        a11y::publish(self.id, build);
    }

    fn gpu(&self) -> Option<&dyn GpuSurface> {
        Some(self)
    }

    fn gpu_shared(self: Arc<Self>) -> Option<Arc<dyn GpuSurface>> {
        Some(self)
    }
}
