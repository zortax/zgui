//! COLR v1 colour glyphs, painted from their paint graph.
//!
//! Run it with `cargo run -p zgui-examples --example colour_glyphs`.
//!
//! The example brings two fonts: Noto Color Emoji's COLR v1 build, subset to the emoji below, and
//! Google's COLR v1 conformance font. The installed emoji font shows beside the COLR v1 one for
//! comparison.

use std::sync::Arc;

use zgui::app::Fonts;
use zgui::prelude::*;

/// Noto Color Emoji's COLR v1 build, subset to [`EMOJI`].
const EMOJI_FONT: &[u8] = include_bytes!("fonts/NotoColorEmoji-COLRv1-Subset.ttf");

/// Google's COLR v1 conformance font, one glyph for each paint feature.
const TEST_FONT: &[u8] = include_bytes!("fonts/COLRv1-TestGlyphs.ttf");

/// The emoji the subset keeps.
const EMOJI: &str = "😀😂🥰😎🤩🥳🔥🌈🎉🚀🦊🌍❤️👍🏽🍕🎸🌅🌃🎛️💻";

/// Conformance glyphs, each with a short name for the feature it shows.
const CONFORMANCE: &[(char, &str)] = &[
    ('\u{F0100}', "linear repeat"),
    ('\u{F0504}', "radial repeat"),
    ('\u{F0D00}', "skewed gradient"),
    ('\u{F0202}', "sweep pad"),
    ('\u{F021C}', "sweep repeat"),
    ('\u{F0213}', "sweep reflect"),
    ('\u{F0245}', "sweep 270–440"),
    ('\u{F1300}', "sweep, equal angles"),
    ('\u{F130C}', "sweep, equal stops"),
    ('\u{F0A05}', "src-in"),
    ('\u{F0A17}', "multiply"),
    ('\u{F0A18}', "HSL hue"),
    ('\u{F0A19}', "HSL saturation"),
    ('\u{F0A1A}', "HSL colour"),
    ('\u{F0A1B}', "HSL luminosity"),
    ('\u{F0B01}', "stop alpha, linear"),
    ('\u{F0B05}', "stop alpha, sweep"),
    ('\u{F0600}', "rotate"),
    ('\u{F0C04}', "clip box"),
];

const SHEET: &str = r#"
    :root { background: white; color: #1b1d22; font-size: 14px; }
    .page { padding: 20px; gap: 14px; overflow: auto; }
    .heading { font-size: 18px; font-weight: 600; margin-top: 8px; }
    .note { color: #6b7080; }
    .colr { font-family: "Emoji COLRv1"; }
    .installed { font-family: "Noto Color Emoji", emoji; }
    .s16 { font-size: 16px; }
    .s32 { font-size: 32px; }
    .s64 { font-size: 64px; }
    .s128 { font-size: 128px; }
    .pair { gap: 24px; align-items: center; }
    .grid { display: grid; grid-template-columns: repeat(7, 150px); gap: 12px; }
    .cell { align-items: center; gap: 4px; padding: 8px; border: 1px solid #e3e5ea;
            border-radius: 6px; }
    .glyph { font-family: "COLRv1 Test"; font-size: 96px; }
    .name { color: #6b7080; font-size: 12px; }
"#;

/// The emoji at four sizes, then the conformance glyphs.
#[component]
fn Gallery() -> impl IntoView {
    view! {
        column(class = "page") {
            label(class = "heading") {"Noto Color Emoji, COLR v1"}
            label(class = "colr s16") {{EMOJI}}
            label(class = "colr s32") {{EMOJI}}
            label(class = "colr s64") {{EMOJI}}

            label(class = "heading") {"128 px: COLR v1 (left) and the installed emoji font (right)"}
            row(class = "pair") {
                label(class = "colr s128") {"🦊🌈"}
                label(class = "installed s128") {"🦊🌈"}
            }

            label(class = "heading") {"Conformance glyphs"}
            label(class = "note") {"Google's COLR v1 test font, at 96 px"}
            box(class = "grid") {
                for entry in || CONFORMANCE.to_vec(), key = |entry: &(char, &str)| entry.0 {
                    column(class = "cell") {
                        label(class = "glyph") {{entry.0.to_string()}}
                        label(class = "name") {{entry.1}}
                    }
                }
            }
        }
    }
}

fn main() -> Result<(), zgui::Error> {
    let fonts = Fonts::system();
    fonts
        .register(Arc::new(EMOJI_FONT), Some("Emoji COLRv1"))
        .expect("the emoji subset is a font");
    fonts
        .register(Arc::new(TEST_FONT), Some("COLRv1 Test"))
        .expect("the conformance font is a font");

    app()
        .with_application_id("dev.zgui.ColourGlyphs")
        .with_title("Colour glyphs")
        .with_size(1180.0, 980.0)
        .with_fonts(fonts)
        .with_stylesheet(SHEET)
        .run(|| view! { Gallery() })
}
