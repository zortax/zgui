//! The surface a document is styled against, and what changing it invalidates.
//!
//! # Why this is a phase and not a setter
//!
//! Updating the device is three separate invalidations wearing one name, and each of them reaches
//! the document by a different route. Getting any of them wrong is silent.
//!
//! * **Media queries.** Which rules apply can change, and nothing about that is recorded on any
//!   node. The rule set is told that the origins the change disturbed are dirty, and the restyle
//!   gate reads *that* rather than a node's obligations — a gate that only looked at nodes would
//!   be false and the whole mechanism inert.
//! * **Viewport units.** `50vw` resolves at computed-value time, so no amount of relaying out
//!   fixes a stale one; the elements that read a viewport unit have to cascade again. Whether any
//!   did is a flag on the device that is preserved across in-place updates (rebuilding a fresh
//!   device would clear it and leave viewport units stale on a later resize). Which elements did
//!   is a registry the cascade fills, so the cost of a size change grows with the number of
//!   readers.
//! * **Geometry.** A size change relays the document out from the root; a pixel-ratio change
//!   recascades the document (so DPR-snapped computed values like `border-width` and
//!   `outline-width` re-resolve against the new ratio) and relays every box out, because they are
//!   all snapped to a different grid.
//!
//! | Module | Contents |
//! |---|---|
//! | [`viewport`] | the surface's three quantities, and what each invalidates |
//! | [`color_scheme`] | light or dark |
//! | [`build`] | constructing the device itself |
//! | [`metrics`] | how the cascade asks a font system how tall an `ex` is |

pub mod build;
pub mod color_scheme;
pub mod metrics;
pub mod viewport;

use style::shared_lock::SharedRwLock;
use style::stylist::Stylist;
use zgui_bits::Dirty;
use zgui_dom::Document;
use zgui_dom::dirty::propagate;

pub use crate::device::color_scheme::ColorScheme;
pub use crate::device::metrics::MetricsAdapter;
pub use crate::device::viewport::Viewport;

use crate::engine::guards;
use crate::sheets::origin::OriginMask;

/// What updating the device did.
///
/// Every field is an answer a later stage or a test asks for; nothing here is a summary of the
/// others. In particular an empty [`origins`](DeviceEpoch::origins) with `changed` set is the
/// ordinary case: a resize that crosses no media-query boundary disturbs no rules at all.
#[derive(Clone, Default, Debug)]
pub struct DeviceEpoch {
    /// Whether the surface moved at all, and therefore whether the device was updated.
    pub changed: bool,
    /// The cascade origins whose media queries may now answer differently.
    pub origins: OriginMask,
    /// Whether the device had ever resolved a viewport unit.
    pub viewport_units: bool,
    /// How many filed viewport-unit readers the probe examined.
    ///
    /// Zero when no element reads a viewport unit, however large the document is.
    pub units_probed: usize,
    /// How many elements were marked as needing to cascade again because they read one.
    pub units_invalidated: usize,
    /// How many elements were marked as needing to be laid out again.
    ///
    /// One for a size change, which marks the root and lets the layout cache decide how far down
    /// the change actually reaches; every element for a pixel-ratio change.
    pub relaid_out: usize,
}

/// Updates the device in place for `next`, and invalidates what that change invalidates.
///
/// Does nothing at all when the surface has not moved, which is every frame but the few that
/// follow a resize, a monitor change or a theme flip.
pub(crate) fn epoch(
    stylist: &mut Stylist,
    lock: &SharedRwLock,
    document: &mut Document,
    readers: &mut viewport::UnitReaders,
    previous: Viewport,
    next: Viewport,
) -> DeviceEpoch {
    let change = previous.changes_to(next);
    if !change.any() {
        return DeviceEpoch::default();
    }

    // Mutate the existing Device in place so root font/line-height metrics and unit-usage flags
    // (including `used_viewport_size`) survive across viewport, scale, and color-scheme epochs.
    build::update(stylist.device_mut(), next);
    let viewport_units = stylist.device().used_viewport_size();
    let origins = guards::with_guards(lock, |guards| {
        stylist.media_features_change_changed_style(guards, stylist.device())
    });
    // Updating the device does not by itself re-match anything: the origins it reports are the ones
    // whose media queries may answer differently, and telling the rule set they are dirty is what
    // makes the next restyle re-collect their rules. An *empty* answer is the ordinary case — a
    // resize that crosses no query boundary — and it is passed on only when it is non-empty,
    // because forcing an empty set still marks the rule set as changed and would restyle the whole
    // document for a resize that disturbed no rule at all.
    if !origins.is_empty() {
        stylist.force_stylesheet_origins_dirty(origins);
    }

    let probe = if change.size && viewport_units && !readers.is_empty() {
        viewport::invalidate_units(document, readers)
    } else {
        viewport::UnitProbe::default()
    };

    let relaid_out = if change.scale {
        // Fractional `border-*-width`, `outline-width`, and `column-rule-width` snap to device
        // pixels at cascade time (`BorderSideWidth::to_computed_value`), so a DPR change must
        // recascade even when no media query boundary was crossed.
        crate::engine::restyle::mark_root_for_recascade(document);
        viewport::relayout_everything(document)
    } else if change.size {
        match document.root_index() {
            Some(root) => {
                propagate::mark(document.store_mut(), root, Dirty::RELAYOUT);
                1
            }
            None => 0,
        }
    } else {
        0
    };

    DeviceEpoch {
        changed: true,
        origins: OriginMask::from_engine(origins),
        viewport_units,
        units_probed: probe.probed,
        units_invalidated: probe.marked,
        relaid_out,
    }
}
