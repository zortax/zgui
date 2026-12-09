//! `overflow-anchor`, which the engine does not parse.
//!
//! The property is defined in the engine's sources for another target only, so the engine's parser
//! does not know the name. The framework renames the declaration to a custom property before the
//! engine parses a sheet or an inline style (see `zgui_css::values::renamed`), and layout reads
//! that. The row below states the engine's answer, which is still absent.

use crate::parity::support::{AbsentReason, Support};

crate::register_properties! {
    overflow_anchor => Support::Absent(AbsentReason::GeckoOnly),
}

#[cfg(test)]
mod tests {
    use super::REGISTERED;

    #[test]
    fn the_row_is_the_one_property_that_turns_anchoring_off() {
        let names: Vec<String> = REGISTERED.iter().map(|row| row.css_name()).collect();
        assert_eq!(names, ["overflow-anchor"]);
    }
}
