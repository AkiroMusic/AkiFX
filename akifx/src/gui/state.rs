//! GUI state types for module list rendering.
//!
//! Provides [`ModuleUiEntry`] — a snapshot of one module's metadata for the
//! sidebar — and [`build_ui_entries`] to construct the list from the umbrella
//! params and the live chain modules.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;

use nih_plug::prelude::Params;

use crate::AkiFxParams;

/// Shared live per-module latency view, indexed by module index (registry
/// order). `AkiFx` refreshes it from the live modules in `initialize()` and
/// on every `process()` block, so the editor reads the current latency
/// (window size, oversampling, ...) instead of a stale `editor()` snapshot.
pub type LatencyView = Arc<[AtomicU64]>;

/// Create a zeroed latency view with one slot per module.
pub fn new_latency_view() -> LatencyView {
    let slots: Vec<AtomicU64> = (0..crate::MODULE_COUNT)
        .map(|_| AtomicU64::new(0))
        .collect();
    slots.into()
}

/// One module's metadata for the sidebar / drag-to-reorder GUI.
pub struct ModuleUiEntry {
    /// Human-readable module name (must match the module's `AkiFxModule::name()` return value).
    pub name: &'static str,
    /// Live latency slots shared with `AkiFx` (see [`LatencyView`]).
    pub latency: LatencyView,
    /// This module's index into `latency`.
    pub module_index: usize,
    /// Shared bypass flag — the same `Arc<AtomicBool>` the audio module reads.
    pub bypass: Arc<AtomicBool>,
    /// The `id_prefix` used in the `#[nested(id_prefix = "...")]` attribute on AkiFxParams.
    pub id_prefix: &'static str,
    /// Clone of this module's params Arc, upcast to `dyn Params`.
    pub params: Arc<dyn Params>,
}

impl ModuleUiEntry {
    /// Current latency of this module in samples, read live from the shared
    /// view (updated by the audio thread each block).
    pub fn latency_samples(&self) -> u64 {
        self.latency
            .get(self.module_index)
            .map(|slot| slot.load(Ordering::Relaxed))
            .unwrap_or(0)
    }

    /// Latency this module actually contributes to the chain: zero while the
    /// module is bypassed (the chain skips bypassed modules entirely).
    pub fn active_latency_samples(&self) -> u64 {
        if self.bypass.load(Ordering::Relaxed) {
            0
        } else {
            self.latency_samples()
        }
    }
}

/// Total live processing latency of all enabled modules (samples).
pub fn total_latency_samples(entries: &[ModuleUiEntry]) -> u64 {
    entries.iter().map(ModuleUiEntry::active_latency_samples).sum()
}

// ── build_ui_entries ────────────────────────────────────────────────────────

/// Build one [`ModuleUiEntry`] per module, in registry order (the same order
/// `create_default_chain` pushes them).
///
/// Each entry gets:
/// - a fresh `Arc<AtomicBool>` bypass flag (wired to the module during chain construction)
/// - a clone of the concrete params `Arc` upcast to `Arc<dyn Params>`
/// - the module's current latency (`latency_samples()`), so latency badges
///   reflect reality
///
/// The module set comes from the registry tables — no hand-maintained list
/// here.
pub fn build_ui_entries(
    params: &AkiFxParams,
    modules: &[Box<dyn crate::modules::AkiFxModule>],
) -> Vec<ModuleUiEntry> {
    let latency = new_latency_view();
    write_latency_view(&latency, modules);
    build_ui_entries_with_latency(params, modules, latency)
}

/// Same as [`build_ui_entries`], but attaches an existing shared
/// [`LatencyView`] so `AkiFx` can keep updating it while the editor runs.
pub fn build_ui_entries_with_latency(
    params: &AkiFxParams,
    modules: &[Box<dyn crate::modules::AkiFxModule>],
    latency: LatencyView,
) -> Vec<ModuleUiEntry> {
    debug_assert_eq!(
        params.module_enabled.lock().len(),
        crate::MODULE_COUNT,
        "persisted enabled state must cover every module"
    );
    let _ = modules;
    (0..crate::MODULE_COUNT)
        .map(|idx| ModuleUiEntry {
            name: crate::MODULE_NAMES[idx],
            latency: latency.clone(),
            module_index: idx,
            bypass: Arc::new(AtomicBool::new(true)),
            id_prefix: crate::MODULE_PREFIXES[idx],
            params: crate::params_for_module(params, idx)
                .expect("registry tables must cover every module"),
        })
        .collect()
}

/// Snapshot the modules' current `latency_samples()` into the shared view.
/// Called by `AkiFx::initialize()` and once per `process()` block; no heap
/// allocation, so it is safe on the audio thread.
pub fn write_latency_view(
    view: &LatencyView,
    modules: &[Box<dyn crate::modules::AkiFxModule>],
) {
    for (idx, slot) in view.iter().enumerate() {
        let value = modules.get(idx).map(|m| m.latency_samples()).unwrap_or(0);
        slot.store(value, Ordering::Relaxed);
    }
}

/// Wire each UI entry's bypass flag to the corresponding live module's flag.
///
/// `build_ui_entries` cannot know the modules' bypass flags at construction
/// time (the chain owns them), so entries start with placeholder flags. This
/// function replaces them positionally: `entries[i]` must correspond to
/// `modules[i]` (both follow the same construction order). After wiring,
/// toggling an entry's bypass in the GUI directly controls whether the audio
/// thread processes that module.
///
 /// # Panics (debug) / no-op (release)
 ///
 /// In debug builds this asserts equal lengths; in release builds it wires
 /// only the overlapping prefix, leaving any surplus untouched.
pub fn wire_bypass_flags(
    entries: &mut [ModuleUiEntry],
    modules: &[Box<dyn crate::modules::AkiFxModule>],
) {
    debug_assert_eq!(
        entries.len(),
        modules.len(),
        "UI entries and chain modules must align 1:1"
    );
    for (entry, module) in entries.iter_mut().zip(modules.iter()) {
        entry.bypass = module.bypass_flag().clone();
    }
}

/// Mirror the entries' live bypass flags into the persisted `module_enabled`
/// state so the host saves which modules were lit. Call after every GUI
/// power toggle. The audio thread never touches this state — only the GUI
/// (writes) and nih-plug's state serialization (reads) do.
pub fn sync_persisted_enabled(params: &AkiFxParams, entries: &[ModuleUiEntry]) {
    let mut enabled = params.module_enabled.lock();
    enabled.clear();
    enabled.extend(
        entries
            .iter()
            .map(|e| !e.bypass.load(Ordering::Relaxed)),
    );
}

// ── Tests ───────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_ui_entries_returns_21_with_correct_names() {
        let params = Arc::new(AkiFxParams::default());
        let chain = crate::create_default_chain(&params);
        let entries = build_ui_entries(&params, chain.modules());

        assert_eq!(entries.len(), 11, "Expected exactly 11 UI entries");

        for (i, entry) in entries.iter().enumerate() {
            assert_eq!(
                entry.name, crate::MODULE_NAMES[i],
                "Entry {i} name must match the registry table"
            );
            assert_eq!(
                entry.id_prefix, crate::MODULE_PREFIXES[i],
                "Entry {i} id_prefix must match the registry table"
            );
        }
    }

    #[test]
    fn build_ui_entries_latency_matches_live_modules() {
        let params = Arc::new(AkiFxParams::default());
        let mut chain = crate::create_default_chain(&params);
        chain.initialize_all(44100.0, 512);
        let entries = build_ui_entries(&params, chain.modules());

        // Latencies must mirror the live modules (no static table anymore).
        for (i, entry) in entries.iter().enumerate() {
            assert_eq!(
                entry.latency_samples(),
                chain.modules()[i].latency_samples(),
                "Entry {i} ({}) latency must match the live module",
                entry.name
            );
        }
        // Sanity: with all engines built, the SpectralSuite-derived modules
        // report their true signal delay of one FFT frame (2048), and the
        // Spectral Compressor reports its current window length (default
        // 2048).
        assert_eq!(entries[3].latency_samples(), 2048, "Spectral Gate");
        assert_eq!(entries[4].latency_samples(), 2048, "Frequency Shift");
        assert_eq!(entries[5].latency_samples(), 2048, "Spectral Compressor");
        assert_eq!(entries[9].latency_samples(), 0, "Gain");
    }

    /// The view is live: rewriting it from the modules (as `AkiFx::process`
    /// does every block) is visible immediately through the entries, even
    /// for entries created before `initialize()` ran (standalone editor order).
    #[test]
    fn latency_view_tracks_changes_after_editor_creation() {
        let params = Arc::new(AkiFxParams::default());
        let lat = Arc::new(AtomicU64::new(0));
        let mut modules: Vec<Box<dyn crate::modules::AkiFxModule>> = Vec::new();
        for idx in 0..crate::MODULE_COUNT {
            struct Fake {
                bypass: Arc<AtomicBool>,
                latency: Arc<AtomicU64>,
                params: Arc<dyn Params>,
            }
            impl crate::modules::AkiFxModule for Fake {
                fn name(&self) -> &'static str {
                    "fake"
                }
                fn params(&self) -> &dyn Params {
                    self.params.as_ref()
                }
                fn bypass_flag(&self) -> &Arc<AtomicBool> {
                    &self.bypass
                }
                fn initialize(&mut self, _sr: f32, _max: usize) {}
                fn reset(&mut self) {}
                fn latency_samples(&self) -> u64 {
                    self.latency.load(Ordering::Relaxed)
                }
                fn process(&mut self, _l: &mut [f32], _r: &mut [f32]) {}
            }
            modules.push(Box::new(Fake {
                bypass: Arc::new(AtomicBool::new(true)),
                latency: lat.clone(),
                params: crate::params_for_module(&params, idx).unwrap(),
            }));
        }

        // Entries first (pre-initialize, like the standalone wrapper does).
        let entries = build_ui_entries(&params, &modules);
        assert_eq!(entries[5].latency_samples(), 0, "no latency published yet");
        let view = entries[0].latency.clone();
        // The audio thread updates the shared latency and republishes.
        lat.store(2048, Ordering::Relaxed);
        write_latency_view(&view, &modules);
        assert_eq!(entries[5].latency_samples(), 2048, "republished latency visible");
        // Window change → new latency shows up on the next publish.
        lat.store(4096, Ordering::Relaxed);
        write_latency_view(&view, &modules);
        assert_eq!(entries[5].latency_samples(), 4096, "window change visible");
        // Bypassed modules contribute 0 to the total while their badge still
        // shows the module's own latency.
        assert_eq!(total_latency_samples(&entries), 0);
        entries[5].bypass.store(false, Ordering::Relaxed);
        assert_eq!(total_latency_samples(&entries), 4096);
    }

    /// Total is the sum over enabled modules only; bypassing a module drops
    /// its latency from the total immediately, and all-off totals zero.
    #[test]
    fn total_latency_counts_only_enabled_modules() {
        let params = Arc::new(AkiFxParams::default());
        let mut chain = crate::create_default_chain(&params);
        chain.initialize_all(44100.0, 512);
        let mut entries = build_ui_entries(&params, chain.modules());
        wire_bypass_flags(&mut entries, chain.modules());
        // Fresh chain: every module bypassed → total 0.
        assert_eq!(total_latency_samples(&entries), 0);
        // Enable SG(3), FS(4), SC(5) and Soft Vacuum(1): 2048*3 + 5.
        for i in [1, 3, 4, 5] {
            entries[i].bypass.store(false, Ordering::Relaxed);
        }
        assert_eq!(total_latency_samples(&entries), 5 + 2048 * 3);
        // Enabling every module gives 6149 (5 + 2048 + 2048 + 2048).
        for e in entries.iter() {
            e.bypass.store(false, Ordering::Relaxed);
        }
        assert_eq!(total_latency_samples(&entries), 6149);
        // Bypassing SC drops its share again.
        entries[5].bypass.store(true, Ordering::Relaxed);
        assert_eq!(total_latency_samples(&entries), 5 + 2048 * 2);
        // Individual badges keep reporting the module's own latency.
        assert_eq!(entries[5].latency_samples(), 2048);
        assert_eq!(entries[5].active_latency_samples(), 0);
    }

    #[test]
    fn build_ui_entries_count_matches_registry() {
        let params = Arc::new(AkiFxParams::default());
        let chain = crate::create_default_chain(&params);
        let entries = build_ui_entries(&params, chain.modules());
        assert_eq!(entries.len(), crate::MODULE_COUNT);
    }

    /// REGRESSION (Oracle-found): GUI entry bypass flags MUST be the SAME
    /// Arc<AtomicBool> as the live modules'. Before the fix, build_ui_entries
    /// created orphan flags and power toggles were cosmetic-only.
    ///
    /// After T2 (defaults all-off), both entry placeholders and chain modules
    /// start with `AtomicBool::new(true)` — but they are independent Arcs.
    /// This test proves exclusivity pre-wiring and shared identity post-wiring.
    #[test]
    fn wire_bypass_flags_shares_module_flags_end_to_end() {
        let params = Arc::new(crate::AkiFxParams::default());
        let chain = crate::create_default_chain(&params);
        let mut entries = build_ui_entries(&params, chain.modules());

        // ── Pre-wiring: entry and module flags are DIFFERENT Arcs ──────
        assert!(
            !Arc::ptr_eq(
                &entries[9].bypass,
                chain.modules()[9].bypass_flag()
            ),
            "pre-wiring: entry bypass must be a different Arc than module's"
        );

        // Toggle the entry's placeholder — module must NOT change.
        entries[9].bypass.store(false, std::sync::atomic::Ordering::Relaxed);
        assert!(
            chain.modules()[9].is_bypassed(),
            "pre-wiring: module bypass must remain true regardless of entry"
        );

        // ── Post-wiring: entry bypass IS the module's flag ─────────────
        wire_bypass_flags(&mut entries, chain.modules());
        assert!(
            std::sync::Arc::ptr_eq(
                &entries[9].bypass,
                chain.modules()[9].bypass_flag()
            ),
            "post-wiring: entry bypass flag must BE the module's flag"
        );

        // store(false) → module is no longer bypassed
        entries[9].bypass.store(false, std::sync::atomic::Ordering::Relaxed);
        assert!(
            !chain.modules()[9].is_bypassed(),
            "GUI toggle to active must gate audio-thread processing"
        );

        // store(true) → module is bypassed again
        entries[9].bypass.store(true, std::sync::atomic::Ordering::Relaxed);
        assert!(
            chain.modules()[9].is_bypassed(),
            "GUI toggle to bypassed must gate audio-thread processing"
        );
    }

    /// Persisted enabled state must mirror the entries' bypass flags, so a
    /// saved session restores which modules were lit.
    #[test]
    fn sync_persisted_enabled_mirrors_bypass_flags() {
        let params = Arc::new(AkiFxParams::default());
        let chain = crate::create_default_chain(&params);
        let mut entries = build_ui_entries(&params, chain.modules());
        wire_bypass_flags(&mut entries, chain.modules());

        // All off by default.
        sync_persisted_enabled(&params, &entries);
        assert_eq!(
            *params.module_enabled.lock(),
            vec![false; 11],
            "all modules start bypassed"
        );

        // Light two modules → persisted state flips those entries.
        entries[9].bypass.store(false, Ordering::Relaxed); // Gain
        entries[10].bypass.store(false, Ordering::Relaxed); // Safety Limiter
        sync_persisted_enabled(&params, &entries);
        let enabled = params.module_enabled.lock();
        assert_eq!(enabled.len(), 11);
        assert!(!enabled[0], "untoggled module stays off");
        assert!(enabled[9], "Gain should be persisted as enabled");
        assert!(enabled[10], "Safety Limiter should be persisted as enabled");
    }
}
