//! The head of a `for … in` or an `if` in a view, when it is written as a name.
//!
//! A head written as a closure is a closure by its tokens. A head written as a name or a call can
//! be a closure or a value, and only its type says which. [`reactive`] asks the type, so a closure
//! held in a variable is accepted and a value read once is refused with a message that says how to
//! fix it.

/// A value a view reads again whenever what it reads changes.
///
/// Implemented for every closure that takes nothing.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is read once, so a view built from it never changes",
    label = "a value where a view needs a closure",
    note = "write `move || …` around the expression, or pass a closure"
)]
pub trait Reactive<T> {
    /// Reads the value.
    fn read(&self) -> T;
}

impl<F, T> Reactive<T> for F
where
    F: Fn() -> T,
{
    fn read(&self) -> T {
        self()
    }
}

/// `head` as the closure a list or a condition reads.
///
/// `view!` writes this around a head that is a name or a call.
pub fn reactive<T>(head: impl Reactive<T>) -> impl Fn() -> T {
    move || head.read()
}
