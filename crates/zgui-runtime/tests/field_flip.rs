//! What colour a field's text is on the surface after a theme flip that its colour transitions
//! through.
//!
//! A component library gives its field a colour transition, a flex layout and no paint of its own.
//! The flip then reaches the field's text as a run of transition ticks, each written in place
//! through the text's brush slot. The text is a flex item of its own, a box without an element of
//! its own, so no style of its own moves and nothing but the brush rewrite can ask for its glyphs
//! again. A frame draws only what it damaged, so the surface keeps the last colour a frame drew at
//! each glyph: that is what these tests read.

mod support;

use std::collections::BTreeMap;
use std::time::Duration;

use zgui_platform::SurfaceEvent;
use zgui_reactive::RwSignal;
use zgui_reactive::prelude::{Get, Set};
use zgui_view::{BuildCx, IntoView, View};
use zgui_vocab::{Key, KeyCode, KeyEvent, KeyState, Modifiers, NamedKey, PhysicalKey, Timestamp};

/// Two fields shaped like a component library's, then a bare string, all coloured by one token.
const FRAME_CSS: &str = "root { display: block; width: 400px; height: 300px }
                   text { display: block; color: var(--fg) }
                   field { display: flex; flex-direction: row; align-items: center;
                           width: 200px; height: 40px; border: none;
                           background-color: transparent; color: var(--fg); white-space: pre;
                           transition: color 90ms cubic-bezier(0.2, 0, 0, 1) }
                   control { display: block; width: 100px; height: 24px }";

/// The token in the light scheme.
const LIGHT_CSS: &str = ":root { --fg: rgb(20, 20, 20) }";

/// The token in the dark scheme.
const DARK_CSS: &str = ":root { --fg: rgb(220, 220, 220) }";

/// What the surface shows: the last grey drawn at each glyph's place, down the window and across.
type Screen = BTreeMap<(u32, u32), u8>;

/// Two fields holding `ab` and a string `cd` below them, under a token sheet that follows `dark`.
fn fields_and_string(
    dark: RwSignal<bool>,
) -> zgui_platform_headless::Harness<zgui_runtime::Runtime> {
    support::app_with_text(FRAME_CSS, move |cx: &mut BuildCx<'_>| {
        let tokens = zgui_view::flow::Dynamic::new(move || {
            let css = if dark.get() { DARK_CSS } else { LIGHT_CSS };
            zgui_view::install_stylesheet("tokens", css);
            zgui_view::AnyView::new(zgui_elements::r#box())
        });
        let view = zgui_elements::column()
            .child(tokens)
            .child(zgui_elements::field().child("ab"))
            .child(zgui_elements::field().child("ab"))
            .child(zgui_elements::text().child("cd"))
            .child(zgui_elements::control())
            .into_view();
        Box::new(view.build(cx)) as Box<dyn zgui_view::Anchor>
    })
}

/// Runs the loop for `millis` in steps shorter than a frame, folding every frame into `screen`.
fn run(
    harness: &mut zgui_platform_headless::Harness<zgui_runtime::Runtime>,
    screen: &mut Screen,
    millis: u64,
) {
    for _ in 0..millis / 4 {
        harness.advance(Duration::from_millis(4));
        for _ in 0..8 {
            if harness.pump() == 0 {
                break;
            }
            for sprite in &harness.app().windows()[0].scene().primitives.mono_sprites {
                screen.insert(
                    (sprite.bounds[1].to_bits(), sprite.bounds[0].to_bits()),
                    (sprite.color[0] * 255.0).round() as u8,
                );
            }
        }
    }
}

/// The greys on the surface, in reading order.
fn greys(screen: &Screen) -> Vec<u8> {
    screen.values().copied().collect()
}

/// One key press delivered to the window.
fn press(
    harness: &mut zgui_platform_headless::Harness<zgui_runtime::Runtime>,
    screen: &mut Screen,
    event: KeyEvent,
) {
    harness.deliver_to_first(SurfaceEvent::Key {
        state: KeyState::Pressed,
        event,
        modifiers: Modifiers::NONE,
        timestamp: Timestamp::ORIGIN,
    });
    run(harness, screen, 40);
}

fn letter(text: &str) -> KeyEvent {
    KeyEvent {
        key: Key::Character(text.into()),
        key_without_modifiers: Key::Character(text.into()),
        physical: PhysicalKey::Code(KeyCode::KeyA),
        location: zgui_vocab::KeyLocation::Standard,
        repeat: false,
    }
}

#[test]
fn a_field_s_text_follows_a_theme_flip_its_colour_transitions_through() {
    let dark = RwSignal::new(false);
    let mut harness = fields_and_string(dark);
    let mut screen = Screen::new();
    run(&mut harness, &mut screen, 200);
    assert_eq!(
        greys(&screen),
        [20; 6],
        "the light theme was not drawn, so nothing here is being tested"
    );

    dark.set(true);
    run(&mut harness, &mut screen, 400);
    assert_eq!(
        greys(&screen),
        [220; 6],
        "the theme was flipped and the fields' text stayed in the old colour"
    );

    dark.set(false);
    run(&mut harness, &mut screen, 400);
    assert_eq!(
        greys(&screen),
        [20; 6],
        "the theme was flipped back and the fields' text stayed in the dark colour"
    );
}

#[test]
fn text_typed_into_a_field_after_a_flip_takes_the_new_colour() {
    let dark = RwSignal::new(false);
    let mut harness = fields_and_string(dark);
    let mut screen = Screen::new();
    run(&mut harness, &mut screen, 200);
    press(
        &mut harness,
        &mut screen,
        KeyEvent::named(NamedKey::Tab, PhysicalKey::Code(KeyCode::Tab)),
    );
    press(
        &mut harness,
        &mut screen,
        KeyEvent::named(NamedKey::End, PhysicalKey::Code(KeyCode::End)),
    );

    dark.set(true);
    run(&mut harness, &mut screen, 400);
    press(&mut harness, &mut screen, letter("z"));

    assert_eq!(
        greys(&screen),
        [220; 7],
        "the text typed after the flip, or the text beside it, was drawn in the old colour"
    );
}
