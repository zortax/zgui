//! When overlay scrollbars show and hide.
//!
//! Overlay bars are drawn over the content, so they show only while they are useful: while their
//! container scrolls, while the pointer is over one of them, and while one is being dragged. After
//! that they stay for the application's hide delay and then fade out. The time state is kept here,
//! per container, and never in the fragments: the bars' geometry does not change as they fade.

use rustc_hash::FxHashMap;
use web_time::{Duration, Instant};
use zgui_dom::NodeKey;

/// How long overlay bars take to fade out once their hide delay has passed.
pub(crate) const FADE: Duration = Duration::from_millis(200);

/// What keeps one container's bars shown.
#[derive(Clone, Copy, Debug)]
struct Shown {
    /// When the container last scrolled, or when the pointer last left or released its bar.
    since: Instant,
    /// Whether the pointer is over one of its bars.
    hovered: bool,
    /// Whether one of its bars is being dragged.
    held: bool,
    /// The opacity the last frame drew the bars at.
    drawn: f32,
}

/// The visibility of every container's overlay bars.
#[derive(Debug, Default)]
pub(crate) struct OverlayBars {
    /// The containers whose bars are shown or fading. A container not in it is hidden.
    shown: FxHashMap<NodeKey, Shown>,
    /// Whether a fade was running at the last plan, which asks for every frame.
    fading: bool,
}

impl OverlayBars {
    /// Shows `container`'s bars, because it scrolled at `now`.
    pub(crate) fn scrolled(&mut self, container: NodeKey, now: Instant) {
        self.entry(container, now).since = now;
    }

    /// Records which container's bar the pointer is over, if any. Answers whether that changed.
    ///
    /// A container the pointer leaves keeps its bars for the hide delay, counted from now.
    pub(crate) fn hover(&mut self, container: Option<NodeKey>, now: Instant) -> bool {
        let mut changed = false;
        for (key, shown) in &mut self.shown {
            if shown.hovered && Some(*key) != container {
                shown.hovered = false;
                shown.since = now;
                changed = true;
            }
        }
        if let Some(container) = container {
            let shown = self.entry(container, now);
            if !shown.hovered {
                shown.hovered = true;
                changed = true;
            }
        }
        changed
    }

    /// Records which container's bar is being dragged, if any.
    pub(crate) fn hold(&mut self, container: Option<NodeKey>, now: Instant) {
        for (key, shown) in &mut self.shown {
            if shown.held && Some(*key) != container {
                shown.held = false;
                shown.since = now;
            }
        }
        if let Some(container) = container {
            self.entry(container, now).held = true;
        }
    }

    /// Whether `container`'s bars are shown enough to take a press.
    pub(crate) fn is_shown(&self, container: NodeKey, now: Instant, delay: Duration) -> bool {
        self.alpha(container, now, delay) > 0.0
    }

    /// How visible `container`'s bars are at `now`: 1 until the hide delay has passed, then
    /// falling to 0 over the fade.
    pub(crate) fn alpha(&self, container: NodeKey, now: Instant, delay: Duration) -> f32 {
        self.shown
            .get(&container)
            .map_or(0.0, |shown| opacity(shown, now, delay))
    }

    /// Settles the opacities for the frame drawn at `now`, and returns the containers whose
    /// bars changed opacity since the last frame, which the frame damages.
    ///
    /// A container whose bars have faded out is forgotten.
    pub(crate) fn plan(&mut self, now: Instant, delay: Duration) -> Vec<NodeKey> {
        let mut changed = Vec::new();
        self.fading = false;
        self.shown.retain(|key, shown| {
            let alpha = opacity(shown, now, delay);
            if alpha != shown.drawn {
                changed.push(*key);
                shown.drawn = alpha;
            }
            // Read from the time, so a frame at the very moment the delay ends starts the fade:
            // the bars are still fully shown, and no later deadline is left to start it.
            let idle = now.saturating_duration_since(shown.since);
            if alpha > 0.0 && !shown.hovered && !shown.held && idle >= delay {
                self.fading = true;
            }
            alpha > 0.0
        });
        changed
    }

    /// Whether a fade is running, which needs a frame at every refresh.
    pub(crate) fn is_fading(&self) -> bool {
        self.fading
    }

    /// When the next fade starts, for a container shown and left alone.
    pub(crate) fn next_fade(&self, now: Instant, delay: Duration) -> Option<Instant> {
        self.shown
            .values()
            .filter(|shown| !shown.hovered && !shown.held)
            .map(|shown| shown.since + delay)
            .filter(|at| *at > now)
            .min()
    }

    /// The entry of `container`, made shown at `now` when it has none.
    fn entry(&mut self, container: NodeKey, now: Instant) -> &mut Shown {
        self.shown.entry(container).or_insert(Shown {
            since: now,
            hovered: false,
            held: false,
            drawn: 0.0,
        })
    }
}

/// The opacities the last plan settled, as the paint walk asks for them.
pub(crate) struct Planned<'a>(pub(crate) &'a OverlayBars);

impl zgui_paint::emit::scrollbar::OverlayAlpha for Planned<'_> {
    fn alpha(&self, container: NodeKey) -> f32 {
        self.0
            .shown
            .get(&container)
            .map_or(0.0, |shown| shown.drawn)
    }
}

impl crate::window::Window {
    /// How visible `container`'s overlay bars were drawn in the last frame, for a test.
    #[doc(hidden)]
    pub fn overlay_bar_alpha(&self, container: NodeKey) -> f32 {
        use zgui_paint::emit::scrollbar::OverlayAlpha;
        Planned(&self.overlay).alpha(container)
    }

    /// Settles this frame's overlay bar opacities, and damages the bars whose opacity changed.
    pub(crate) fn plan_overlay_bars(&mut self, now: Instant) {
        if !self.scrollbars.is_overlay() {
            return;
        }
        let changed = self.overlay.plan(now, self.scrollbars.hide_delay());
        if changed.is_empty() {
            return;
        }
        let layout = self.layout.borrow();
        for container in changed {
            let Some(&box_) = layout.boxes_of(container).first() else {
                continue;
            };
            for frag in layout.fragments_of_box(box_) {
                let Some(fragment) = layout.fragment(*frag) else {
                    continue;
                };
                if !matches!(fragment.kind, zgui_layout::FragmentKind::Scrollbar { .. }) {
                    continue;
                }
                let rect = zgui_layout::fragment::diff::pixels(fragment.ink);
                self.damage.absorb(rect);
                self.damage_after_layout.absorb(rect);
            }
        }
    }
}

/// How visible one container's bars are at `now`.
fn opacity(shown: &Shown, now: Instant, delay: Duration) -> f32 {
    if shown.hovered || shown.held {
        return 1.0;
    }
    let idle = now.saturating_duration_since(shown.since);
    if idle <= delay {
        return 1.0;
    }
    let fading = (idle - delay).as_secs_f32() / FADE.as_secs_f32();
    (1.0 - fading).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use web_time::{Duration, Instant};
    use zgui_dom::NodeKey;

    use super::{FADE, OverlayBars};

    fn key() -> NodeKey {
        NodeKey::new(
            1,
            zgui_arena::Generation::FIRST,
            zgui_arena::DomainId::FIRST,
        )
    }

    #[test]
    fn bars_show_on_a_scroll_stay_for_the_delay_and_fade_out() {
        let delay = Duration::from_millis(1000);
        let start = Instant::now();
        let mut bars = OverlayBars::default();
        assert_eq!(bars.alpha(key(), start, delay), 0.0);
        bars.scrolled(key(), start);
        assert_eq!(bars.plan(start, delay), vec![key()]);
        assert_eq!(bars.alpha(key(), start + delay, delay), 1.0);
        assert_eq!(bars.next_fade(start, delay), Some(start + delay));
        let half = start + delay + FADE / 2;
        assert!((bars.alpha(key(), half, delay) - 0.5).abs() < 1e-3);
        bars.plan(half, delay);
        assert!(bars.is_fading());
        assert_eq!(bars.plan(start + delay + FADE, delay), vec![key()]);
        assert!(!bars.is_fading());
        assert_eq!(bars.alpha(key(), start + delay + FADE, delay), 0.0);
    }

    #[test]
    fn a_frame_at_the_end_of_the_delay_starts_the_fade() {
        let delay = Duration::from_millis(1000);
        let start = Instant::now();
        let mut bars = OverlayBars::default();
        bars.scrolled(key(), start);
        bars.plan(start, delay);
        bars.plan(start + delay, delay);
        assert!(bars.is_fading(), "nothing else would wake the loop");
        assert_eq!(bars.next_fade(start + delay, delay), None);
    }

    #[test]
    fn a_hovered_bar_stays_and_counts_its_delay_from_the_pointer_leaving() {
        let delay = Duration::from_millis(1000);
        let start = Instant::now();
        let mut bars = OverlayBars::default();
        assert!(bars.hover(Some(key()), start));
        let later = start + Duration::from_secs(5);
        assert_eq!(bars.alpha(key(), later, delay), 1.0);
        assert!(bars.hover(None, later));
        assert_eq!(bars.alpha(key(), later + delay, delay), 1.0);
        assert_eq!(bars.alpha(key(), later + delay + FADE, delay), 0.0);
    }
}
