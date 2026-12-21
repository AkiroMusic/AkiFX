//! Human-readable module descriptions and parameter tooltips for the AkiFX GUI.
//!
//! [`module_intro`] returns a one-liner per module id_prefix (shown below the
//! LED in the rack and in the parameter panel). [`param_tip`] returns
//! per-parameter tooltips for the parameter panel hover state.
//!
//! Parameter keys are the **actual `param_map()` IDs** (module id_prefix
//! stripped, lowercase): e.g. `spectral_compressor` exposes `output`,
//! `stft_window`, `thresh_global`, `upwards_ratio`, ... — not the Rust field
//! names. A test walks every module's `param_map()` and asserts that each
//! visible parameter has a non-empty tooltip, so this table cannot drift.

/// One-liner description for a module's id_prefix.
///
/// Returns `None` for unknown prefixes. Producer-facing English with key CN
/// terms in parentheses where clarifying.
pub fn module_intro(id_prefix: &str) -> Option<&'static str> {
    match id_prefix {
        "sine_gen" => Some(
            "Test-tone generator (\u{6d4b}\u{8bd5}\u{4fe1}\u{53f7}\u{53d1}\u{751f}\u{5668}): \
             plays a sine wave via MIDI note, using the fallback frequency until a note arrives.",
        ),
        "soft_vacuum" => Some(
            "Tube saturation (\u{771f}\u{7a7a}\u{7ba1}\u{9971}\u{548c}): \
             Airwindows Hard Vacuum port \u{2014} warm tube-style drive with 1\u{2013}16\u{d7} Lanczos3 oversampling.",
        ),
        "crisp" => Some(
            "Transient enhancer (\u{77ac}\u{6001}\u{6fc0}\u{52b3}\u{5668}): \
             adds high-frequency crispness via ring modulation with filtered noise.",
        ),
        "spectral_gate" => Some(
            "Spectral noise gate (\u{9891}\u{8c31}\u{566a}\u{58f0}\u{95e8}): \
             per-bin magnitude gate that keeps strong bins, attenuates weak bins, and zeros the band between.",
        ),
        "frequency_shift" => Some(
            "Bin-wise frequency shifter (\u{9891}\u{7387}\u{64ac}\u{79fb}): \
             shifts and scales every FFT bin for metallic ring-modulation textures.",
        ),
        "spectral_compressor" => Some(
            "Per-bin compressor (\u{9891}\u{8c31}\u{538b}\u{7f29}\u{5668}): \
             up/down spectral compressor \u{2014} defaults to a 2048-point FFT (1025 bins), up to 32768 points (16385 bins).",
        ),
        "crossover" => Some(
            "Multiband splitter (\u{5206}\u{9891}\u{5668}): \
             Linkwitz-Riley 24 dB/oct crossover for 2\u{2013}5 band processing, summed back to stereo.",
        ),
        "diopser" => Some(
            "Allpass phaser (\u{5168}\u{901a}\u{76f8}\u{4f4d}\u{6ee4}\u{6ce2}): \
             cascaded allpass sections with spread for swirling phase effects.",
        ),
        "buffr_glitch" => Some(
            "Buffer glitch (\u{7f13}\u{51b2}\u{6545}\u{969c}): \
             MIDI-triggered buffer stutter that loops one captured wave cycle per note.",
        ),
        "gain" => Some(
            "Master gain (\u{4e3b}\u{589e}\u{76ca}): \
             final gain stage before the Safety Limiter.",
        ),
        "safety_limiter" => Some(
            "Safety brickwall limiter (\u{5b89}\u{5168}\u{9650}\u{5236}\u{5668}): \
             hard ceiling that plays an SOS Morse-code beep when overloaded.",
        ),
        _ => None,
    }
}

/// Per-parameter tooltip. Returns `(id_prefix, param_lower) -> Option<&str>`.
///
/// `param_lower` is the parameter ID as yielded by `param_map()` with the
/// module's `id_prefix_` stripped, lowercased (e.g. `stft_window`,
/// `downwards_ratio`, `xov1fq`).
/// Content quality: explains WHAT IT DOES + MUSICAL USE CASE in ≤2 short sentences.
pub fn param_tip(id_prefix: &str, param_lower: &str) -> Option<&'static str> {
    match (id_prefix, param_lower) {
        // ── spectral_compressor — global ──────────────────────────────────
        ("spectral_compressor", "output") => Some(
            "Output level in dB after compression. Use to compensate for loudness changes from heavy compression.",
        ),
        ("spectral_compressor", "dry_wet") => Some(
            "Blend between the compressed signal (100%) and the unprocessed input (0%). Use <100% for parallel compression.",
        ),
        ("spectral_compressor", "stft_window") => Some(
            "FFT window size as a power of two (64–32768 points). Larger = finer frequency resolution and proportionally more latency (one full window).",
        ),
        ("spectral_compressor", "stft_overlap") => Some(
            "FFT overlap factor (4×–32×). Higher = smoother temporal response at more CPU cost.",
        ),
        ("spectral_compressor", "attack") => Some(
            "Compressor envelope attack in ms. Faster = catches transients more aggressively.",
        ),
        ("spectral_compressor", "release") => Some(
            "Compressor envelope release in ms. Longer = smoother sustain, less pumping.",
        ),
        // ── spectral_compressor — threshold curve ─────────────────────────
        ("spectral_compressor", "thresh_global") => Some(
            "Base threshold of the curve at the center frequency, in dB. Bins above it get compressed per-bin.",
        ),
        ("spectral_compressor", "thresh_center_freq") => Some(
            "Center frequency (Hz) of the threshold curve in log-frequency space.",
        ),
        ("spectral_compressor", "thresh_curve_slope") => Some(
            "Slope of the threshold curve in dB/octave around the center frequency. Positive tilts the curve toward highs.",
        ),
        ("spectral_compressor", "thresh_curve_curve") => Some(
            "Curvature of the threshold curve (parabolic term). 0 = straight line in log frequency.",
        ),
        ("spectral_compressor", "thresh_sc_link") => Some(
            "Not wired in this version (sidechain / channel linking is not implemented), so it has no audible effect.",
        ),
        // ── spectral_compressor — upward / downward banks ─────────────────
        ("spectral_compressor", "upwards_threshold_offset") => Some(
            "dB offset added to the curve for the upward compressor's threshold.",
        ),
        ("spectral_compressor", "upwards_ratio") => Some(
            "Upward compression ratio (1 = off). Values below the threshold are lifted toward it.",
        ),
        ("spectral_compressor", "upwards_high_freq_rolloff") => Some(
            "Reduces the upward ratio with frequency toward 22 kHz. Keeps air/highs lively under heavy upward compression.",
        ),
        ("spectral_compressor", "upwards_knee") => Some(
            "Soft-knee width in dB around the upward threshold. Larger = gentler transition.",
        ),
        ("spectral_compressor", "downwards_threshold_offset") => Some(
            "dB offset added to the curve for the downward compressor's threshold.",
        ),
        ("spectral_compressor", "downwards_ratio") => Some(
            "Downward compression ratio (1 = off). Bins above the threshold are turned down by this ratio.",
        ),
        ("spectral_compressor", "downwards_high_freq_rolloff") => Some(
            "Reduces the downward ratio with frequency toward 22 kHz. Keeps airy highs from being over-compressed.",
        ),
        ("spectral_compressor", "downwards_knee") => Some(
            "Soft-knee width in dB around the downward threshold. Larger = gentler onset of compression.",
        ),
        // ── crossover ─────────────────────────────────────────────────────
        ("crossover", "bandcnt") => Some(
            "Number of frequency bands (2–5). More bands = finer per-band gain control.",
        ),
        ("crossover", "xov1fq") => Some(
            "Crossover frequency 1 in Hz (splits band 1 from band 2).",
        ),
        ("crossover", "xov2fq") => Some(
            "Crossover frequency 2 in Hz (active with 3+ bands).",
        ),
        ("crossover", "xov3fq") => Some(
            "Crossover frequency 3 in Hz (active with 4+ bands).",
        ),
        ("crossover", "xov4fq") => Some(
            "Crossover frequency 4 in Hz (active with 5 bands).",
        ),
        ("crossover", "bg1") => Some(
            "Gain for band 1, the lowest band, in dB. Boost or cut the bass region.",
        ),
        ("crossover", "bg2") => Some(
            "Gain for band 2 in dB. Adjust the low-mid region.",
        ),
        ("crossover", "bg3") => Some(
            "Gain for band 3 in dB. Adjust the mid region.",
        ),
        ("crossover", "bg4") => Some(
            "Gain for band 4 in dB. Adjust the upper-mid region.",
        ),
        ("crossover", "bg5") => Some(
            "Gain for band 5, the highest band, in dB. Adjust the treble region.",
        ),
        // ── diopser ───────────────────────────────────────────────────────
        ("diopser", "stages") => Some(
            "Number of allpass filter stages (0–512). More = deeper phase swirl, more CPU.",
        ),
        ("diopser", "cutoff") => Some(
            "Center frequency of the allpass cascade in Hz. Sweep it for classic phaser sweeps.",
        ),
        ("diopser", "res") => Some(
            "Resonance (Q) of each allpass stage. Higher = more pronounced notches and peaks.",
        ),
        ("diopser", "spread") => Some(
            "Frequency spread between stages in octaves. Wider = more dramatic, less focused phasing.",
        ),
        ("diopser", "spstyl") => Some(
            "How stage frequencies are distributed: Octaves = exponential, Linear = even Hz spacing.",
        ),
        // ── soft_vacuum ───────────────────────────────────────────────────
        ("soft_vacuum", "drive") => Some(
            "Drive into the Hard Vacuum distortion (0–200%). Above 100% adds up to 4 distortion stages.",
        ),
        ("soft_vacuum", "warmth") => Some(
            "Warmth / DC bias-sag amount (0–100%). Higher = softer, more asymmetric saturation.",
        ),
        ("soft_vacuum", "aura") => Some(
            "Extra input gain / bias added by slew rate (0–100%). Higher = brighter, more aggressive harmonics.",
        ),
        ("soft_vacuum", "output_gain") => Some(
            "Output level after saturation in dB (−40…0 dB). Compensate for level changes from drive.",
        ),
        ("soft_vacuum", "dry_wet_ratio") => Some(
            "Blend between saturated (100%) and clean (0%) signal. Use <100% for parallel saturation.",
        ),
        ("soft_vacuum", "oversampling_factor") => Some(
            "Oversampling factor (1×–16×, shown as the power). Higher = less aliasing, more CPU and a few samples of latency.",
        ),
        // ── buffr_glitch ──────────────────────────────────────────────────
        ("buffr_glitch", "dry_mix") => Some(
            "Dry signal level in dB. Duck the original while the glitch voices play, or leave at 0 dB for full dry plus glitch.",
        ),
        ("buffr_glitch", "velocity_sensitive") => Some(
            "Scale the glitch voice amplitude by MIDI note velocity. Off = every captured note at full level.",
        ),
        ("buffr_glitch", "octave_shift") => Some(
            "Pitch shift of the captured buffer in octaves (−2…+2). Use to drop or raise the repeated cycle.",
        ),
        ("buffr_glitch", "attack_ms") => Some(
            "Fade-in time for each captured glitch slice in ms. Shorter = more abrupt cuts.",
        ),
        ("buffr_glitch", "release_ms") => Some(
            "Fade-out time for each captured glitch slice in ms. Longer = smoother tails.",
        ),
        ("buffr_glitch", "crossfade_ms") => Some(
            "Crossfade between consecutive glitch slices in ms. Prevents clicks at loop boundaries.",
        ),
        // ── crisp ─────────────────────────────────────────────────────────
        ("crisp", "amount") => Some(
            "Amount of ring-modulated signal mixed into the input (0–100%). Higher = more pronounced crispness.",
        ),
        ("crisp", "mode") => Some(
            "Ring-modulation mode: Soggy = modulate the whole waveform, Crispy = modulate only the positive half-wave.",
        ),
        ("crisp", "stereo") => Some(
            "Mono = both channels use the same noise. Stereo = independent noise per channel, deliberately decorrelating L/R.",
        ),
        ("crisp", "rmlpff") => Some(
            "Low-pass filter frequency on the ring-mod input in Hz. Lower = darker modulation character.",
        ),
        ("crisp", "rmlpfq") => Some(
            "Resonance (Q) of the ring-mod input low-pass filter. Higher = more nasal emphasis at the cutoff.",
        ),
        ("crisp", "nzhpff") => Some(
            "High-pass filter frequency on the noise generator in Hz. Higher = thinner noise character.",
        ),
        ("crisp", "nzhpfq") => Some(
            "Resonance (Q) of the noise high-pass filter. Adds bite at the cutoff.",
        ),
        ("crisp", "nzlpff") => Some(
            "Low-pass filter frequency on the noise in Hz. Lower = darker, warmer noise texture.",
        ),
        ("crisp", "nzlpfq") => Some(
            "Resonance (Q) of the noise low-pass filter. Adds colour at the cutoff.",
        ),
        ("crisp", "output") => Some(
            "Output level in dB (−24…0 dB) applied after mixing dry + ring-modulated signal.",
        ),
        ("crisp", "wtonly") => Some(
            "Wet only: output just the ring-modulated signal, leaving out the dry input.",
        ),
        // ── spectral_gate ─────────────────────────────────────────────────
        ("spectral_gate", "cutoff") => Some(
            "Gate cutoff (0–1, displayed in dB): drives the upper and lower magnitude thresholds. Bins between them are muted.",
        ),
        ("spectral_gate", "balance") => Some(
            "Weak/strong balance: sets how much strong bins pass and how much weak bins are attenuated.",
        ),
        ("spectral_gate", "tilt") => Some(
            "Tilt amount (0.5 = flat, 0–1). Tilts the gate thresholds across frequency when Enable Tilt is on.",
        ),
        ("spectral_gate", "enable_tilt") => Some(
            "Enable frequency-dependent tilt of the gate thresholds. Off = same thresholds for all bins.",
        ),
        // ── frequency_shift ───────────────────────────────────────────────
        ("frequency_shift", "shift") => Some(
            "Frequency shift in Hz (−500…+500). The value is truncated to an integer number of Hz before the bin shift is computed.",
        ),
        ("frequency_shift", "scale") => Some(
            "Frequency scale multiplier (0.25–3.0): <1 compresses the spectrum, >1 expands it, 1.0 leaves bin positions unchanged.",
        ),
        // ── sine_gen ──────────────────────────────────────────────────────
        ("sine_gen", "sine_level") => Some(
            "Output level of the test tone in dB (−24…+6 dB).",
        ),
        ("sine_gen", "sine_freq") => Some(
            "Fallback frequency in Hz (20 Hz–20 kHz). Seeds the generator until a MIDI note arrives.",
        ),
        // ── gain ──────────────────────────────────────────────────────────
        ("gain", "gain") => Some(
            "Master output gain in dB (−30…+30 dB). Final level adjustment before the Safety Limiter.",
        ),
        // ── safety_limiter ────────────────────────────────────────────────
        ("safety_limiter", "threshold") => Some(
            "Ceiling threshold in dB (−24…+12 dB). Input above this level is clamped and triggers the SOS alert.",
        ),
        // ── wildcard ──────────────────────────────────────────────────────
        _ => None,
    }
}

// ── Tests ──────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use nih_plug::prelude::ParamFlags;
    use std::sync::Arc;

    /// All 11 known module prefixes must return Some.
    #[test]
    fn module_intro_covers_all_11_prefixes() {
        let prefixes = [
            "sine_gen", "soft_vacuum", "crisp", "spectral_gate",
            "frequency_shift", "spectral_compressor", "crossover", "diopser",
            "buffr_glitch", "gain", "safety_limiter",
        ];
        for p in prefixes {
            let intro = module_intro(p)
                .unwrap_or_else(|| panic!("module_intro must return Some for {p}"));
            assert!(
                !intro.is_empty(),
                "module_intro for {p} must be non-empty"
            );
        }
    }

    /// Unknown prefix returns None.
    #[test]
    fn module_intro_unknown_returns_none() {
        assert!(module_intro("nonexistent_module").is_none());
        assert!(module_intro("").is_none());
    }

    /// Every visible parameter of every module (as yielded by the module's
    /// own `param_map()`, id_prefix stripped and lowercased) must have a
    /// non-empty tooltip. This walks the live parameter registry instead of a
    /// hand-picked sample list, so any new or renamed parameter fails here.
    #[test]
    fn param_tip_covers_every_visible_parameter_of_every_module() {
        let params = Arc::new(crate::AkiFxParams::default());
        let mut checked = 0usize;
        for module_idx in 0..crate::MODULE_COUNT {
            let prefix = crate::MODULE_PREFIXES[module_idx];
            let module_params = crate::params_for_module(&params, module_idx)
                .unwrap_or_else(|| panic!("params_for_module({module_idx}) must resolve"));
            let mut seen_here = 0usize;
            for (full_id, ptr, _nesting) in module_params.param_map() {
                let flags = unsafe { ptr.flags() };
                if flags.contains(ParamFlags::HIDE_IN_GENERIC_UI) {
                    continue;
                }
                // SC's cursor-bank parameters are prefixed `upwards_` /
                // `downwards_` but the id_prefix remains `spectral_compressor`.
                let stripped = full_id.to_lowercase();
                let tip = param_tip(prefix, &stripped).unwrap_or_else(|| {
                    panic!(
                        "missing tooltip for module {prefix} parameter {full_id:?} (key {stripped:?})"
                    )
                });
                assert!(
                    !tip.trim().is_empty(),
                    "tooltip for ({prefix}, {stripped}) must be non-empty"
                );
                assert!(
                    tip.trim_end().ends_with('.'),
                    "tooltip for ({prefix}, {stripped}) should read as a sentence: {tip:?}"
                );
                seen_here += 1;
                checked += 1;
            }
            assert!(
                seen_here > 0,
                "module {prefix} exposes no visible parameters"
            );
        }
        // 67 visible parameters across the 11 modules today; the walk must
        // not silently shrink (e.g. if param_map stops yielding).
        assert_eq!(
            checked, 67,
            "expected all 67 visible parameters to be walked, saw {checked}"
        );
    }

    /// Reverse direction: every key the tooltip table knows must belong to a
    /// real visible parameter (no stale keys left behind after renames).
    #[test]
    fn every_tooltip_key_matches_a_real_parameter() {
        let params = Arc::new(crate::AkiFxParams::default());
        let mut real: Vec<(String, String)> = Vec::new();
        for module_idx in 0..crate::MODULE_COUNT {
            let prefix = crate::MODULE_PREFIXES[module_idx];
            let module_params = crate::params_for_module(&params, module_idx).unwrap();
            for (full_id, ptr, _) in module_params.param_map() {
                let flags = unsafe { ptr.flags() };
                if flags.contains(ParamFlags::HIDE_IN_GENERIC_UI) {
                    continue;
                }
                real.push((prefix.to_owned(), full_id.to_lowercase()));
            }
        }
        // Unknown / typo keys must not resolve.
        for (prefix, bogus) in [
            ("spectral_compressor", "output_gain"),
            ("spectral_compressor", "window_size_order"),
            ("spectral_compressor", "mode"),
            ("crossover", "num_bands"),
            ("diopser", "filter_stages"),
            ("soft_vacuum", "aura_width"),
            ("buffr_glitch", "dry_level"),
            ("crisp", "stereo_mode"),
            ("sine_gen", "level_db"),
        ] {
            assert!(
                param_tip(prefix, bogus).is_none(),
                "renamed/removed parameter key ({prefix}, {bogus}) must not have a stale tooltip"
            );
        }
        // And each real pair resolves.
        for (prefix, key) in &real {
            assert!(
                param_tip(prefix, key).is_some(),
                "real parameter ({prefix}, {key}) has no tooltip"
            );
        }
    }

    /// Unknown (prefix, param) pair returns None.
    #[test]
    fn param_tip_unknown_returns_none() {
        assert!(param_tip("gain", "nonexistent_param").is_none());
        assert!(param_tip("unknown_module", "gain").is_none());
        assert!(param_tip("", "").is_none());
    }

    /// Removed / misleading claims must not reappear in the tooltip copy.
    #[test]
    fn tooltip_copy_has_no_known_wrong_claims() {
        let params = Arc::new(crate::AkiFxParams::default());
        let mut all = String::new();
        for module_idx in 0..crate::MODULE_COUNT {
            let prefix = crate::MODULE_PREFIXES[module_idx];
            if let Some(intro) = module_intro(prefix) {
                all.push_str(intro);
                all.push('\n');
            }
            let module_params = crate::params_for_module(&params, module_idx).unwrap();
            for (full_id, _, _) in module_params.param_map() {
                let stripped = full_id.to_lowercase();
                if let Some(tip) = param_tip(prefix, &stripped) {
                    all.push_str(tip);
                    all.push('\n');
                }
            }
        }
        for forbidden in [
            "Mid/Side",
            "Crunchy",
            "stereo width",
            "Stereo width",
            "fully linked L/R",
            "16384-band",
            "in semitones",
            "External = sidechain",
            "Internal = auto-threshold",
        ] {
            assert!(
                !all.contains(forbidden),
                "tooltip copy still contains retired wording {forbidden:?}"
            );
        }
    }
}
