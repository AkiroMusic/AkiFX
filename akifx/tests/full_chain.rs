//! Integration test for the full AkiFX module chain.
//!
//! Verifies that all 11 modules are wired correctly, bypass works,
//! gain works, and the entire active chain produces no NaN.

use akifx::modules::ModuleChain;
use akifx::AkiFxParams;

use std::sync::Arc;

/// Build the real module set and return (chain, params).
fn build_chain() -> (ModuleChain, Arc<AkiFxParams>) {
    let params = Arc::new(AkiFxParams::default());
    let chain = akifx::create_default_chain(&params);
    (chain, params)
}

// ---------------------------------------------------------------------------
// Core structural tests
// ---------------------------------------------------------------------------

#[test]
fn chain_contains_11_modules() {
    let (chain, _params) = build_chain();
    assert_eq!(chain.len(), 11, "Expected exactly 11 modules in the chain");
}

#[test]
fn all_bypassed_produces_bit_identical_passthrough() {
    let (mut chain, params) = build_chain();

    // Bypass every module
    for module in chain.modules_mut().iter() {
        module.set_bypass(true);
    }

    let block_size = 512;
    let mut left: Vec<f32> = (0..block_size).map(|i| (i as f32 * 0.01).sin()).collect();
    let mut right: Vec<f32> = (0..block_size).map(|i| (i as f32 * 0.01).cos()).collect();
    let input_left = left.clone();
    let input_right = right.clone();

    chain.process(&mut left, &mut right);

    for (i, (actual, expected)) in left.iter().zip(input_left.iter()).enumerate() {
        assert_eq!(
            actual.to_bits(),
            expected.to_bits(),
            "Left sample {i}: bypassed chain modified audio ({expected} -> {actual})"
        );
    }
    for (i, (actual, expected)) in right.iter().zip(input_right.iter()).enumerate() {
        assert_eq!(
            actual.to_bits(),
            expected.to_bits(),
            "Right sample {i}: bypassed chain modified audio ({expected} -> {actual})"
        );
    }
    let _ = params; // keep alive
}

#[test]
fn master_gain_minus_6db_halves_amplitude() {
    // Verify gain module works by creating a chain with gain-only processing.
    // We can't set param values from outside nih-plug (set_plain_value is pub(crate)),
    // so we test via a dedicated GainModule with the desired dB value.
    use akifx::modules::gain::GainModule;
    use akifx::modules::AkiFxModule;

    let mut gain_module = GainModule::with_db(-6.0);
    gain_module.initialize(44100.0, 512);

    let block_size = 256;
    let mut left = vec![1.0f32; block_size];
    let mut right = vec![1.0f32; block_size];

    gain_module.process(&mut left, &mut right);

    // -6 dB ≈ 0.501187... linear
    let expected = nih_plug::util::db_to_gain(-6.0);
    for (i, sample) in left.iter().enumerate() {
        assert!(
            (sample - expected).abs() < 1e-4,
            "Left sample {i}: expected ~{expected}, got {sample}"
        );
    }
    for (i, sample) in right.iter().enumerate() {
        assert!(
            (sample - expected).abs() < 1e-4,
            "Right sample {i}: expected ~{expected}, got {sample}"
        );
    }
}

#[test]
fn no_nan_through_active_chain_with_noise() {
    let (mut chain, _params) = build_chain();

    // Defaults all-off — enable every effect module EXCEPT Sine Generator
    // (module 0): with no MIDI notes it would overwrite the test signal with
    // silence, making this assertion vacuous.
    for (idx, module) in chain.modules_mut().iter_mut().enumerate() {
        module.set_bypass(idx == 0);
    }

    // Initialize all modules before processing (required for modules with internal buffers)
    chain.initialize_all(44100.0, 512);

    // All active modules with default params, run for 40 blocks (20 480
    // samples) — well past the full-chain latency (6149) so steady-state
    // output is exercised.
    let block_size = 512;
    let blocks = 40;
    let mut saw_nonzero = false;
    let mut max_abs = 0.0f32;
    for block in 0..blocks {
        let offset = (block * block_size) as f32;
        let mut left: Vec<f32> = (0..block_size)
            .map(|i| {
                let n = offset + i as f32;
                (n * 0.1).sin() * 0.5 + (n * 0.037).cos() * 0.3
            })
            .collect();
        let mut right: Vec<f32> = (0..block_size)
            .map(|i| {
                let n = offset + i as f32;
                (n * 0.13).sin() * 0.4 + (n * 0.041).cos() * 0.35
            })
            .collect();

        chain.process(&mut left, &mut right);

        for (i, sample) in left.iter().enumerate() {
            assert!(
                !sample.is_nan() && sample.is_finite(),
                "Left sample {i} is non-finite through active chain"
            );
            if sample.abs() > max_abs {
                max_abs = sample.abs();
            }
            if *sample != 0.0 {
                saw_nonzero = true;
            }
        }
        for (i, sample) in right.iter().enumerate() {
            assert!(
                !sample.is_nan() && sample.is_finite(),
                "Right sample {i} is non-finite through active chain"
            );
            if sample.abs() > max_abs {
                max_abs = sample.abs();
            }
            if *sample != 0.0 {
                saw_nonzero = true;
            }
        }
    }
    assert!(
        saw_nonzero && max_abs > 1e-6,
        "active chain output was silent (max abs {max_abs}) — test would pass vacuously"
    );
}

#[test]
fn latency_sums_non_bypassed_modules() {
    let (mut chain, _params) = build_chain();

    // Defaults all-off. Enable every module first: the panel's PDC badge
    // shows 0 for the default all-bypassed chain, so the enabled state is
    // what makes the sum measurable.
    for module in chain.modules_mut().iter_mut() {
        module.set_bypass(false);
    }
    chain.initialize_all(44100.0, 512);

    // Exact full-chain latency: Soft Vacuum default 2× oversampling (5)
    // + Spectral Gate (2048) + Frequency Shift (2048)
    // + Spectral Compressor (default window 2048) = 6149 samples.
    // All other modules report 0.
    let latency = chain.latency_samples();
    assert_eq!(
        latency, 6149,
        "fully enabled chain latency must be 5 + 2048 + 2048 + 2048 = 6149, got {latency}"
    );
}

#[test]
fn initialize_and_reset_do_not_panic() {
    let (mut chain, _params) = build_chain();
    chain.initialize_all(44100.0, 512);
    chain.reset_all();
    // Verify we can still process after reset
    let mut left = vec![0.5f32; 256];
    let mut right = vec![0.5f32; 256];
    chain.process(&mut left, &mut right);
}

#[test]
fn module_names_match_expected() {
    let (chain, _params) = build_chain();
    let names: Vec<&str> = chain.modules().iter().map(|m| m.name()).collect();

    // Check that key modules are present
    assert!(names.contains(&"Sine Generator"), "Missing Sine Generator");
    assert!(names.contains(&"Soft Vacuum"), "Missing Soft Vacuum");
    assert!(names.contains(&"Crisp"), "Missing Crisp");
    assert!(names.contains(&"Spectral Gate"), "Missing Spectral Gate");
    assert!(names.contains(&"Frequency Shift"), "Missing Frequency Shift");
    assert!(
        names.contains(&"Spectral Compressor"),
        "Missing Spectral Compressor"
    );
    assert!(names.contains(&"Crossover"), "Missing Crossover");
    assert!(names.contains(&"Diopser"), "Missing Diopser");
    assert!(names.contains(&"Buffr Glitch"), "Missing Buffr Glitch");
    assert!(names.contains(&"Gain"), "Missing Gain");
    assert!(names.contains(&"Safety Limiter"), "Missing Safety Limiter");
    assert_eq!(names.len(), 11, "Chain must have exactly 11 modules");
}

/// The global bypass parameter is the whole-chain gate used by
/// `AkiFx::process()` (engaged -> the buffer is left untouched, a
/// bit-identical passthrough by construction). This test pins its parameter
/// contract: default off, and exposed to the host under a stable id so it is
/// automatable and persisted.
#[test]
fn global_bypass_param_contract() {
    use nih_plug::prelude::Params;

    let (_chain, params) = build_chain();
    assert!(
        !params.global_bypass.value(),
        "global bypass must default to off (chain active)"
    );

    let ids: Vec<String> = params
        .param_map()
        .into_iter()
        .map(|(id, _, _)| id)
        .collect();
    assert!(
        ids.contains(&"global_bypass".to_owned()),
        "global_bypass must be exposed to the host"
    );
}
