//! Chain-hardening tests: stereo consistency, latency-aligned null
//! reconstruction through the spectral core, and extreme-parameter
//! stability. Companion to `full_chain.rs`.

use akifx::modules::spectral_common::SpectralFxCore;
use akifx::modules::AkiFxModule;
use akifx::AkiFxParams;

/// Noise-like test signal (deterministic, no external rng).
fn test_signal(n: usize, seed: f32) -> Vec<f32> {
    (0..n)
        .map(|i| {
            let t = i as f32;
            0.5 * (t * 0.043 + seed).sin()
                + 0.3 * (t * 0.0171 + seed * 2.1).cos()
                + 0.15 * (t * 0.089 + seed * 0.7).sin()
        })
        .collect()
}

/// Same signal on both channels through the fully enabled chain must come out
/// bit-identical on both channels — catches any shared-state / per-channel
/// divergence bug in the chain plumbing (guide: stereo consistency check).
///
/// Crisp defaults to `StereoMode::Stereo`, which intentionally uses two
/// independent noise sources (L ≠ R by design), so this test switches Crisp's
/// stereo mode to `Mono` (the only deliberate per-channel decorrelator in the
/// chain). The stereo-default behaviour is asserted separately below.
///
/// The Sine Generator is bypassed and the run spans 40 blocks (20 480 samples,
/// far beyond the full-chain latency of 6149) so the assertion covers real
/// audio rather than a silent chain whose output is identically zero.
#[test]
fn stereo_consistency_identical_inputs() {
    let params = AkiFxParams::default();
    let mut chain = akifx::create_default_chain(&params);
    for (idx, module) in chain.modules_mut().iter_mut().enumerate() {
        // Module 0 (Sine Generator) overwrites the buffer with silence when
        // no MIDI notes arrive; module 2 (Crisp) defaults to StereoMode::Stereo,
        // which intentionally decorrelates L/R with two noise sources. Bypass
        // both for the bit-identical check; Crisp's default stereo behaviour
        // is asserted in `crisp_default_stereo_mode_decorrelates_channels`.
        let bypass = idx == 0 || idx == 2;
        module.set_bypass(bypass);
    }

    chain.initialize_all(44100.0, 512);

    let mut saw_nonzero = false;
    // 40 blocks × 512 = 20 480 samples > full-chain latency (6149).
    for block in 0..40 {
        let mut left = test_signal(512, block as f32 * 1.7);
        let mut right = left.clone();
        chain.process(&mut left, &mut right);
        for i in 0..512 {
            if left[i] != 0.0 {
                saw_nonzero = true;
            }
            assert_eq!(
                left[i].to_bits(),
                right[i].to_bits(),
                "block {block} sample {i}: channels diverged ({} vs {})",
                left[i],
                right[i]
            );
        }
    }
    assert!(
        saw_nonzero,
        "chain output was identically silent — the test would pass vacuously"
    );
}

/// With Crisp at its default `StereoMode::Stereo`, the two channels
/// intentionally receive different noise, so identical L/R inputs must
/// produce *different* L/R outputs.
#[test]
fn crisp_default_stereo_mode_decorrelates_channels() {
    let params = AkiFxParams::default();
    assert_eq!(
        nih_plug::prelude::Param::modulated_plain_value(&params.crisp.stereo_mode),
        akifx::modules::crisp::StereoMode::Stereo,
        "Crisp must default to Stereo mode"
    );
    let mut crisp = akifx::modules::crisp::CrispModule::new(
        params.crisp.clone(),
        std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
    );
    crisp.initialize(44100.0, 512);
    let mut differ = false;
    for block in 0..8 {
        let mut left = test_signal(512, block as f32 * 1.3);
        let mut right = left.clone();
        crisp.process(&mut left, &mut right);
        if left.iter().zip(right.iter()).any(|(l, r)| l.to_bits() != r.to_bits()) {
            differ = true;
        }
    }
    assert!(
        differ,
        "Crisp in default Stereo mode must produce L ≠ R for identical inputs"
    );
}

/// The spectral core must reconstruct its input at unity absolute gain with a
/// neutral per-bin callback. The engine reports the true signal delay
/// (fft_size = 2048) and its output-side compensation makes the identity
/// callback gain 1.000 at 440 Hz, 15 kHz and DC (no pre-division by a measured
/// gain: the assertion is on the absolute amplitude).
#[test]
fn latency_aligned_null_spectral_core() {
    let fft_size = akifx::modules::spectral_common::SPECTRAL_FFT_SIZE;
    let mut core = SpectralFxCore::new();
    core.initialize(512);

    // Reported-latency contract: the true signal delay, one FFT frame.
    assert_eq!(core.latency_samples(), fft_size as u64);

    let identity = &mut |_: usize, _: usize, _: usize, _: &mut [akifx::stft::Polar]| {};

    let rms = |x: &[f32]| (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt();
    let block_size = 512;
    let blocks = 40;
    let total = block_size * blocks;

    // Sine sweep across the band plus DC.
    for freq in [440.0f32, 15_000.0] {
        let input: Vec<f32> = (0..total)
            .map(|n| {
                (2.0 * std::f32::consts::PI * freq * n as f32 / 44100.0).sin()
            })
            .collect();
        let mut output = vec![0.0f32; total];
        for b in 0..blocks {
            let mut l = input[b * block_size..(b + 1) * block_size].to_vec();
            let mut r = vec![0.0f32; block_size];
            core.process(&mut l, &mut r, identity);
            output[b * block_size..(b + 1) * block_size].copy_from_slice(&l);
        }

        let delay = fft_size;
        let trim_start = delay + 4096;
        let trim_end = total - 4096;
        let out_slice = &output[trim_start..trim_end];
        let in_slice: Vec<f32> = (trim_start - delay..trim_end - delay)
            .map(|i| input[i])
            .collect();

        let rms_out = rms(out_slice);
        let rms_in = rms(&in_slice);
        assert!(rms_in > 1e-6 && rms_out > 1e-6, "signal energy too low");

        // Absolute unity gain — no pre-division by a measured factor.
        let gain = rms_out / rms_in;
        assert!(
            (gain - 1.0).abs() < 0.01,
            "identity callback at {freq} Hz must have absolute gain 1.000 ± 0.01, got {gain}"
        );

        // Latency-aligned RMSE at the true delay.
        let mut sse = 0.0f32;
        for (a, b) in out_slice.iter().zip(in_slice.iter()) {
            let d = a - b;
            sse += d * d;
        }
        let rmse = (sse / out_slice.len() as f32).sqrt();
        assert!(
            rmse < 0.05,
            "identity callback did not reconstruct input at the true delay (rmse {rmse})"
        );
    }

    // DC: steady-state gain must be unity too.
    {
        let input = vec![1.0f32; total];
        let mut output = vec![0.0f32; total];
        for b in 0..blocks {
            let mut l = input[b * block_size..(b + 1) * block_size].to_vec();
            let mut r = vec![0.0f32; block_size];
            core.process(&mut l, &mut r, identity);
            output[b * block_size..(b + 1) * block_size].copy_from_slice(&l);
        }
        let steady: Vec<f32> = output[total / 2..].to_vec();
        let dc_gain = steady.iter().sum::<f32>() / steady.len() as f32;
        assert!(
            (dc_gain - 1.0).abs() < 0.01,
            "identity callback DC gain must be 1.000 ± 0.01, got {dc_gain}"
        );
    }
}

/// T2 regression: re-enabling a bypassed spectral module must reset its
/// delay state so the blocks right after re-enable cannot replay stale audio.
/// Covers Spectral Gate (STFT OLA rings) and Spectral Compressor (realfft OLA
/// rings + dry/wet delay line).
#[test]
fn bypass_reenable_does_not_replay_stale_spectral_audio() {
    use akifx::modules::chain::ModuleChain;
    use akifx::modules::spectral_compressor::SpectralCompressorModule;
    use akifx::modules::spectral_gate::SpectralGateModule;

    fn run_probe(module: Box<dyn AkiFxModule>, name: &str) {
        // The module's bypass flag is the same Arc the GUI toggles.
        let bypass = module.bypass_flag().clone();
        let mut chain = ModuleChain::new();
        chain.push(module);
        chain.initialize_all(44100.0, 512);
        chain.reset_all();

        let tone: Vec<f32> = (0..512)
            .map(|i| (2.0 * std::f32::consts::PI * 440.0 * i as f32 / 44100.0).sin() * 0.5)
            .collect();

        // 1) Process the tone through the active module (buffers fill).
        for _ in 0..12 {
            let mut l = tone.clone();
            let mut r = tone.clone();
            chain.process(&mut l, &mut r);
        }
        // 2) Bypass and pass silence.
        bypass.store(true, std::sync::atomic::Ordering::SeqCst);
        for _ in 0..2 {
            let mut l = vec![0.0f32; 512];
            let mut r = vec![0.0f32; 512];
            chain.process(&mut l, &mut r);
        }
        // 3) Re-enable into silence: the first 8 blocks must stay silent
        //    (a stale OLA ring used to replay the pre-bypass tone here).
        bypass.store(false, std::sync::atomic::Ordering::SeqCst);
        let mut peak = 0.0f32;
        for _ in 0..8 {
            let mut l = vec![0.0f32; 512];
            let mut r = vec![0.0f32; 512];
            chain.process(&mut l, &mut r);
            for &s in l.iter().chain(r.iter()) {
                peak = peak.max(s.abs());
            }
        }
        assert!(
            peak < 1e-3,
            "{name}: re-enable replayed stale audio (peak {peak})"
        );
    }

    run_probe(Box::new(SpectralGateModule::with_defaults()), "Spectral Gate");
    run_probe(
        Box::new(SpectralCompressorModule::with_defaults()),
        "Spectral Compressor",
    );
}

/// Extreme parameter settings must stay finite and bounded. The master gain
/// is the one module whose extremes are constructible from outside nih-plug
/// (params themselves are not writable outside a host); ±full-scale boosts
/// exercise the loudest path through the output chain.
#[test]
fn extreme_gain_settings_stay_finite() {
    use akifx::modules::gain::GainModule;

    for db in [-30.0f32, 30.0] {
        let mut module = GainModule::with_db(db);
        module.initialize(44100.0, 512);
        let mut left = test_signal(512, 0.9);
        let mut right = test_signal(512, 0.9);
        module.process(&mut left, &mut right);
        for (i, (l, r)) in left.iter().zip(right.iter()).enumerate() {
            assert!(!l.is_nan() && !r.is_nan(), "sample {i} NaN at {db} dB");
            assert!(
                l.is_finite() && r.is_finite(),
                "sample {i} non-finite at {db} dB"
            );
        }
    }
}
