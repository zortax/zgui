//! What each part of an interface is coloured with.
//!
//! These are the tokens a component names. A component asks for *the colour of the control that
//! carries the main action* and gets it; it never learns which colour that is, nor whether the
//! interface is light or dark.
//!
//! # Why these are colours and not ramp steps
//!
//! The [ramps](crate::ScaleTokens) still exist and still mean what they meant, but the semantic
//! tokens no longer resolve through them. They hold measured values instead, because the palette
//! this library is cut to does not form an even twelve-step ramp — its solid primary fill is
//! near-black in light and near-white in dark, its muted surface and its accent surface are the
//! same colour, and its two borders match no ramp step. Derived values would land *near* those
//! colours, and a colour that is nearly right is the one thing a design system cannot ship.
//!
//! # What an application overrides to re-tint an interface
//!
//! **The semantic tokens themselves.** Before, one declaration of `--zui-scale-accent-9` re-tinted
//! everything; now the same job is a handful of declarations naming what each one is *for*:
//!
//! ```
//! use zgui::css;
//!
//! const BRAND: &str = css!(
//!     ":root {
//!         --zui-color-primary: oklch(0.55 0.22 264);
//!         --zui-color-primary-foreground: oklch(0.985 0 0);
//!         --zui-color-accent: oklch(0.95 0.03 264);
//!         --zui-color-accent-foreground: oklch(0.4 0.16 264);
//!         --zui-color-ring: oklch(0.55 0.22 264);
//!     }"
//! );
//! assert!(BRAND.contains("--zui-color-primary"));
//! ```
//!
//! Those five are the whole tint: `primary` and its foreground are every solid call to action,
//! `accent` and its foreground are every hovered row and highlighted menu item, and `ring` is the
//! focus ring around all of it. A dark scheme overrides the same five inside
//! `@media (prefers-color-scheme: dark)`, or under whatever selector
//! [`ColorScheme`](crate::ColorScheme) put the dark set behind.
//!
//! # The tones, which the tint leaves alone
//!
//! `destructive`, `success`, `warning` and `info` say what happened: something was destroyed,
//! something came out right, something wants a look, something is being reported. Each carries a
//! foreground for the text that sits on it. They stay out of the handful above because an
//! interface whose warnings took the brand's colour would be announcing the brand where it meant
//! to announce the warning, and because red, green and amber are read before any word beside them
//! is.
//!
//! Colours are written in `oklch()`, which is perceptually uniform: holding the first number and
//! moving the last two re-tints without changing how light anything looks.

use crate::token::group::group;

group! {
    /// The colour each part of an interface takes.
    ColorTokens, prefix = "color", {
        /// Behind everything.
        background => "background", light = "oklch(1 0 0)", dark = "oklch(0.145 0 0)";
        /// Ordinary text.
        foreground => "foreground", light = "oklch(0.145 0 0)", dark = "oklch(0.985 0 0)";
        /// A card's surface.
        card => "card", light = "oklch(1 0 0)", dark = "oklch(0.205 0 0)";
        /// Text on a card.
        card_foreground => "card-foreground", light = "oklch(0.145 0 0)",
            dark = "oklch(0.985 0 0)";
        /// A popover, menu or tooltip surface.
        popover => "popover", light = "oklch(1 0 0)", dark = "oklch(0.205 0 0)";
        /// Text on a popover.
        popover_foreground => "popover-foreground", light = "oklch(0.145 0 0)",
            dark = "oklch(0.985 0 0)";
        /// A tooltip's surface.
        ///
        /// The page's text colour by default, so a tooltip inverts the page.
        tooltip => "tooltip", light = "var(--zui-color-foreground)",
            dark = "var(--zui-color-foreground)";
        /// Text on a tooltip.
        tooltip_foreground => "tooltip-foreground", light = "var(--zui-color-background)",
            dark = "var(--zui-color-background)";
        /// The edge of a tooltip and its arrow.
        ///
        /// The tooltip's own fill by default, so the edge does not show.
        tooltip_border => "tooltip-border", light = "var(--zui-color-tooltip)",
            dark = "var(--zui-color-tooltip)";
        /// The solid fill of the control that carries the main action.
        primary => "primary", light = "oklch(0.205 0 0)", dark = "oklch(0.922 0 0)";
        /// Text on that fill.
        primary_foreground => "primary-foreground", light = "oklch(0.985 0 0)",
            dark = "oklch(0.205 0 0)";
        /// The fill of a control beside the main one.
        secondary => "secondary", light = "oklch(0.97 0 0)", dark = "oklch(0.269 0 0)";
        /// Text on a secondary fill.
        secondary_foreground => "secondary-foreground", light = "oklch(0.205 0 0)",
            dark = "oklch(0.985 0 0)";
        /// A surface that recedes.
        muted => "muted", light = "oklch(0.97 0 0)", dark = "oklch(0.269 0 0)";
        /// Text that recedes: a hint, a timestamp, a placeholder.
        muted_foreground => "muted-foreground", light = "oklch(0.556 0 0)",
            dark = "oklch(0.708 0 0)";
        /// What a highlighted row or a hovered menu item is filled with.
        accent => "accent", light = "oklch(0.97 0 0)", dark = "oklch(0.269 0 0)";
        /// Text on that highlight.
        accent_foreground => "accent-foreground", light = "oklch(0.205 0 0)",
            dark = "oklch(0.985 0 0)";
        /// The fill, text and border of anything that destroys something.
        destructive => "destructive", light = "oklch(0.577 0.245 27.325)",
            dark = "oklch(0.704 0.191 22.216)";
        /// Text on a destructive fill.
        destructive_foreground => "destructive-foreground", light = "oklch(0.985 0.005 17)",
            dark = "oklch(0.258 0.092 26.042)";
        /// Text and icons of something that has gone wrong, on an ordinary background.
        ///
        /// The same colour as the destructive fill, named apart because the two are used in
        /// different places and an application may want the message redder than the button.
        danger => "danger", light = "var(--zui-color-destructive)",
            dark = "var(--zui-color-destructive)";

        /// The fill, text and border of something that came out right.
        success => "success", light = "oklch(0.627 0.194 149.214)",
            dark = "oklch(0.723 0.219 149.579)";
        /// Text on a success fill.
        success_foreground => "success-foreground", light = "oklch(0.982 0.018 155.826)",
            dark = "oklch(0.266 0.065 152.934)";
        /// The fill, text and border of something that is about to go wrong.
        warning => "warning", light = "oklch(0.769 0.188 70.08)",
            dark = "oklch(0.828 0.189 84.429)";
        /// Text on a warning fill.
        ///
        /// Dark in both schemes. Amber is light enough either way that pale text on it is the one
        /// pairing here a reader would have to work at.
        warning_foreground => "warning-foreground", light = "oklch(0.279 0.077 45.635)",
            dark = "oklch(0.279 0.077 45.635)";
        /// The fill, text and border of something the reader is only being told.
        info => "info", light = "oklch(0.546 0.245 262.881)",
            dark = "oklch(0.707 0.165 254.624)";
        /// Text on an info fill.
        info_foreground => "info-foreground", light = "oklch(0.97 0.014 254.604)",
            dark = "oklch(0.282 0.091 267.935)";

        /// An ordinary border.
        border => "border", light = "oklch(0.922 0 0)", dark = "oklch(1 0 0 / 10%)";
        /// The border of something the user types into.
        input => "input", light = "oklch(0.922 0 0)", dark = "oklch(1 0 0 / 15%)";
        /// The ring drawn around whatever the keyboard is on.
        ring => "ring", light = "oklch(0.708 0 0)", dark = "oklch(0.556 0 0)";
        /// What dims the interface behind a modal surface.
        scrim => "scrim", light = "oklch(0 0 0 / 50%)", dark = "oklch(0 0 0 / 50%)";

        /// The first series of a chart.
        chart_1 => "chart-1", light = "oklch(0.87 0 0)", dark = "oklch(0.87 0 0)";
        /// The second series.
        chart_2 => "chart-2", light = "oklch(0.556 0 0)", dark = "oklch(0.556 0 0)";
        /// The third series.
        chart_3 => "chart-3", light = "oklch(0.439 0 0)", dark = "oklch(0.439 0 0)";
        /// The fourth series.
        chart_4 => "chart-4", light = "oklch(0.371 0 0)", dark = "oklch(0.371 0 0)";
        /// The fifth series.
        chart_5 => "chart-5", light = "oklch(0.269 0 0)", dark = "oklch(0.269 0 0)";

        /// The sidebar's own surface, which sits beside the page rather than on it.
        sidebar => "sidebar", light = "oklch(0.985 0 0)", dark = "oklch(0.205 0 0)";
        /// Text in the sidebar.
        sidebar_foreground => "sidebar-foreground", light = "oklch(0.145 0 0)",
            dark = "oklch(0.985 0 0)";
        /// The fill of the sidebar's current item.
        sidebar_primary => "sidebar-primary", light = "oklch(0.205 0 0)",
            dark = "oklch(0.488 0.243 264.376)";
        /// Text on that fill.
        sidebar_primary_foreground => "sidebar-primary-foreground", light = "oklch(0.985 0 0)",
            dark = "oklch(0.985 0 0)";
        /// What a hovered sidebar item is filled with.
        sidebar_accent => "sidebar-accent", light = "oklch(0.97 0 0)", dark = "oklch(0.269 0 0)";
        /// Text on that highlight.
        sidebar_accent_foreground => "sidebar-accent-foreground", light = "oklch(0.205 0 0)",
            dark = "oklch(0.985 0 0)";
        /// A border inside the sidebar.
        sidebar_border => "sidebar-border", light = "oklch(0.922 0 0)",
            dark = "oklch(1 0 0 / 10%)";
        /// The focus ring inside the sidebar.
        sidebar_ring => "sidebar-ring", light = "oklch(0.708 0 0)", dark = "oklch(0.556 0 0)";
    }
}

#[cfg(test)]
mod tests {
    use super::ColorTokens;

    #[test]
    fn the_two_schemes_are_two_sets_of_colours_rather_than_one_set_over_two_ramps() {
        // The property this test protects, stated as the thing that changed: a semantic token now
        // holds a colour, so the dark scheme is a second colour and not the same `var()` over a
        // flipped ramp. Anything still written as a `var()` is deliberate indirection: the danger
        // alias and the tooltip, which inverts the page by default.
        let light = ColorTokens::light();
        let indirect: Vec<&'static str> = light
            .pairs()
            .iter()
            .filter(|(_, value)| value.starts_with("var("))
            .map(|(name, _)| *name)
            .collect();
        assert_eq!(
            indirect,
            [
                "--zui-color-tooltip",
                "--zui-color-tooltip-foreground",
                "--zui-color-tooltip-border",
                "--zui-color-danger",
            ]
        );
    }

    #[test]
    fn every_colour_is_written_in_the_perceptual_space_the_palette_was_measured_in() {
        // A converted colour is a colour that is nearly right, and nearly right is what this
        // library is trying not to be. Anything not in `oklch()` is either the one alias above or
        // a conversion that crept in.
        for (name, value) in ColorTokens::light().pairs() {
            assert!(
                value.starts_with("oklch(") || value.starts_with("var("),
                "{name} is {value}, which is not the space the palette was measured in"
            );
        }
    }

    #[test]
    fn every_tone_comes_with_the_text_that_goes_on_it() {
        // A tone is a fill as often as it is a mark, and a fill with no foreground beside it is a
        // component author guessing which of the page's text colours survives on green.
        for tone in ["destructive", "success", "warning", "info"] {
            for property in [
                format!("--zui-color-{tone}"),
                format!("--zui-color-{tone}-foreground"),
            ] {
                assert!(
                    ColorTokens::PROPERTIES.contains(&property.as_str()),
                    "{property} is missing"
                );
            }
        }
    }

    #[test]
    fn no_two_tones_arrive_at_the_same_colour_in_either_scheme() {
        // What a tone is for: the mark says what happened before the words beside it are read. Two
        // tones that resolve to one value are two messages nobody can tell apart, which is what a
        // success drawn in a chart's grey was.
        for tokens in [ColorTokens::light(), ColorTokens::dark()] {
            let tones = [
                ("destructive", &tokens.destructive),
                ("success", &tokens.success),
                ("warning", &tokens.warning),
                ("info", &tokens.info),
            ];
            for (index, (name, value)) in tones.iter().enumerate() {
                for (other, colour) in &tones[index + 1..] {
                    assert_ne!(value, colour, "{name} and {other} are the same colour");
                }
            }
        }
    }

    #[test]
    fn the_sidebar_carries_a_whole_palette_of_its_own() {
        // It sits beside the page rather than on it, so it needs its own surface, text, highlight,
        // border and ring — not a tint of the page's.
        let sidebar = ColorTokens::PROPERTIES
            .iter()
            .filter(|name| name.contains("sidebar"))
            .count();
        assert_eq!(sidebar, 8);
    }

    #[test]
    fn a_chart_series_keeps_its_colour_when_the_scheme_flips() {
        // A series is identified by its colour across a legend, a tooltip and a printout. One that
        // changed with the desktop's setting would not identify anything.
        let light = ColorTokens::light();
        let dark = ColorTokens::dark();
        assert_eq!(light.chart_1, dark.chart_1);
        assert_eq!(light.chart_5, dark.chart_5);
    }

    /// Relative luminance (WCAG 2.1) of an opaque `oklch(L C H)` token string.
    fn oklch_relative_luminance(spec: &str) -> f64 {
        let inner = spec
            .strip_prefix("oklch(")
            .and_then(|s| s.strip_suffix(')'))
            .unwrap_or_else(|| panic!("expected opaque oklch(...), got `{spec}`"));
        let mut parts = inner.split_whitespace();
        let l: f64 = parts.next().expect("L").parse().expect("L float");
        let c: f64 = parts.next().expect("C").parse().expect("C float");
        let h_deg: f64 = parts.next().expect("H").parse().expect("H float");
        assert!(parts.next().is_none(), "unexpected alpha/extra in `{spec}`");

        let h = h_deg.to_radians();
        let a = c * h.cos();
        let b = c * h.sin();
        let l_ = l + 0.396_337_777_4 * a + 0.215_803_757_3 * b;
        let m_ = l - 0.105_561_345_8 * a - 0.063_854_172_8 * b;
        let s_ = l - 0.089_484_177_5 * a - 1.291_485_548_0 * b;
        let (lc, mc, sc) = (l_.powi(3), m_.powi(3), s_.powi(3));

        let r =
            (4.076_741_662_1 * lc - 3.307_711_591_3 * mc + 0.230_969_929_2 * sc).clamp(0.0, 1.0);
        let g =
            (-1.268_438_004_6 * lc + 2.609_757_401_1 * mc - 0.341_319_396_5 * sc).clamp(0.0, 1.0);
        let bl =
            (-0.004_196_086_3 * lc - 0.703_418_614_7 * mc + 1.707_614_701_0 * sc).clamp(0.0, 1.0);
        0.2126 * r + 0.7152 * g + 0.0722 * bl
    }

    fn contrast_ratio(bg: &str, fg: &str) -> f64 {
        let l1 = oklch_relative_luminance(bg);
        let l2 = oklch_relative_luminance(fg);
        let (hi, lo) = if l1 >= l2 { (l1, l2) } else { (l2, l1) };
        (hi + 0.05) / (lo + 0.05)
    }

    #[test]
    fn destructive_foreground_meets_wcag_aa_contrast_on_destructive_in_both_schemes() {
        for (scheme, tokens) in [
            ("light", ColorTokens::light()),
            ("dark", ColorTokens::dark()),
        ] {
            let ratio = contrast_ratio(&tokens.destructive, &tokens.destructive_foreground);
            assert!(
                ratio >= 4.5,
                "{scheme} destructive/destructive-foreground contrast is {ratio:.2}:1 (< 4.5:1): \
                 bg={}, fg={}",
                tokens.destructive,
                tokens.destructive_foreground
            );
        }
    }
}
