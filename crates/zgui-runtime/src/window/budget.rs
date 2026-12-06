//! Which of a window's fields are budgeted caches, and what the frame does about them.
//!
//! The registry is a visitor rather than a list, and this is why: the caches are fields of the
//! window and each of them needs a different second half of the window to do its part — the atlas
//! needs the renderer's texture sink, the shaping cache needs the layout store, the target pool is
//! only reachable through the renderer. Visiting them one at a time is what lets each borrow what
//! it needs for exactly as long as it is being visited, without any of them being moved out of the
//! window to be budgeted.
//!
//! **Adding a cache is one edit, here.** Every assertion about the registry walks it, so a cache
//! visited here is covered by them without anyone remembering to go and add it to a test.

use crate::budget::caches::{
    DecodedImagesBudget, DeviceMemoryBudget, GlyphAtlasBudget, PaintChunksBudget,
    ParagraphShapingBudget, RenderTargetsBudget, VectorLayersBudget, VectorResourcesBudget,
};
use crate::budget::manager::{self, Budgeted, CacheRegistry};
use crate::budget::report::{BudgetReport, CacheId};
use crate::budget::{CacheLimits, SceneEpoch};
use crate::window::Window;

impl CacheRegistry for Window {
    fn for_each(&mut self, visit: &mut dyn FnMut(&mut dyn Budgeted)) {
        let embed_memory = self.embed.memory();
        // First, before the atlas: its forget releases atlas and table holds, which has to happen
        // while the caches those holds are in still resolve them.
        let chunk_bytes = self.budgets.limits().paint_chunk_bytes;
        visit(&mut PaintChunksBudget::new(
            &mut self.painter,
            &mut self.scene,
            &mut self.content,
            chunk_bytes,
            self.budgets.tracked(CacheId::PaintChunks),
        ));
        // Before the atlas, whose forget clears the layers with everything else in it.
        let size = self.surface.size();
        let layer_bytes = crate::budget::caches::layers::layer_limit(
            size.width.0.max(0.0) as u32,
            size.height.0.max(0.0) as u32,
        );
        visit(&mut VectorLayersBudget::new(
            &mut self.painter,
            &mut self.scene,
            &mut self.content,
            layer_bytes,
            self.budgets.tracked(CacheId::VectorLayers),
        ));
        visit(&mut GlyphAtlasBudget::new(
            &mut self.content,
            self.budgets.tracked(CacheId::GlyphAtlas),
        ));
        let decoded_bytes = self.budgets.limits().decoded_image_bytes;
        visit(&mut DecodedImagesBudget::new(
            &mut self.images,
            &mut self.content,
            decoded_bytes,
            self.budgets.tracked(CacheId::DecodedImages),
        ));
        let shaped = self.budgets.limits().shaped_paragraphs;
        let mut text = self.text.borrow_mut();
        visit(&mut ParagraphShapingBudget::new(
            &mut **text,
            &self.layout,
            shaped,
            self.budgets.tracked(CacheId::ParagraphShaping),
        ));
        let drawings = self.budgets.limits().placed_drawings;
        visit(&mut VectorResourcesBudget::new(
            &mut self.vectors,
            drawings,
            self.budgets.tracked(CacheId::VectorResources),
        ));
        visit(&mut RenderTargetsBudget::new(
            &mut *self.renderer,
            self.budgets.tracked(CacheId::RenderTargets),
        ));
        // Last, and not a cache: everything else the renderer holds on the device. It frees
        // nothing and states no level; what it does is make the registry's total the process's
        // total rather than the small part of it that happens to be reproducible.
        visit(&mut DeviceMemoryBudget::new(
            &mut *self.renderer,
            embed_memory.callback_owned,
            self.budgets.tracked(CacheId::DeviceMemory),
        ));
    }
}

impl Window {
    /// What every budgeted cache is holding, read now.
    ///
    /// Not quite free: it sums every picture attached to the window. Something that wants to show
    /// the figures rather than act on them wants [`Window::last_budget_report`].
    pub fn budget_report(&mut self) -> BudgetReport {
        manager::report(self)
    }

    /// What every budgeted cache was holding when the budget was last enforced.
    ///
    /// The frame's own budget step reads this and acts on it, so handing it out again costs
    /// nothing. It is what an inspector shows: a panel that recomputed it would make the window
    /// take a figure it had already taken, once more per frame.
    pub fn last_budget_report(&self) -> BudgetReport {
        self.budgets.last_report()
    }

    /// The frame the budget is on.
    pub fn budget_epoch(&self) -> SceneEpoch {
        self.budgets.epoch()
    }

    /// The levels this window's entry-counted caches are held to.
    pub fn cache_limits(&self) -> CacheLimits {
        self.budgets.limits()
    }

    /// Changes the levels this window's entry-counted caches are held to.
    ///
    /// Nothing is freed here; the new levels take effect at the end of the next frame. The atlas's
    /// own level is not among them — it is a byte figure held by the atlas and set through
    /// [`ContentCache::set_soft_bytes`](zgui_paint::ContentCache::set_soft_bytes).
    pub fn set_cache_limits(&mut self, limits: CacheLimits) {
        self.budgets.set_limits(limits);
    }

    /// Records what every cache did this frame, then frees whatever is over its level.
    ///
    /// Called once per frame, at the end: after the emit walk, so that what is measured is this
    /// frame's working set and not the previous one's, and after the uploads have been flushed, so
    /// that nothing being freed is a tile this frame is about to draw from.
    ///
    /// The two halves are in that order and cannot be swapped. Observing is what stamps each cache
    /// with the frame it was last read in, and eviction order is decided from those stamps — a
    /// budget enforced before the frame was observed would be ordering the caches by what they were
    /// doing one frame ago.
    pub(crate) fn enforce_budgets(&mut self) {
        self.budgets.begin_frame();
        let epoch = self.budgets.epoch();
        manager::observe(self, epoch);
        let report = manager::report(self);
        manager::enforce(self, &report, epoch);
        self.budgets.record(report);
        self.retire_clip_chains();
        self.sweep_clip_chains(epoch);
        self.sweep_paints(epoch);
    }

    /// Frees the clip chains of boxes that left the tree, once they are a share of the table.
    ///
    /// Every clipped box names a chain, so content that is mounted and unmounted again grows the id
    /// space by one slot per box, and each slot costs the renderer a side-table entry. The stride
    /// sweep frees a bounded number of chains and cannot keep up with a list that remounts its rows.
    ///
    /// The pass walks the table and the fragments. Running it when the retired boxes are an eighth
    /// of what it walks keeps the cost per retired box constant and the table in proportion to the
    /// live content.
    fn retire_clip_chains(&mut self) {
        /// The fewest retired boxes worth a pass.
        const FLOOR: usize = 64;
        /// What share of the walked entries has to be retired.
        const SHARE: usize = 8;
        /// How many fragments cost as much to walk as one table slot.
        const FRAGMENTS_PER_SLOT: usize = 8;

        self.retired_clips
            .extend(self.diff_scratch.take_retired_clips());
        let layout = self.layout.borrow();
        let walked = self
            .scene
            .clips
            .slots()
            .max(layout.fragment_count() as usize / FRAGMENTS_PER_SLOT);
        if self.retired_clips.len() < FLOOR.max(walked / SHARE) {
            return;
        }
        // A fragment re-encoded later emits under the chain it stored at build.
        let scene = &mut self.scene;
        layout.each_fragment(|fragment| {
            scene.clips.use_of(fragment.clip);
        });
        drop(layout);
        scene.clips.evict_retired_chains(&mut self.retired_clips);
    }

    /// Frees the clip chains nothing can reach any more, on a stride of frames.
    ///
    /// The clip table interns a chain per clipped rectangle of the document, and content that
    /// goes leaves its chains behind: a long list scrolled end to end mints one cut clip per
    /// ellipsized line at every position the window passed. Each dead chain costs the renderer's
    /// side-table preparation a slot per frame, for ever, which is how a session that visited a
    /// large document once stays expensive after leaving it.
    ///
    /// Live fragments' chains are touched first. A fragment re-encoded long after its record was
    /// dropped emits under the chain id it stored at build, so what a live fragment names has to
    /// survive the sweep; everything else is reachable only through holds the table already
    /// counts. The stride keeps the walk off ordinary frames, and the floor skips documents whose
    /// table never grew.
    fn sweep_clip_chains(&mut self, epoch: crate::budget::SceneEpoch) {
        /// How many frames pass between sweeps.
        const STRIDE: u64 = 64;
        /// The id-space extent below which sweeping buys nothing.
        const FLOOR: usize = 1_024;
        /// How many frames of not being touched make a chain old enough to go.
        const KEEP_GENERATIONS: u64 = 128;
        /// The most chains one sweep frees, so the change journal stays a delta for its readers.
        const CAP: usize = 2_048;

        if !epoch.get().is_multiple_of(STRIDE) || self.scene.clips.slots() < FLOOR {
            return;
        }
        let scene = &mut self.scene;
        let layout = self.layout.borrow();
        layout.each_fragment(|fragment| {
            scene.clips.use_of(fragment.clip);
        });
        drop(layout);
        scene.clips.evict_unreachable_chains(KEEP_GENERATIONS, CAP);
    }

    /// Frees the paint entries nothing holds and no recent frame drew, on a stride of frames.
    ///
    /// A box with an animated colour owns slots named after it, and an animation that folds an
    /// opacity into its colours interns a new colour every frame. Content that goes leaves both
    /// behind with no holds, and each costs the renderer a slot of its paint table for ever.
    ///
    /// Nothing keeps a paint id across frames without a hold: a record holds what its primitives
    /// name, and everything else interns its paint again from the style each frame it is drawn,
    /// which touches the entry. An owned slot an animation rewrites is found by its name, so an
    /// evicted one is a box encoded again.
    fn sweep_paints(&mut self, epoch: crate::budget::SceneEpoch) {
        /// How many frames pass between sweeps.
        const STRIDE: u64 = 64;
        /// The id-space extent below which sweeping buys nothing.
        const FLOOR: usize = 1_024;
        /// How many frames of not being drawn make an entry old enough to go.
        const KEEP_GENERATIONS: u64 = 128;
        /// The most entries one sweep frees, so the change journal stays a delta for its readers.
        const CAP: usize = 2_048;

        if !epoch.get().is_multiple_of(STRIDE) || self.scene.paints.slots() < FLOOR {
            return;
        }
        self.scene.paints.evict_unreachable(KEEP_GENERATIONS, CAP);
    }

    /// Drops everything every budgeted cache holds.
    ///
    /// The window keeps its document, its layout and its display list; what goes is everything that
    /// was retained only because it had been produced once already. The next frame produces all of
    /// it again, which is what makes this the operation a cold window is built with.
    ///
    /// It is not a memory-pressure step. Decoded images go with the rest and are reproduced from
    /// their retained sources on demand; directly attached content still needs its owner.
    ///
    /// It asks for a frame and redraws the whole surface. Both are owed: the display list replays
    /// ranges that name rasters which no longer exist, and the tree has been marked as needing
    /// measurement again — a window left in that state and never woken would go on presenting the
    /// last frame it drew while holding nothing any of it came from.
    pub fn forget_caches(&mut self) {
        // The registry's own order drops the paint records first, releasing their holds into the
        // atlas and the tables before either is touched.
        manager::forget_all(self);
        self.embed.content_forgotten();
        self.damage = zgui_bits::DamageSet::full();
        self.request_frame();
    }

    /// Texture bytes retained by embedded surfaces, separated by allocation ownership.
    pub fn embed_memory_report(&self) -> crate::embed::EmbedMemoryReport {
        self.embed.memory()
    }
}
