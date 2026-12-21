use nih_plug::prelude::*;
use std::num::NonZeroU32;
use std::sync::Arc;
use std::sync::atomic::Ordering;

pub mod dsp;
pub mod gui;
pub mod modules;
pub mod presets;
pub mod stft;

// Re-export SharedOrder for persistence and GUI use.
pub use modules::chain::SharedOrder;

// ── Re-exports for integration tests ────────────────────────────────────────

pub use modules::chain::ModuleChain;
pub use modules::AkiFxModule;

// Module types and params types referenced by the registry table below.
use modules::buffr_glitch::{BuffrGlitchModule, BuffrGlitchParams};
use modules::crisp::{CrispModule, CrispParams};
use modules::crossover::{CrossoverModule, CrossoverParams};
use modules::diopser::{DiopserModule, DiopserParams};
use modules::frequency_shift::{FrequencyShiftModule, FrequencyShiftParams};
use modules::gain::{GainModule, GainParams};
use modules::safety_limiter::{SafetyLimiterModule, SafetyLimiterParams};
use modules::sine_gen::{SineGenModule, SineGenParams};
use modules::soft_vacuum::{SoftVacuumModule, SoftVacuumParams};
use modules::spectral_compressor::{SpectralCompressorModule, SpectralCompressorParams};
use modules::spectral_gate::{SpectralGateModule, SpectralGateParams};

// The single declarative module table. Everything else (parameter tree,
// chain construction, GUI entries, name/prefix tables) is generated from it.
crate::define_modules! {
    sine_gen,            SineGenModule,            SineGenParams,            "sine_gen",            "Sine Generator";
    soft_vacuum,         SoftVacuumModule,         SoftVacuumParams,         "soft_vacuum",         "Soft Vacuum";
    crisp,               CrispModule,              CrispParams,              "crisp",               "Crisp";
    spectral_gate,       SpectralGateModule,       SpectralGateParams,       "spectral_gate",       "Spectral Gate";
    frequency_shift,     FrequencyShiftModule,     FrequencyShiftParams,     "frequency_shift",     "Frequency Shift";
    spectral_compressor, SpectralCompressorModule, SpectralCompressorParams, "spectral_compressor", "Spectral Compressor";
    crossover,           CrossoverModule,          CrossoverParams,          "crossover",           "Crossover";
    diopser,             DiopserModule,            DiopserParams,            "diopser",             "Diopser";
    buffr_glitch,        BuffrGlitchModule,        BuffrGlitchParams,        "buffr_glitch",        "Buffr Glitch";
    gain,                GainModule,               GainParams,               "gain",                "Gain";
    safety_limiter,      SafetyLimiterModule,      SafetyLimiterParams,      "safety_limiter",      "Safety Limiter";
}

// ── Plugin struct ───────────────────────────────────────────────────────────

/// Pre-allocated MIDI event capacity: enough for a dense block of notes,
/// CCs and expression events. Buffers hold this many events from
/// `initialize()` on; exceeding it is treated as a host contract violation
/// (the buffer then grows to avoid panicking in the audio callback).
const PREALLOCATED_MIDI_EVENTS: usize = 256;

/// Fallback max block size used before `initialize()` is called (tests and
/// pre-host construction). The host's `max_buffer_size` replaces it in
/// `initialize()`.
const FALLBACK_MAX_BLOCK_SIZE: usize = 512;

pub struct AkiFx {
    params: Arc<AkiFxParams>,
    chain: ModuleChain,
    /// Pre-allocated scratch buffers for the mono fallback path (avoids
    /// per-block heap allocation on the audio thread). Sized from
    /// `buffer_config.max_buffer_size` in `initialize()`.
    mono_scratch_l: Vec<f32>,
    mono_scratch_r: Vec<f32>,
    /// The latency value last reported to the host, so `process()` can
    /// re-report when toggling modules changes the chain's latency (DAWs
    /// compensate delay based on this — reporting it only in `initialize()`
    /// left the host with a stale value).
    reported_latency: u32,
    /// Previous block's global-bypass state. A `true → false` edge resets the
    /// chain so stale module states cannot replay old audio after leaving
    /// global bypass.
    prev_global_bypass: bool,
    /// Reused event buffer for the block's MIDI input (avoids a fresh
    /// allocation on every block that carries MIDI). Pre-allocated in
    /// `initialize()`.
    events_scratch: Vec<NoteEvent<()>>,
    /// Output peak levels for the GUI meters (absolute sample value, 0..1+).
    /// Written on the audio thread after processing, read by the editor.
    peak_l: Arc<AtomicF32>,
    peak_r: Arc<AtomicF32>,
    /// Shared live per-module latency view for the editor. Created once and
    /// handed to the GUI entries in `editor()`; refreshed in `initialize()`
    /// and on every `process()` block so rack badges and the title-bar PDC
    /// follow live module state (window size, oversampling, ...).
    latency_view: gui::state::LatencyView,
}

impl Default for AkiFx {
    fn default() -> Self {
        let params = Arc::new(AkiFxParams::default());
        let chain = create_default_chain(&params);
        Self {
            params,
            chain,
            mono_scratch_l: Vec::with_capacity(FALLBACK_MAX_BLOCK_SIZE),
            mono_scratch_r: Vec::with_capacity(FALLBACK_MAX_BLOCK_SIZE),
            reported_latency: 0,
            prev_global_bypass: false,
            events_scratch: Vec::with_capacity(PREALLOCATED_MIDI_EVENTS),
            peak_l: Arc::new(AtomicF32::new(0.0)),
            peak_r: Arc::new(AtomicF32::new(0.0)),
            latency_view: gui::state::new_latency_view(),
        }
    }
}

// ── nih-plug Plugin implementation ──────────────────────────────────────────

impl Plugin for AkiFx {
    const NAME: &'static str = "AkiFX";
    const VENDOR: &'static str = "Akiro";
    const URL: &'static str = "https://github.com/AkiroMusic/AkiFX";
    const EMAIL: &'static str = "";

    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[
        AudioIOLayout {
            main_input_channels: NonZeroU32::new(2),
            main_output_channels: NonZeroU32::new(2),
            aux_input_ports: &[],
            aux_output_ports: &[],
            names: PortNames::const_default(),
        },
        AudioIOLayout {
            main_input_channels: NonZeroU32::new(1),
            main_output_channels: NonZeroU32::new(1),
            ..AudioIOLayout::const_default()
        },
    ];

    const MIDI_INPUT: MidiConfig = MidiConfig::MidiCCs;
    const MIDI_OUTPUT: MidiConfig = MidiConfig::MidiCCs;
    const SAMPLE_ACCURATE_AUTOMATION: bool = true;

    type SysExMessage = ();
    type BackgroundTask = ();

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn editor(&mut self, _async_executor: AsyncExecutor<Self>) -> Option<Box<dyn Editor>> {
        // Latencies are read from the live modules (which `initialize()` has
        // already configured) instead of a hand-maintained static table.
        let mut entries = gui::state::build_ui_entries_with_latency(
            &self.params,
            self.chain.modules(),
            self.latency_view.clone(),
        );
        // CRITICAL: share the live modules' bypass flags with the GUI so rack
        // power toggles actually gate audio processing (Oracle-found bug:
        // build_ui_entries otherwise creates orphan flags).
        gui::state::wire_bypass_flags(&mut entries, self.chain.modules());
        let spectrum_view = self
            .chain
            .modules()
            .iter()
            .find_map(|m| m.spectrum_view());
        let (peak_l, peak_r) = self.peak_meters();
        gui::create_editor(
            self.params.clone(),
            entries,
            self.chain.order().clone(),
            peak_l,
            peak_r,
            spectrum_view,
        )
    }

    fn initialize(
        &mut self,
        _audio_layout: &AudioIOLayout,
        buffer_config: &BufferConfig,
        context: &mut impl InitContext<Self>,
    ) -> bool {
        self.chain
            .initialize_all(buffer_config.sample_rate, buffer_config.max_buffer_size as usize);

        // Validate and apply the persisted module order.
        let persisted = self.params.module_order.lock().clone();
        if is_valid_permutation(&persisted, self.chain.len()) {
            self.chain.set_order(persisted);
        }
        // Invalid or missing order leaves the chain at identity (set in new()).

        // Apply the persisted per-module enabled state (all-off on a fresh
        // load). nih-plug deserializes state before calling initialize(), so
        // this runs after a state restore as well.
        let enabled = self.params.module_enabled.lock().clone();
        if enabled.len() == self.chain.len() {
            for (module, &is_enabled) in
                self.chain.modules_mut().iter_mut().zip(enabled.iter())
            {
                module
                    .bypass_flag()
                    .store(!is_enabled, std::sync::atomic::Ordering::SeqCst);
            }
        }
        // Resync chain's bypass-edge tracker with the applied flags.
        self.chain.sync_bypass_state();

        // Pre-allocate the per-plugin scratch buffers for the host's maximum
        // block size so the audio thread never grows them in steady state.
        let max_block = (buffer_config.max_buffer_size as usize).max(FALLBACK_MAX_BLOCK_SIZE);
        self.mono_scratch_l.resize(max_block, 0.0);
        self.mono_scratch_r.resize(max_block, 0.0);
        if self.events_scratch.capacity() < PREALLOCATED_MIDI_EVENTS {
            self.events_scratch.reserve(PREALLOCATED_MIDI_EVENTS);
        }

        // Sync the global-bypass edge tracker with the restored state so the
        // first block after a state restore is not mistaken for an edge.
        self.prev_global_bypass = self.params.global_bypass.value();

        self.reported_latency = self.chain.latency_samples() as u32;
        context.set_latency_samples(self.reported_latency);
        // Publish the freshly initialized modules' latencies for the GUI
        // (the standalone wrapper opens the editor before initialize()).
        gui::state::write_latency_view(&self.latency_view, self.chain.modules());
        true
    }

    fn reset(&mut self) {
        self.chain.reset_all();
        gui::state::write_latency_view(&self.latency_view, self.chain.modules());
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        let global_bypass = self.params.global_bypass.value();
        self.process_block(buffer, context, global_bypass)
    }

    fn deactivate(&mut self) {}
}

/// The subset of `ProcessContext` used by the audio path, abstracted so the
/// block body can be exercised directly by unit tests (which cannot build a
/// `nih_plug::prelude::Transport` from outside the crate).
trait ProcessIo {
    fn next_event(&mut self) -> Option<NoteEvent<()>>;
    fn send_event(&mut self, event: NoteEvent<()>);
    fn set_latency_samples(&self, samples: u32);
}

impl<P: ProcessContext<AkiFx>> ProcessIo for P {
    fn next_event(&mut self) -> Option<NoteEvent<()>> {
        ProcessContext::next_event(self)
    }
    fn send_event(&mut self, event: NoteEvent<()>) {
        ProcessContext::send_event(self, event)
    }
    fn set_latency_samples(&self, samples: u32) {
        ProcessContext::set_latency_samples(self, samples)
    }
}

impl AkiFx {
    /// Block-processing body shared by [`Plugin::process`] and the unit
    /// tests. `global_bypass` is the value of the `global_bypass` parameter
    /// (passed explicitly so the bypass path can be exercised without a
    /// host able to write parameter values).
    fn process_block<C: ProcessIo>(
        &mut self,
        buffer: &mut Buffer,
        context: &mut C,
        global_bypass: bool,
    ) -> ProcessStatus {
        // Keep the host's latency report in sync regardless of global bypass:
        // modules can be toggled or reconfigured (oversampling, window size)
        // while the plugin is globally bypassed, and DAWs compensate delay
        // based on this value. Running this before the bypass early-return
        // means the host's PDC is already correct when bypass is released.
        let latency = self.chain.latency_samples() as u32;
        if latency != self.reported_latency {
            self.reported_latency = latency;
            context.set_latency_samples(latency);
        }
        // Keep the GUI's per-module live latency view current (allocation-
        // free atomics; covers window-size / oversampling changes).
        gui::state::write_latency_view(&self.latency_view, self.chain.modules());

        // Collect all MIDI input events for the block and forward them to the
        // host verbatim (transparent MIDI passthrough: the plugin declares
        // MIDI_OUTPUT = MidiCCs, so a downstream instrument / MIDI monitor
        // must receive everything the host sent here). The same events are
        // broadcast to the chain's enabled modules, which consume what they
        // understand (Sine Generator notes/pressure, Buffr Glitch notes and
        // per-note volume). The buffer is reused; it only grows if a host
        // sends more than the pre-allocated event count in a single block.
        let note_events = &mut self.events_scratch;
        note_events.clear();
        while let Some(event) = context.next_event() {
            // Forward channel/performance events unchanged. Host modulation
            // bookkeeping events (PolyModulation / MonoAutomation /
            // VoiceTerminated) are chain-internal and are not echoed back.
            // Module-generated events are drained separately below and are
            // never duplicated here.
            if is_passthrough_event(&event) {
                context.send_event(event);
            }
            note_events.push(event);
        }

        if global_bypass {
            // Global bypass: the whole chain is skipped, leaving the buffer
            // untouched (bit-identical passthrough). Input MIDI events were
            // still consumed and forwarded above, and modules' pending output
            // events are drained below so nothing stalls downstream.
            //
            // Leaving global bypass is a reset edge: stale module buffers
            // must not replay audio from before the bypass. `prev_global_bypass`
            // is updated at the end of both paths.
            self.prev_global_bypass = true;
            self.update_peak_meters(buffer);
            self.forward_module_output_events(context);
            return ProcessStatus::Normal;
        }

        if self.prev_global_bypass {
            // true → false: clear all module delay lines / STFT rings before
            // processing resumes.
            self.chain.reset_all();
        }
        self.prev_global_bypass = false;

        // nih-plug Buffer::as_slice() returns &mut [&mut [f32]] — one slice per channel,
        // each slice containing all samples for that channel.
        // Use split_first_mut to safely obtain separate mutable references to channels 0 and 1.
        let channels = buffer.as_slice();
        if channels.len() >= 2 {
            let (first, rest) = channels.split_first_mut().unwrap();
            let (second, _) = rest.split_first_mut().unwrap();
            self.chain
                .process_with_midi(first, second, note_events);
        } else if channels.len() == 1 {
            // Mono: reuse pre-allocated scratch (sized in initialize() for the
            // host's max_buffer_size; the resize below only runs if the host
            // violates that contract — a fallback to avoid panicking in the
            // audio callback).
            let len = channels[0].len();
            if self.mono_scratch_l.len() < len {
                self.mono_scratch_l.resize(len, 0.0);
                self.mono_scratch_r.resize(len, 0.0);
            }
            self.mono_scratch_l[..len].copy_from_slice(channels[0]);
            self.mono_scratch_r[..len].copy_from_slice(channels[0]);
            self.chain
                .process_with_midi(&mut self.mono_scratch_l[..len], &mut self.mono_scratch_r[..len], note_events);
            channels[0].copy_from_slice(&self.mono_scratch_l[..len]);
        }

        self.update_peak_meters(buffer);
        self.forward_module_output_events(context);

        ProcessStatus::Normal
    }

    /// Drain any output MIDI events modules produced during the last block
    /// and forward them to the host. Currently no module overrides
    /// `take_output_midi`, so this is a no-op; it is kept so event-producing
    /// modules remain wired to the host.
    fn forward_module_output_events<C: ProcessIo>(&mut self, context: &mut C) {
        for module in self.chain.modules_mut().iter_mut() {
            let events = module.take_output_midi();
            for event in events {
                context.send_event(event);
            }
        }
    }

    /// Publish the buffer's per-channel peak to the GUI meter atomics.
    fn update_peak_meters(&self, buffer: &Buffer) {
        let channels = buffer.as_slice_immutable();
        let mut peak_l = 0.0f32;
        let mut peak_r = 0.0f32;
        if channels.len() >= 2 {
            for &s in channels[0].iter() {
                peak_l = peak_l.max(s.abs());
            }
            for &s in channels[1].iter() {
                peak_r = peak_r.max(s.abs());
            }
        } else if let Some(ch) = channels.first() {
            for &s in ch.iter() {
                peak_l = peak_l.max(s.abs());
            }
            peak_r = peak_l;
        }
        self.peak_l.store(peak_l, Ordering::Relaxed);
        self.peak_r.store(peak_r, Ordering::Relaxed);
    }

    /// Meter handles for the editor.
    pub fn peak_meters(&self) -> (Arc<AtomicF32>, Arc<AtomicF32>) {
        (self.peak_l.clone(), self.peak_r.clone())
    }
}

// ── CLAP / VST3 exports ────────────────────────────────────────────────────

impl ClapPlugin for AkiFx {
    const CLAP_ID: &'static str = "com.akiro.akifx";
    const CLAP_DESCRIPTION: Option<&'static str> =
        Some("All-in-one FX suite integrating SpectralSuite & NIH-plug plugins");
    const CLAP_MANUAL_URL: Option<&'static str> = Some(Self::URL);
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[
        ClapFeature::AudioEffect,
        ClapFeature::Stereo,
        ClapFeature::Mono,
        ClapFeature::Utility,
    ];
}

impl Vst3Plugin for AkiFx {
    const VST3_CLASS_ID: [u8; 16] = *b"AkiFX00000000001";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Fx, Vst3SubCategory::Tools];
}

nih_export_clap!(AkiFx);
nih_export_vst3!(AkiFx);

// ── Helpers ─────────────────────────────────────────────────────────────────

/// MIDI passthrough policy: which host input events are forwarded verbatim
/// to the plugin's MIDI output. Notes, pressure, per-note expressions, CC,
/// pitch bend, channel pressure and program change are transparent; host-side
/// modulation/voice bookkeeping events are not echoed back.
fn is_passthrough_event(event: &NoteEvent<()>) -> bool {
    matches!(
        event,
        NoteEvent::NoteOn { .. }
            | NoteEvent::NoteOff { .. }
            | NoteEvent::Choke { .. }
            | NoteEvent::PolyPressure { .. }
            | NoteEvent::PolyVolume { .. }
            | NoteEvent::PolyPan { .. }
            | NoteEvent::PolyTuning { .. }
            | NoteEvent::PolyVibrato { .. }
            | NoteEvent::PolyExpression { .. }
            | NoteEvent::PolyBrightness { .. }
            | NoteEvent::MidiChannelPressure { .. }
            | NoteEvent::MidiPitchBend { .. }
            | NoteEvent::MidiCC { .. }
            | NoteEvent::MidiProgramChange { .. }
    )
}

/// Validate that `order` is a permutation of `0..len` (each index appears
/// exactly once, no out-of-bounds values).
fn is_valid_permutation(order: &[usize], len: usize) -> bool {
    if order.len() != len {
        return false;
    }
    let mut seen = vec![false; len];
    for &idx in order {
        if idx >= len || seen[idx] {
            return false;
        }
        seen[idx] = true;
    }
    true
}

// ── Test-only allocation counter ────────────────────────────────────────────

/// Allocation-counting global allocator for the unit-test binary.
///
/// Tracks allocations made on the current thread while
/// [`count_allocations`] is active, so steady-state audio-thread paths can be
/// asserted allocation-free without relying on nih-plug's
/// `assert_process_allocs` feature (which only works inside the wrapper's
/// process callback). Other test threads are unaffected.
#[cfg(test)]
pub(crate) mod test_alloc {
    use std::alloc::{GlobalAlloc, Layout, System};
    use std::cell::Cell;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct CountingAlloc;

    thread_local! {
        static TRACKING: Cell<bool> = const { Cell::new(false) };
    }

    static ALLOCATIONS: AtomicUsize = AtomicUsize::new(0);

    #[inline]
    fn note_alloc() {
        let _ = TRACKING.try_with(|t| {
            if t.get() {
                ALLOCATIONS.fetch_add(1, Ordering::Relaxed);
            }
        });
    }

    unsafe impl GlobalAlloc for CountingAlloc {
        unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
            note_alloc();
            unsafe { System.alloc(layout) }
        }

        unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
            note_alloc();
            unsafe { System.alloc_zeroed(layout) }
        }

        unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
            unsafe { System.dealloc(ptr, layout) }
        }

        unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
            note_alloc();
            unsafe { System.realloc(ptr, layout, new_size) }
        }
    }

    #[global_allocator]
    static GLOBAL: CountingAlloc = CountingAlloc;

    /// Run `f` on the current thread while counting its heap allocations
    /// (`alloc` / `alloc_zeroed` / `realloc`). Returns the result and the
    /// number of allocations performed during `f`.
    pub(crate) fn count_allocations<T>(f: impl FnOnce() -> T) -> (T, usize) {
        struct Reset;
        impl Drop for Reset {
            fn drop(&mut self) {
                let _ = TRACKING.try_with(|t| t.set(false));
            }
        }

        ALLOCATIONS.store(0, Ordering::SeqCst);
        let _ = TRACKING.try_with(|t| t.set(true));
        let guard = Reset;
        let result = f();
        drop(guard);
        (result, ALLOCATIONS.load(Ordering::SeqCst))
    }
}

#[cfg(test)]
mod registry_tests {
    use super::*;

    /// The static tables and the live chain must agree on the module set.
    #[test]
    fn registry_tables_match_chain() {
        let params = AkiFxParams::default();
        let chain = create_default_chain(&params);

        assert_eq!(MODULE_COUNT, 11);
        assert_eq!(MODULE_NAMES.len(), MODULE_COUNT);
        assert_eq!(MODULE_PREFIXES.len(), MODULE_COUNT);
        assert_eq!(chain.len(), MODULE_COUNT);
        for (i, module) in chain.modules().iter().enumerate() {
            assert_eq!(module.name(), MODULE_NAMES[i], "module {i} name");
        }
    }

    /// Typed parameter access by index resolves every module.
    #[test]
    fn params_for_module_covers_all() {
        let params = AkiFxParams::default();
        for idx in 0..MODULE_COUNT {
            assert!(
                params_for_module(&params, idx).is_some(),
                "params_for_module({idx}) must resolve"
            );
        }
        assert!(params_for_module(&params, MODULE_COUNT).is_none());
    }
}

// ── Processor tests: MIDI passthrough, PDC under bypass, bypass resets ──────

#[cfg(test)]
mod processor_tests {
    use super::*;
    use std::collections::VecDeque;
    use std::sync::atomic::AtomicUsize;

    /// Deferred-capacity `ProcessIo` fake: `set_latency_samples` takes `&self`
    /// so the reported values live behind an atomic.
    struct TestIo {
        events: VecDeque<NoteEvent<()>>,
        sent: Vec<NoteEvent<()>>,
        latency_calls: AtomicUsize,
        last_latency: AtomicUsize,
    }

    impl TestIo {
        fn new(events: Vec<NoteEvent<()>>) -> Self {
            Self {
                events: events.into(),
                sent: Vec::new(),
                latency_calls: AtomicUsize::new(0),
                last_latency: AtomicUsize::new(0),
            }
        }

        /// Refill the pending input queue without allocating (the queue keeps
        /// its capacity across blocks, like a real host's event list).
        fn refill_no_alloc(&mut self, events: &[NoteEvent<()>]) {
            self.events.clear();
            self.events.extend(events.iter().copied());
            self.sent.clear();
        }

        /// Pre-reserve the recorder buffers so the measured region does not
        /// count the test harness's own bookkeeping allocations.
        fn reserve_for_measurement(&mut self, event_count: usize) {
            self.events.reserve(event_count);
            self.sent.reserve(event_count);
        }
    }

    impl ProcessIo for TestIo {
        fn next_event(&mut self) -> Option<NoteEvent<()>> {
            self.events.pop_front()
        }
        fn send_event(&mut self, event: NoteEvent<()>) {
            self.sent.push(event);
        }
        fn set_latency_samples(&self, samples: u32) {
            self.latency_calls.fetch_add(1, Ordering::SeqCst);
            self.last_latency.store(samples as usize, Ordering::SeqCst);
        }
    }

    /// Simple `InitContext` for calling `AkiFx::initialize`.
    struct TestInitContext {
        latency: std::cell::Cell<u32>,
    }

    impl InitContext<AkiFx> for TestInitContext {
        fn plugin_api(&self) -> PluginApi {
            PluginApi::Standalone
        }
        fn execute(&self, _: <AkiFx as Plugin>::BackgroundTask) {}
        fn set_latency_samples(&self, samples: u32) {
            self.latency.set(samples);
        }
        fn set_current_voice_capacity(&self, _: u32) {}
    }

    fn buffer_config(max_buffer_size: u32) -> BufferConfig {
        BufferConfig {
            sample_rate: 44100.0,
            min_buffer_size: None,
            max_buffer_size,
            process_mode: ProcessMode::Realtime,
        }
    }

    fn initialized_plugin(max_block: usize) -> (AkiFx, u32) {
        let mut plugin = AkiFx::default();
        let mut ctx = TestInitContext {
            latency: std::cell::Cell::new(0),
        };
        let layout = AkiFx::AUDIO_IO_LAYOUTS[0];
        assert!(plugin.initialize(&layout, &buffer_config(max_block as u32), &mut ctx));
        (plugin, ctx.latency.get())
    }

    fn make_buffer(channels: &mut [Vec<f32>]) -> Buffer<'static> {
        let mut buffer = Buffer::default();
        let ptrs: Vec<*mut [f32]> = channels
            .iter_mut()
            .map(|c| c.as_mut_slice() as *mut [f32])
            .collect();
        let len = channels.first().map_or(0, |c| c.len());
        // SAFETY: every test keeps `channels` alive while it uses `buffer`.
        unsafe {
            buffer.set_slices(len, |slices| {
                slices.clear();
                slices.extend(ptrs.into_iter().map(|p| &mut *p));
            });
        }
        buffer
    }

    fn note_on(note: u8, timing: u32) -> NoteEvent<()> {
        NoteEvent::NoteOn {
            timing,
            voice_id: None,
            channel: 0,
            note,
            velocity: 0.8,
        }
    }

    fn cc(cc: u8, value: f32, timing: u32) -> NoteEvent<()> {
        NoteEvent::MidiCC {
            timing,
            channel: 0,
            cc,
            value,
        }
    }

    fn pitch_bend(value: f32, timing: u32) -> NoteEvent<()> {
        NoteEvent::MidiPitchBend {
            timing,
            channel: 0,
            value,
        }
    }

    /// Passthrough policy: channel/performance events pass, host bookkeeping
    /// events do not.
    #[test]
    fn passthrough_event_policy() {
        assert!(is_passthrough_event(&note_on(60, 0)));
        assert!(is_passthrough_event(&cc(74, 0.5, 0)));
        assert!(is_passthrough_event(&pitch_bend(0.5, 0)));
        assert!(is_passthrough_event(&NoteEvent::NoteOff {
            timing: 0,
            voice_id: None,
            channel: 0,
            note: 60,
            velocity: 0.0,
        }));
        assert!(is_passthrough_event(&NoteEvent::PolyPressure {
            timing: 0,
            voice_id: None,
            channel: 0,
            note: 60,
            pressure: 0.5,
        }));
        assert!(is_passthrough_event(&NoteEvent::PolyVolume {
            timing: 0,
            voice_id: None,
            channel: 0,
            note: 60,
            gain: 0.5,
        }));
        assert!(is_passthrough_event(&NoteEvent::MidiChannelPressure {
            timing: 0,
            channel: 0,
            pressure: 0.5,
        }));
        assert!(!is_passthrough_event(&NoteEvent::PolyModulation {
            timing: 0,
            voice_id: 0,
            poly_modulation_id: 0,
            normalized_offset: 0.0,
        }));
        assert!(!is_passthrough_event(&NoteEvent::VoiceTerminated {
            timing: 0,
            voice_id: None,
            channel: 0,
            note: 60,
        }));
    }

    /// Every incoming event is forwarded verbatim to the plugin output (in
    /// order, once) — the MIDI passthrough contract — and audio stays
    /// bit-identical for a bypassed chain.
    #[test]
    fn process_forwards_all_input_midi_events() {
        let (mut plugin, _) = initialized_plugin(512);
        let events = vec![
            note_on(60, 0),
            cc(74, 0.25, 10),
            pitch_bend(0.75, 20),
            NoteEvent::NoteOff {
                timing: 30,
                voice_id: None,
                channel: 0,
                note: 60,
                velocity: 0.0,
            },
        ];
        let mut io = TestIo::new(events.clone());
        let mut channels = vec![vec![0.1f32; 512], vec![-0.1f32; 512]];
        let before = channels.clone();
        let mut buffer = make_buffer(&mut channels);
        let _ = plugin.process_block(&mut buffer, &mut io, false);
        drop(buffer);

        assert_eq!(io.sent, events, "all input MIDI events must be forwarded once, verbatim");
        assert_eq!(channels, before, "bypassed chain must stay bit-identical");
    }

    /// Global bypass likewise forwards input MIDI events (and leaves audio
    /// untouched) — nothing stalls downstream while bypassed.
    #[test]
    fn global_bypass_forwards_midi_and_keeps_audio_identical() {
        let (mut plugin, _) = initialized_plugin(512);
        let events = vec![note_on(62, 0), cc(1, 0.5, 5)];
        let mut io = TestIo::new(events.clone());
        let mut channels = vec![vec![0.25f32; 512], vec![0.5f32; 512]];
        let before = channels.clone();
        let mut buffer = make_buffer(&mut channels);
        let _ = plugin.process_block(&mut buffer, &mut io, true);
        drop(buffer);
        assert_eq!(io.sent, events, "global bypass must forward input MIDI");
        assert_eq!(channels, before, "global bypass must not touch audio");
    }

    /// PDC stays in sync while globally bypassed: toggling a latency-bearing
    /// module must report the new latency even though the chain is skipped.
    #[test]
    fn latency_is_reported_while_globally_bypassed() {
        let (mut plugin, initial) = initialized_plugin(512);
        // Default: all modules bypassed → latency 0.
        assert_eq!(initial, 0, "all modules bypassed at init → 0 latency");

        // Enable Spectral Gate (module index 3) while global bypass is on.
        plugin.chain.modules_mut()[3]
            .bypass_flag()
            .store(false, Ordering::SeqCst);
        let mut io = TestIo::new(vec![]);
        let mut channels = vec![vec![0.0f32; 512], vec![0.0f32; 512]];
        let mut buffer = make_buffer(&mut channels);
        let _ = plugin.process_block(&mut buffer, &mut io, true);
        drop(buffer);
        assert_eq!(
            io.last_latency.load(Ordering::SeqCst),
            2048,
            "latency change must be reported even under global bypass"
        );
        assert_eq!(io.latency_calls.load(Ordering::SeqCst), 1);
    }

    /// Leaving global bypass resets module state: a Spectral Gate that was
    /// processing a loud tone before the bypass must not replay its stale
    /// overlap-add buffers when the bypass is released into silence.
    #[test]
    fn global_bypass_exit_resets_module_state() {
        let (mut plugin, _) = initialized_plugin(512);
        plugin.chain.modules_mut()[3]
            .bypass_flag()
            .store(false, Ordering::SeqCst);
        plugin.chain.initialize_all(44100.0, 512);

        let tone: Vec<f32> = (0..512)
            .map(|i| (i as f32 * 0.07).sin() * 0.5)
            .collect();

        // 1) Process the tone through the enabled Spectral Gate (buffers fill).
        let mut channels = vec![tone.clone(), tone.clone()];
        let mut io = TestIo::new(vec![]);
        let mut buffer = make_buffer(&mut channels);
        for _ in 0..10 {
            for ch in channels.iter_mut() {
                ch.copy_from_slice(&tone);
            }
            let _ = plugin.process_block(&mut buffer, &mut io, false);
        }
        drop(buffer);

        // 2) Global bypass for one block.
        let mut channels = vec![tone.clone(), tone.clone()];
        let mut io = TestIo::new(vec![]);
        let mut buffer = make_buffer(&mut channels);
        let _ = plugin.process_block(&mut buffer, &mut io, true);
        drop(buffer);

        // 3) Exit global bypass and feed silence: the first 8 blocks must be
        //    silent (stale OLA rings were reset).
        let mut peak = 0.0f32;
        let mut channels = vec![vec![0.0f32; 512], vec![0.0f32; 512]];
        let mut io = TestIo::new(vec![]);
        let mut buffer = make_buffer(&mut channels);
        for _ in 0..8 {
            for ch in channels.iter_mut() {
                ch.fill(0.0);
            }
            let _ = plugin.process_block(&mut buffer, &mut io, false);
            for ch in channels.iter() {
                for &s in ch.iter() {
                    peak = peak.max(s.abs());
                }
            }
        }
        drop(buffer);
        assert!(
            peak < 1e-4,
            "after leaving global bypass into silence, output must be silent (peak {peak})"
        );
    }

    /// Mono fallback path + pre-allocated buffers: steady-state processing
    /// (mono and stereo, with MIDI) performs zero heap allocations.
    #[test]
    fn steady_state_processing_has_zero_allocations() {
        let (mut plugin, _) = initialized_plugin(512);
        // Enable every module so all paths (STFT, SC, Soft Vacuum, ...) run.
        for (idx, module) in plugin.chain.modules_mut().iter_mut().enumerate() {
            module
                .bypass_flag()
                .store(idx == 0, Ordering::SeqCst); // skip Sine Generator
        }
        plugin.chain.initialize_all(44100.0, 512);
        plugin.chain.reset_all();

        let events = vec![note_on(60, 0), cc(74, 0.4, 100), pitch_bend(0.3, 200)];
        let mut io = TestIo::new(events.clone());
        let mut stereo = vec![vec![0.1f32; 512], vec![-0.1f32; 512]];
        let mut mono = vec![vec![0.1f32; 512]];
        let mut stereo_buf = make_buffer(&mut stereo);
        let mut mono_buf = make_buffer(&mut mono);

        // Warm-up block (first-time-only work is not steady state).
        let _ = plugin.process_block(&mut stereo_buf, &mut io, false);

        // Pre-reserve the test harness's own queues so only the plugin's
        // allocations are counted in the measured region.
        io.reserve_for_measurement(events.len() * 2);

        let (_, allocs) = test_alloc::count_allocations(|| {
            for i in 0..40 {
                for ch in stereo.iter_mut() {
                    for (j, s) in ch.iter_mut().enumerate() {
                        *s = ((i * 512 + j) as f32 * 0.01).sin() * 0.2;
                    }
                }
                io.refill_no_alloc(&events);
                let _ = plugin.process_block(&mut stereo_buf, &mut io, false);
                // Mono path every 4th block.
                if i % 4 == 0 {
                    for ch in mono.iter_mut() {
                        for (j, s) in ch.iter_mut().enumerate() {
                            *s = ((i * 512 + j) as f32 * 0.01).cos() * 0.2;
                        }
                    }
                    io.refill_no_alloc(&events);
                    let _ = plugin.process_block(&mut mono_buf, &mut io, false);
                }
            }
        });
        drop(stereo_buf);
        drop(mono_buf);
        assert_eq!(allocs, 0, "steady-state process_block must not allocate");
    }
}
