//! What a window is asked for before it exists.

use zgui_geom::{CssPx, Point, Size};
use zgui_platform::{
    ColorScheme, ComposeAhead, Decorations, FullscreenMode, SurfaceAttributes, TitleButtons,
    WindowIcon, WindowLevel,
};
use zgui_vocab::SharedString;

use crate::commands::CloseResponse;
use crate::window::WindowContent;
use crate::windows::handle::{WindowHandle, WindowId};
use crate::windows::layer::LayerOptions;
use crate::windows::popup::PopupOptions;

/// Everything a window can be asked for.
///
/// Asking for something a desktop cannot do is not an error and needs no branch in the application:
/// the request is simply not carried out. A window that asked to open at a point on a compositor
/// that places windows itself opens where the compositor put it.
#[derive(Default)]
pub struct WindowOptions {
    /// What the surface should be.
    pub(crate) attributes: SurfaceAttributes,
    /// What the window should hold.
    pub(crate) runtime: WindowContent,
    /// What to ask before a close the user asked for is carried out.
    pub(crate) on_close_request: Option<Box<dyn FnMut() -> CloseResponse>>,
    /// Whether the window stays hidden until the application shows it.
    pub(crate) hidden: bool,
    /// The window a pop-up is placed against.
    pub(crate) popup_parent: Option<WindowId>,
    /// The window an ordinary window belongs to.
    pub(crate) parent: Option<WindowId>,
}

impl WindowOptions {
    /// A resizable, decorated window with the given title.
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            attributes: SurfaceAttributes::new(title),
            runtime: WindowContent::default(),
            on_close_request: None,
            hidden: false,
            popup_parent: None,
            parent: None,
        }
    }

    /// A shell window, such as a bar, a dock or a pop-over, placed as `layer` says.
    ///
    /// Undecorated and not resizable, because the desktop draws no frame around a part of the
    /// shell. A desktop that has no shell windows refuses to open it; ask
    /// [`PlatformCapabilities::layer_surfaces`](zgui_platform::PlatformCapabilities::layer_surfaces)
    /// first.
    pub fn layer(layer: LayerOptions) -> Self {
        let mut options = Self::new("");
        layer.apply_to(&mut options.attributes);
        options
    }

    /// A pop-up, such as a menu, placed against `parent` as `popup` says.
    ///
    /// The parent is an ordinary window, another pop-up or a shell window, and it must be open
    /// when the pop-up opens. The pop-up closes with
    /// [`CloseReason::Dismissed`](zgui_platform::CloseReason::Dismissed) when the desktop dismisses
    /// it and when its parent closes. A desktop that has no pop-up surfaces refuses to open it;
    /// ask
    /// [`PlatformCapabilities::native_popup_surfaces`](zgui_platform::PlatformCapabilities::native_popup_surfaces)
    /// first.
    pub fn popup(parent: &WindowHandle, popup: PopupOptions) -> Self {
        let mut options = Self::new("");
        popup.apply_to(&mut options.attributes);
        options.popup_parent = Some(parent.id());
        options
    }

    /// Names the window. This is what a user reads, and it changes with the document.
    pub fn with_title(mut self, title: impl Into<SharedString>) -> Self {
        self.attributes.title = title.into();
        self
    }

    /// Names the application this window belongs to, such as a Wayland app id. A window without
    /// one takes the application's.
    pub fn with_application_id(mut self, id: impl Into<SharedString>) -> Self {
        self.attributes.application_id = Some(id.into());
        self
    }

    /// The size the content should start at, in CSS pixels.
    pub fn with_size(mut self, width: f32, height: f32) -> Self {
        self.attributes.size = Some(Size::new(CssPx(width), CssPx(height)));
        self
    }

    /// The smallest the user may make it, in CSS pixels.
    pub fn with_min_size(mut self, width: f32, height: f32) -> Self {
        self.attributes.min_size = Some(Size::new(CssPx(width), CssPx(height)));
        self
    }

    /// The largest the user may make it, in CSS pixels.
    pub fn with_max_size(mut self, width: f32, height: f32) -> Self {
        self.attributes.max_size = Some(Size::new(CssPx(width), CssPx(height)));
        self
    }

    /// Whether the window is shown once its first frame is drawn.
    ///
    /// A hidden window has its document built and drawn, and stays off the screen until
    /// [`WindowHandle::set_visible`](crate::windows::WindowHandle::set_visible) shows it. A
    /// pop-over is opened hidden and shown on demand, so showing it costs one frame.
    pub fn with_visible(mut self, visible: bool) -> Self {
        self.hidden = !visible;
        self
    }

    /// The window this one belongs to, such as the main window of a dialog or a tool window.
    ///
    /// The desktop keeps the window above `parent`, and a tiling desktop floats it. What happens to
    /// it when `parent` closes, hides or is minimised is the desktop's decision.
    ///
    /// The parent is read when the window opens, so a handle that is still pending can be a
    /// parent. A parent that has closed by then, or one that is not an ordinary window, gives the
    /// window no parent. A Wayland compositor is told when the window is shown, and ignores a
    /// parent that is hidden then.
    ///
    /// Wayland and Windows carry this out. Elsewhere it does nothing.
    pub fn with_parent(mut self, parent: &WindowHandle) -> Self {
        self.parent = Some(parent.id());
        self
    }

    /// Whether the window is a modal dialog of its parent.
    ///
    /// A hint to the desktop, which can then keep the user from using the parent until this window
    /// closes. The application still decides what input its parent takes. Read only with
    /// [`WindowOptions::with_parent`]. Where the desktop takes no such hint this does nothing:
    /// Wayland compositors that offer `xdg-dialog-v1` take it.
    pub fn with_modal(mut self, modal: bool) -> Self {
        self.attributes.modal = modal;
        self
    }

    /// Whether the user may resize it at all.
    pub fn with_resizable(mut self, resizable: bool) -> Self {
        self.attributes.resizable = resizable;
        self
    }

    /// What frame the desktop should draw.
    ///
    /// A window that drops the title bar draws its own, and owes the user the affordances the
    /// desktop would have given them: something to drag it by
    /// ([`WindowHandle::move_drag_handler`](crate::windows::WindowHandle::move_drag_handler)),
    /// edges to resize from, and a way to close it.
    pub fn with_decorations(mut self, decorations: Decorations) -> Self {
        self.attributes.decorations = decorations;
        self
    }

    /// Where the desktop's window buttons sit over a window with [`Decorations::NoTitleBar`].
    ///
    /// Only macOS draws its buttons over the content. Elsewhere this does nothing.
    pub fn with_title_buttons(mut self, buttons: TitleButtons) -> Self {
        self.attributes.title_buttons = Some(buttons);
        self
    }

    /// Whether the window may be partly transparent.
    ///
    /// What a window with rounded corners of its own needs, so the desktop shows through them.
    pub fn with_transparent(mut self, transparent: bool) -> Self {
        self.attributes.transparent = transparent;
        self
    }

    /// Where it should open, measured from the desktop's origin.
    ///
    /// Ignored where a desktop places windows itself, which is every Wayland compositor.
    pub fn with_position(mut self, x: f32, y: f32) -> Self {
        self.attributes.position = Some(Point::new(CssPx(x), CssPx(y)));
        self
    }

    /// Whether it should open maximised.
    pub fn with_maximized(mut self, maximized: bool) -> Self {
        self.attributes.maximized = maximized;
        self
    }

    /// Whether it should open full screen, and how.
    pub fn with_fullscreen(mut self, mode: Option<FullscreenMode>) -> Self {
        self.attributes.fullscreen = mode;
        self
    }

    /// Where it should sit in the desktop's stacking order.
    pub fn with_level(mut self, level: WindowLevel) -> Self {
        self.attributes.level = level;
        self
    }

    /// The picture the desktop should show for it.
    pub fn with_icon(mut self, icon: WindowIcon) -> Self {
        self.attributes.icon = Some(icon);
        self
    }

    /// A light or dark preference for this window alone.
    pub fn with_theme(mut self, theme: ColorScheme) -> Self {
        self.attributes.theme = Some(theme);
        self
    }

    /// Whether the window composes its next frame before the platform is ready to show it.
    ///
    /// [`ComposeAhead::Auto`] is the default. See [`ComposeAhead`] for the trade-off.
    pub fn with_compose_ahead(mut self, compose_ahead: ComposeAhead) -> Self {
        self.attributes.compose_ahead = compose_ahead;
        self
    }

    /// Adds a stylesheet of this window's own, cascaded after the application's.
    ///
    /// Each call adds one sheet. The sheets cascade in call order.
    pub fn with_stylesheet(mut self, css: impl Into<String>) -> Self {
        self.runtime.window_stylesheets.push(css.into());
        self
    }

    /// Asks `callback` before a close the user asked for is carried out.
    ///
    /// Answering [`CloseResponse::Veto`] keeps the window: what a document with unsaved work does
    /// while it asks. Whatever refuses owes the user another way out, because a window that always
    /// refuses cannot be closed at all.
    pub fn on_close_request(mut self, callback: impl FnMut() -> CloseResponse + 'static) -> Self {
        self.on_close_request = Some(Box::new(callback));
        self
    }

    /// The surface attributes this asks for, for a caller assembling them itself.
    pub fn attributes(&self) -> &SurfaceAttributes {
        &self.attributes
    }
}

impl core::fmt::Debug for WindowOptions {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter
            .debug_struct("WindowOptions")
            .field("attributes", &self.attributes)
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use super::{Decorations, WindowOptions};
    use zgui_geom::CssPx;

    #[test]
    fn the_builder_sets_only_what_it_names() {
        let options = WindowOptions::new("settings").with_size(480.0, 600.0);
        assert_eq!(options.attributes().title.as_str(), "settings");
        assert_eq!(
            options.attributes().size.map(|size| size.width),
            Some(CssPx(480.0))
        );
        assert!(options.attributes().resizable, "the default is resizable");
        assert_eq!(options.attributes().decorations, Decorations::Full);
        assert_eq!(options.attributes().position, None);
        assert_eq!(options.attributes().application_id, None);
        let named = WindowOptions::new("settings").with_application_id("app-settings");
        assert_eq!(
            named
                .attributes()
                .application_id
                .as_ref()
                .map(|id| id.as_str()),
            Some("app-settings")
        );
    }

    #[test]
    fn a_shell_window_carries_its_placement_and_its_size() {
        use crate::windows::LayerOptions;
        use zgui_platform::{Layer, SurfaceRole};

        let options =
            WindowOptions::layer(LayerOptions::overlay().with_size(300.0, 120.0)).with_title("osd");
        let SurfaceRole::Layer(placement) = &options.attributes().role else {
            panic!("a shell window is a layer surface");
        };
        assert_eq!(placement.layer, Layer::Overlay);
        assert_eq!(
            options.attributes().size.map(|size| size.height),
            Some(CssPx(120.0))
        );
        assert_eq!(options.attributes().decorations, Decorations::None);
        assert_eq!(options.attributes().title.as_str(), "osd");
    }

    #[test]
    fn a_window_belongs_to_no_other_and_is_not_modal_until_it_asks() {
        let options = WindowOptions::new("dialog");
        assert_eq!(options.parent, None);
        assert_eq!(options.attributes().parent, None);
        assert!(!options.attributes().modal);
        assert!(
            WindowOptions::new("dialog")
                .with_modal(true)
                .attributes()
                .modal
        );
    }

    #[test]
    fn a_window_that_draws_its_own_frame_says_so_in_one_place() {
        let options = WindowOptions::new("csd")
            .with_decorations(Decorations::None)
            .with_transparent(true);
        assert_eq!(options.attributes().decorations, Decorations::None);
        assert!(options.attributes().transparent);
    }

    #[test]
    fn a_window_may_keep_the_frame_and_drop_the_title_bar() {
        // The desktop keeps the corners, the shadow and the resize edges. The window draws the
        // strip across the top itself.
        let options = WindowOptions::new("player").with_decorations(Decorations::NoTitleBar);
        assert_eq!(options.attributes().decorations, Decorations::NoTitleBar);
        assert!(options.attributes().decorations.needs_own_title_bar());
    }
}
