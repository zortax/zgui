//! An element an application types into with an editing model of its own.

use core::fmt::{self, Debug};

use zgui_geom::{Device, DevicePx, Rect};

use crate::host::handle::HostHandle;
use crate::id::NodeId;

/// Keeps a node registered as a text entry for as long as it is held.
///
/// While the node has focus, the window enables text input, so an input method composes over it
/// and delivers its `ime_*` events to it. The caret rectangle set here is where the input method
/// places its candidate window. Dropping the guard removes the registration.
#[must_use = "dropping the guard removes the registration immediately"]
pub struct TextEntry {
    /// The host holding the registration.
    host: HostHandle,
    /// The node that is registered.
    node: NodeId,
}

impl TextEntry {
    /// Builds a guard over a registration that has already been made.
    ///
    /// Called by [`NodeRef::text_entry`](crate::NodeRef::text_entry); a component reaches for that
    /// rather than for this.
    pub fn new(host: HostHandle, node: NodeId) -> Self {
        Self { host, node }
    }

    /// Which node is registered.
    pub fn node(&self) -> NodeId {
        self.node
    }

    /// Sets where the caret is, in the window's device pixels.
    ///
    /// `None` places the candidate window at the node's own box.
    pub fn set_caret(&self, caret: Option<Rect<DevicePx, Device>>) {
        self.host.set_text_entry(self.node, caret);
    }
}

impl Debug for TextEntry {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("TextEntry")
            .field("node", &self.node)
            .finish_non_exhaustive()
    }
}

impl Drop for TextEntry {
    fn drop(&mut self) {
        self.host.remove_text_entry(self.node);
    }
}
