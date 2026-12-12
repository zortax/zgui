//! Whether a touchpad gesture keeps moving after the fingers lift, and who moves it.

/// Who carries a touchpad gesture on after the fingers lift.
///
/// A flick on a touchpad ends with the content still moving. Some platforms send that movement as
/// a stream of momentum events after the lift; others send nothing after it. If neither the
/// platform nor the framework carries it, the content stops dead when the fingers lift.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Inertia {
    /// Nothing arrives after the lift, so the framework carries the content on.
    ///
    /// What libinput delivers, on Wayland and on X11.
    #[default]
    Framework,
    /// The platform sends the momentum after the lift as scroll events of its own.
    ///
    /// What macOS does. A second momentum on top of it would carry the content twice as far.
    Platform,
}

impl Inertia {
    /// Whether the framework is the one that carries a gesture on after the lift.
    pub const fn framework_coasts(self) -> bool {
        matches!(self, Self::Framework)
    }
}

#[cfg(test)]
mod tests {
    use super::Inertia;

    #[test]
    fn a_platform_that_sends_no_momentum_leaves_it_to_the_framework() {
        assert!(Inertia::Framework.framework_coasts());
        assert!(!Inertia::Platform.framework_coasts());
        assert_eq!(Inertia::default(), Inertia::Framework);
    }
}
