# AkiFX Technical Overview

*How AkiFX is built: signal chain, DSP internals, state model, UI architecture, and the test inventory.*

---

## 1 · Topology

```
 MIDI ──┐
        ▼
[Sine Generator]      test tone / MIDI voice          (0 latency)
   ▼
[Soft Vacuum]         oversampled tube saturation      (5 at default 2×)
   ▼
[Crisp]               RM + noise exciter               (0)
   ▼
[Spectral Gate]       per-bin gate      ┐
   ▼                                     ├ STFT 2048 / 4× overlap / Hann
[Frequency Shift]     per-bin shift     ┘   each reports 2048 samples (true delay)
   ▼
[Spectral Compressor] realfft OLA, 1025 bins default / 16385 max
   ▼                                       (reports window length, default 2048)
[Crossover]           Linkwitz-Riley IIR LR24          (0)
   ▼
[Diopser]             cascaded resonators              (0)
   ▼
[Buffr Glitch]        MIDI buffer stutter              (0)
   ▼
[Gain]                master gain                      (0)
   ▼
[Safety Limiter]      brickwall                        (0)
   ▼
   output (peak meters → global bypass gate → host)
```

Ordering is data, not code: `define_modules!` (the macro in
`src/modules/registry.rs`, invoked as the table in `lib.rs`) is the single
table of record. One row per module generates the umbrella parameter tree
(`AkiFxParams`), the default chain, the GUI entries, and the completeness
tests. Processing order lives in a `SharedOrder` permutation persisted as
`module_order`; the audio thread compares it under a short, allocation-free
lock per block and refreshes its cached copy (in already-reserved capacity)
only when the shared order actually changed.

Reported chain latency (host PDC) is the sum of the enabled modules'
latencies: Soft Vacuum's oversampler kernel latency (5 samples at the default
2×), Spectral Gate 2048, Frequency Shift 2048 and the Spectral Compressor's
window length (default 2048) — 6149 samples with the whole chain enabled.
Every module starts bypassed on a fresh load, so PDC starts at 0.

The global bypass is a `BoolParam`: when engaged, `AkiFx::process()` returns
before touching the buffer — a bit-identical passthrough by construction, and
host-automatable like any parameter. Host PDC is still kept in sync and the
block's MIDI input is still consumed and forwarded to the plugin's MIDI output,
so downstream instruments never stall; leaving global bypass resets every
module (and re-enabling a bypassed module resets it before processing, the same
bypass edge) so stale delay buffers cannot replay pre-bypass audio.

## 1a · MIDI

`MIDI_INPUT = MIDI_OUTPUT = MidiCCs`. Each block, `AkiFx::process()` reads every
`next_event()` once, forwards it unchanged to the plugin's MIDI output via
`context.send_event` (notes, choke, pressure, per-note expressions, channel
pressure, pitch bend, CC, program change — host `PolyModulation` /
`MonoAutomation` / `VoiceTerminated` bookkeeping events are not echoed), and
broadcasts the same list to every enabled module. Modules' own `take_output_midi()` queues
(currently empty) are drained after processing and sent separately, so input
events are never duplicated. MIDI is forwarded both on the active path and
while global bypass is engaged.

## 2 · Spectral engine

Two FFT pipelines live behind the spectral modules.

**Shared STFT engine (Spectral Gate, Frequency Shift).** `stft/engine.rs` is
the SpectralSuite-lineage engine, wrapped by `modules/spectral_common.rs` with
one fixed configuration: 2048-point FFT (`SPECTRAL_FFT_SIZE = 2048`), 4×
overlap (`SPECTRAL_OVERLAPS = 4`, hop 512), Hann analysis and synthesis
windows.

- The engine advances per-sample (not per hop-chunk), so stereo blocks never
  lose samples or misalign frames. Each channel owns `overlap_count` STFT
  instances (one per overlap index) with independent ring buffers and offsets.
- Single-sided polar spectra with 2/N forward scaling on the first
  `half_size` bins (`half_size = fft_size / 2`; the Nyquist bin is omitted from
  the polar buffer and zeroed on synthesis). The spectral callback sees those
  `2/N`-scaled polar magnitudes (unchanged from the C++ lineage, so Spectral
  Gate's `gate_high = cutoff^10` / `gate_low = cutoff * 0.6` calibration and
  Frequency Shift's bin mapping are untouched).
- **Output-side unity-gain compensation**: after the synthesis window each
  frame is multiplied by a window-table constant `fft_size / (overlap_count ·
  Σw²)` (≈ 0.667 for Hann at 4×). The double-windowed overlap-add summed
  `overlap_count` `w²` frames, giving ≈ 1.5× (+3.5 dB) for an identity
  callback; with the compensation the neutral callback measures absolute gain
  1.000 ± 0.01 at 440 Hz, 15 kHz and DC on the Hann-configured core.
- **DC**: bin 0 has no mirrored conjugate bin, so `2/N` would make DC twice as
  loud; the synthesis side scales `ifft_buf[0]` by 0.5 (after the callback, so
  callback-visible magnitudes are unchanged), giving steady-state DC gain
  ≈ 1.0.
- **Latency**: the engine reports the true signal delay `fft` (2048 samples) —
  verified by impulse probes in the Spectral Gate / Frequency Shift tests, not
  the C++ plugins' conservative `fft + hop` report.
- With a neutral per-bin callback, reconstruction at the true delay is
  asserted below RMSE 0.05 and measures ≈ 1.1×10⁻⁵ at 440 Hz / 15 kHz on the
  2048-point core (the 512-point engine identity test measures ≈ 4.4×10⁻⁵).
  The symmetric-Hann COLA ripple is inherent and intentionally left alone.

**Spectral Compressor (independent realfft OLA).** The compressor does not use
the shared engine above; it runs its own realfft overlap-add pipeline ported
from upstream. Window size is a power of two from 64 to 32768 points (default
2048 → 1025 bins; maximum 32768 → 16385 bins), overlap factor is a power of
two from 4× to 32× (default 16×), with a Hann window and pre-planned forward
and inverse realfft plans for every window order 6..=15 (built in
`initialize()`). Each bin gets its own upward and downward compressor with
soft knees; the threshold curve is a quadratic polynomial evaluated in
log-log space (octaves on the x-axis, dB on the y-axis). Curve-parameter
changes are detected per block by value comparison
(`flag_curve_param_changes`), and the dry signal is mixed back through a
latency-compensated delay line. The module reports its current window length
as latency (default 2048).

## 3 · Module notes

- **Soft Vacuum** renders its smoothing block once per audio block and shares
  it across channels; the oversampling choice (1× / 2× / 4× / 8× / 16×,
  default 2×) is an `IntParam` whose callback publishes an `Arc<AtomicF32>`
  consumed by the per-channel processors. Every block-capacity buffer
  (oversampler scratch for all stages, parameter scratch, slew buffers up to
  16× the block) is pre-allocated from `initialize()`'s max block size;
  steady-state processing performs no allocation, and the buffers only grow on
  a host contract violation (a block longer than initialized).
- **Crisp** smooths its filter coefficients per sample with TDF-II biquads
  (RBJ coefficients with clamped, sanitized inputs; a shared `dsp::Biquad`).
- **Crossover** keeps one IIR crossover per channel and glides the crossover
  frequencies and band gains per sample while their smoothers move.
- **Diopser** switches between raw and smoothed filter updates per sample
  while parameters move.
- **Buffr Glitch** voices own per-voice gain smoothers; `note_on` guards
  against unallocated buffers.
- **Safety Limiter** treats any non-finite sample as an instant peak.
- Smoothing rates follow the module each effect was ported from; they were
  calibrated against upstream behavior and are documented in the port notes
  rather than re-tuned.

## 3a · Real-time safety

After `initialize()`, steady-state processing performs **no heap allocation
and no panic**: the zero-allocation contract is asserted by
`steady_state_processing_has_zero_allocations` (40 stereo blocks plus periodic
mono blocks carrying MIDI events, with every module enabled except the Sine
Generator), and the audio path is written to avoid panics (missing FFT plans
or undersized blocks are skipped/grown rather than asserted). Details:

- The only audio-thread lock is the short, allocation-free module-order read
  in `ModuleChain::process_with_midi()` / `latency_samples()` (`SharedOrder`
  is compared against the cached order; the cached copy refreshes in already
  reserved capacity). The global-bypass path keeps the same short order read
  (for the PDC resync) but otherwise touches only atomics and params.
- Spectrum snapshots publish through a lock-free, pre-allocated triple buffer
  (three fixed slots sized `MAX_SNAPSHOT_BINS = 16385` plus one packed atomic
  index). The audio thread writes in place into its owned slot and publishes
  with one atomic compare-exchange — no heap allocation, no `Arc` clone, no
  mutex.
- Buffers are pre-allocated from the host's `max_buffer_size` in
  `initialize()`: module scratch, STFT dry buffers, Soft Vacuum
  oversampler/parameter/slew scratch up to 16× the block, the Spectral
  Compressor's buffers (sized for `MAX_WINDOW_SIZE = 32768` at construction
  and reused by `resize_for_window`), and the plugin's mono scratch; the
  256-event MIDI scratch (`PREALLOCATED_MIDI_EVENTS`) is reserved at
  construction and ensured in `initialize()`. The three snapshot slots are
  pre-allocated at compressor construction (`MAX_SNAPSHOT_BINS = 16385` per
  slot). Buffers grow only on host contract violations: a block longer than
  the initialised max block size, or more than 256 MIDI events in a single
  block.

## 4 · Parameters, presets and state

Everything the host saves lives in `AkiFxParams` (plus the chain's
`module_order`/`module_enabled` and `ui_zoom`): parameters, module power
state and rack order round-trip through the host's state chunks. Parameter
IDs are stable; presets address them by id. A fresh load starts with every
module bypassed (`module_enabled` all false), so the plugin is a straight wire
and reported PDC is 0 until modules are enabled.

Factory presets (`src/presets.rs`) are a compile-time table of normalized
(0..1) value patches. Two guarantees are structural:

1. **Red-line modules are unaddressable.** `is_red_line_module` matches the
   Gain and Safety Limiter rows by registry prefix; `apply_to_sink` re-checks
   before every write, and tests fail if a preset ever references them.
   Presets therefore cannot move your output gain, your limiter, or the
   global bypass.
2. **Presets only power the modules they patch.** Modules outside a recipe
   keep the user's power state. `Init` is the single exception that resets
   every effect module to defaults and bypasses it.

The table ships **empty** in v1.0.0 (`PRESETS: &[ChainPreset] = &[]`): the
title-bar preset bar renders as a reserved, grayed-out slot until entries
return. Adding presets is a data-only change. With the table empty, the
`presets::*` tests pass vacuously (the Init contract test returns early), and
they guard entries once populated.

At runtime the GUI applies a preset through a `PatchSink` that drives
nih-plug's `ParamSetter` (begin / set-normalized / end gesture groups, so
host automation sees coherent moves) and then mirrors module power into the
persisted enable flags.

## 5 · GUI implementation

The editor is egui (via `nih_plug_egui`) in the Aki design language, using the
light *Mint Fresh* colour pack (`gui/theme.rs::MINT_FRESH`, the active `pal()`).
Architecture notes:

- **One color pack, zero hardcoded colors.** `gui/theme.rs` defines
  `ColorPack` (surfaces, text tiers, accents, status, the three-color ramp
  `grad_a`/`grad_b`/`grad_c`, ambient glow intensities, liquid-glass material
  tokens, shadow tint). The active pack is *Mint Fresh* (the family light
  theme); adding a theme means adding one struct — component code reads
  `pal()` only. Derived colors go through `mix()` / `with_alpha()` (the
  `color-mix()` equivalents). Controls use solid `accent` fills (slider fill
  and handle ring); the ramp drives only ambient glows, flow edges and
  spectrum curves.
- **Four font families**, all embedded OFL fonts validated by sfnt magic before
  registration (an unparsable font would be skipped and would panic inside the
  host if registered): Plus Jakarta Sans for UI text, Fraunces 72pt for
  display/brand, IBM Plex Mono for readouts, and Noto Sans SC (OTF) as the CJK
  fallback. Licence texts ship as four files,
  `akifx/assets/fonts/OFL-*.txt` (SIL OFL 1.1). The persisted `ui_zoom`
  defaults to AUTO (0.0), which follows the system display scale (Windows DPI
  via `GetDeviceCaps`, 96 DPI = 1.0; other platforms 1.0) and scales fonts and
  window sizes; manual zoom steps cover 60–200% at font-size level because the
  baseview renderer ignores `pixels_per_point`.
- **Materials.** Content cards are liquid glass: translucent fill over the
  aurora curtain, 1 px specular line on top, 1 px inner shade below, outer
  border plus an inset (5 px) double-bezel line, soft tinted shadow. The
  aurora curtain itself is four elliptical radial-gradient meshes along the
  ramp plus a deterministic grain-noise tile (cached `TextureHandle`).
- **Flow borders and glow** are budgeted: one shimmer (the global-bypass
  pill while engaged), two neon edges (selected rack pill, spectrum panel),
  one star with a bloom-in animation, one signature quote in About. Glow is
  only drawn on active elements, using gradient meshes rather than CPU blur.
- **Performance gates.** The spectrum panel redraws its curves only while the
  published snapshot carries energy (sustained silent frames skip tessellation
  and poll at 10 Hz until audio returns); curves are max-pooled to ≤ 420
  points; meters decay in the GUI at a fixed per-frame rate with instant
  attack. Explicit repaint timers in the editor are limited to the 10 Hz
  silence poll and the bypass shimmer's 30 Hz (33 ms); `nih_plug_egui`'s
  editor wrapper still requests a repaint every update frame.
- **Audio-thread data.** Peaks travel through `Arc<AtomicF32>`; the spectrum
  snapshot publishes every third block through a lock-free, pre-allocated
  triple buffer (three fixed slots sized for the maximum window, 16385 bins
  each, plus a single packed atomic index holding front/middle/back and a
  freshness bit). The audio thread writes in place into its owned slot and
  publishes with one atomic compare-exchange — no heap allocation, no `Arc`
  clone, no mutex; the GUI copies the latest slot into its own snapshot
  (`SpectrumView::latest`). The GUI thread never touches module state directly
  except through the bypass/latency/peak atomics, the spectrum snapshot copy
  and `ParamSetter`.
- **Preset bar.** The title bar carries a preset bar; while `PRESETS` is empty
  it draws a reserved, grayed-out slot rather than live controls.

## 6 · Test inventory

`cargo test --workspace` runs 230 unit tests (akifx lib) + 31 integration
tests (12 `chain_test`, 8 `full_chain`, 5 `hardening`, 6 `stft_engine`) plus 4
doc-tests (3 pass, 1 ignored). The load-bearing ones:

**Stereo contract:** Crisp's default `Stereo` mode intentionally decorrelates
L/R (two independent noise sources;
`crisp_default_stereo_mode_decorrelates_channels`). Every other module passes
identical L/R inputs through bit-identically, and Crisp's `Mono` mode feeds
both channels the same noise by construction (`crisp.rs` `process()`); the
bit-identical assertion bypasses Crisp because chain-level tests cannot change
its default mode outside a host.

| Test | Asserts |
|---|---|
| `all_bypassed_produces_bit_identical_passthrough` | bypassed chain is bit-exact |
| `stereo_consistency_identical_inputs` | identical L/R inputs → bit-identical L/R outputs through the chain (Sine Generator and Crisp bypassed; 40 blocks = 20,480 samples > chain latency 6,149; output asserted non-silent). Crisp's default `Stereo` mode is asserted separately to decorrelate L/R by design |
| `crisp_default_stereo_mode_decorrelates_channels` | Crisp defaults to `StereoMode::Stereo` and produces L ≠ R for identical inputs |
| `latency_aligned_null_spectral_core` | reported latency == fft (2048); absolute identity gain 1.000 ± 0.01 at 440 Hz / 15 kHz / DC (no gain pre-division; measured 0.999998–1.000000); latency-aligned RMSE < 0.05 (measured ≈ 1.1×10⁻⁵) |
| `no_nan_through_active_chain_with_noise` | finite, non-silent output through the active chain over 40 blocks (Sine Generator bypassed) |
| `extreme_gain_settings_stay_finite` | Gain module at −30 / +30 dB stays finite on a noise-like input |
| `stft_engine::*` | identity reconstruction (absolute gain 1.000 ± 0.01, latency-aligned RMSE < 0.05, measured ≈ 4.4×10⁻⁵ on the 512-point engine), silence (< −120 dBFS), 440 Hz correlation ≥ 0.99, window-table values, varying block sizes no panic, non-hop-multiple blocks conserve signal |
| `presets::*` | table integrity, id resolution per module, table→sink write roundtrip, Init full-reset contract (defaults + bypass, red lines untouched); currently vacuous while the table ships empty |
| `registry` / `full_chain` structural tests | the module table, the default chain, GUI entries and tests stay in lockstep; `chain_contains_11_modules`, `module_names_match_expected`, `global_bypass_param_contract`, `latency_sums_non_bypassed_modules` (fully enabled chain = 6149: 5 + 2048 + 2048 + 2048) |
| `steady_state_processing_has_zero_allocations` | enabled chain (Sine Generator bypassed) with MIDI events over 40 stereo blocks and periodic mono blocks performs zero heap allocations |
| MIDI / bypass tests | `process_forwards_all_input_midi_events`, `global_bypass_forwards_midi_and_keeps_audio_identical`, `latency_is_reported_while_globally_bypassed`, `global_bypass_exit_resets_module_state`, `bypass_reenable_does_not_replay_stale_spectral_audio` |
| module unit tests | per-module behavior (envelopes, filters, voices, metering) |

Parameter values are deliberately not writable outside a host (nih-plug
keeps `ParamMut` crate-private), so chain-level tests run at default
parameter settings and the preset roundtrip is asserted at the table→sink
boundary; the GUI's `ParamSetter` path is the host-notifying write.

---

# AkiFX 技术文档（中文）

*AkiFX 的构成方式：信号链、DSP 内部、状态模型、UI 架构与测试清单。*

## 1 · 拓扑

```
 MIDI ──┐
        ▼
[Sine Generator]      测试音源 / MIDI 声部            （无延迟）
   ▼
[Soft Vacuum]         过采样真空管饱和                 （默认 2× 时 5）
   ▼
[Crisp]               环调 + 噪声激励器                （无）
   ▼
[Spectral Gate]       逐 bin 门限       ┐
   ▼                                     ├ STFT 2048 / 4× 重叠 / Hann
[Frequency Shift]     逐 bin 搬移       ┘   各上报 2048 采样（真实延迟）
   ▼
[Spectral Compressor] realfft OLA，默认 1025 bin / 最大 16385 bin
   ▼                                       （上报窗口长度，默认 2048）
[Crossover]           Linkwitz-Riley IIR LR24          （无）
   ▼
[Diopser]             级联共振器                       （无）
   ▼
[Buffr Glitch]        MIDI 缓冲卡顿                    （无）
   ▼
[Gain]                主增益                           （无）
   ▼
[Safety Limiter]      砖墙限制器                       （无）
   ▼
   输出（峰值表 → 全局旁路门 → 宿主）
```

顺序即数据：`src/modules/registry.rs` 中的 `define_modules!` 是唯一事实表，
每模块一行，生成伞参数树（`AkiFxParams`）、默认链、GUI 条目与完整性测试。
处理顺序存于 `SharedOrder` 置换（持久化为 `module_order`），音频线程每块在
短锁内做无分配比较，仅当共享顺序实际变化时在已预留容量内刷新本地缓存。

上报的链延迟（宿主 PDC）是已启用模块延迟之和：Soft Vacuum 的过采样核延迟
（默认 2× 时 5 采样）、Spectral Gate 2048、Frequency Shift 2048 与
Spectral Compressor 的窗口长度（默认 2048）——整条链全开时为 6149 采样。
全新加载时所有模块默认旁路，因此 PDC 从 0 开始。

全局旁路是 `BoolParam`：接通时 `AkiFx::process()` 在触碰缓冲前直接返回 ——
构造上即位一致直通，且可被宿主自动化；此时 PDC 仍保持同步、输入 MIDI 仍被
消费并转发到插件的 MIDI 输出，下游乐器不会断流。退出全局旁路时重置全部模块
（重新启用被旁路的模块也在处理前复位，同一边沿语义），避免重放旁路前的旧音频。

## 1a · MIDI

`MIDI_INPUT = MIDI_OUTPUT = MidiCCs`。每块 `AkiFx::process()` 读取一次全部
`next_event()`，原样经 `context.send_event` 转发到插件的 MIDI 输出（音符、
choke、压力、逐音符表达、通道压力、弯音、CC、program change；宿主
`PolyModulation` / `MonoAutomation` / `VoiceTerminated` 记账事件不回送），
同一列表广播给每个已启用模块。模块自身的 `take_output_midi()` 队列（目前为空）在处理后单独
排空发送，因此输入事件不会重复。MIDI 在正常路径与全局旁路开启时都同样转发。

## 2 · 频谱引擎

频谱模块背后有两条 FFT 管线。

**共享 STFT 引擎（Spectral Gate、Frequency Shift）。** `stft/engine.rs` 是
SpectralSuite 血统的引擎，由 `modules/spectral_common.rs` 以固定配置包装：
2048 点 FFT（`SPECTRAL_FFT_SIZE = 2048`）、4× 重叠（`SPECTRAL_OVERLAPS = 4`，
hop 512）、Hann 分析/合成双窗。

- 引擎逐采样推进（而非逐 hop 块），立体声块不丢样本、帧不错位；每声道持有
  `overlap_count` 个 STFT 实例（每个重叠索引一个），环形缓冲与偏移各自独立。
- 单边极坐标频谱，前 `half_size` bin 乘 2/N 前向缩放（`half_size = fft_size / 2`；
  Nyquist bin 不在极坐标缓冲内，并在合成时清零）。回调看到的极坐标幅度保持
  上游 C++ 口径（Spectral Gate 的 `gate_high = cutoff^10` / `gate_low = cutoff * 0.6`
  标定与 Frequency Shift 的 bin 映射语义不变）。
- **输出侧单位增益补偿**：合成窗之后每帧乘以窗表常数 `fft_size / (overlap_count ·
  Σw²)`（Hann 4× ≈ 0.667）。双窗重叠相加原本求和 `overlap_count` 个 `w²` 帧，
  恒等回调实测 ≈ 1.5×（+3.5 dB）；补偿后 Hann 配置核心上 440 Hz、15 kHz、DC
  的绝对增益均为 1.000 ± 0.01。
- **DC**：bin 0 无镜像共轭 bin，2/N 会让 DC 翻倍；合成侧将 `ifft_buf[0]` 乘 0.5
  （在回调之后，回调可见幅度不变），稳态 DC 增益 ≈ 1.0。
- **延迟**：引擎上报真实信号延迟 `fft`（2048 采样）——由 Spectral Gate /
  Frequency Shift 测试中的冲激探针验证，不再采用上游 C++ 插件 `fft + hop` 的
  保守口径。
- 中性回调下，真实延迟处的重构断言 RMSE < 0.05；实测 2048 点核心在 440 Hz /
  15 kHz 处 ≈ 1.1×10⁻⁵（512 点引擎的恒等测试实测 ≈ 4.4×10⁻⁵）。对称 Hann 的
  COLA 微纹波是固有特性，有意保留。

**Spectral Compressor（独立 realfft OLA）。** 压缩器不复用上述共享引擎，而是
运行上游移植的独立 realfft 重叠相加管线：窗口为 64–32768 点的二次幂（默认
2048 → 1025 bin；最大 32768 → 16385 bin），重叠因子为 4×–32× 的二次幂（默认
16×），使用 Hann 窗；`initialize()` 中为 6..=15 阶全部预建 realfft 正/逆变换
计划。每个 bin 各有带软拐点的上行与下行压缩器；门限曲线是在 log-log 空间
（横轴倍频程、纵轴 dB）求值的二次多项式。曲线参数变化逐块按数值比较检测
（`flag_curve_param_changes`），干信号经带延迟补偿的延迟线混回。模块上报当前
窗口长度作为延迟（默认 2048）。

## 3 · 模块要点

- **Soft Vacuum**：平滑块每块渲染一次、声道间共享；过采样档位（1× / 2× / 4× /
  8× / 16×，默认 2×）是 `IntParam`，回调经 `Arc<AtomicF32>` 发布给各声道处理器。
  全部块容量缓冲（各级过采样 scratch、参数 scratch、最高 16× 的 slew 缓冲）在
  `initialize()` 按宿主最大块长预分配；稳态处理零分配，仅在宿主违约（块长超过
  初始化的最大值）时增长。
- **Crisp**：滤波系数逐样本平滑，TDF-II 双二阶（RBJ 系数 + 输入清理钳位；
  共享 `dsp::Biquad`）。
- **Crossover**：每声道一个 IIR 分频器，分频点与频带增益在平滑器移动时逐样本
  滑动。
- **Diopser**：参数移动期间逐样本在原始/平滑滤波更新间切换。
- **Buffr Glitch**：每声部独立增益平滑器；`note_on` 对未分配缓冲设防。
- **Safety Limiter**：任何非有限样本立即视为过峰。
- 平滑速率沿用各效果的上游移植来源；这些数值是对上游行为的校准结果，
  记录在移植说明中，不做重新调音。

## 3a · 实时安全

`initialize()` 之后，稳态处理**无堆分配、无 panic**：零分配契约由
`steady_state_processing_has_zero_allocations` 断言（除 Sine Generator 外全部
模块启用，携带 MIDI 事件跑 40 个立体声块并周期性跑单声道块），音频路径按
无 panic 编写（缺少 FFT 计划或块长不足时跳过/增长而非断言）。契约细则：

- 音频线程唯一的锁是 `ModuleChain::process_with_midi()` / `latency_samples()`
  中短而无分配的模块顺序读取（`SharedOrder` 与缓存顺序比较；缓存刷新在已预留
  容量内进行）。全局旁路路径为保持 PDC 同步仍执行同样的短顺序读取，其余只
  触碰原子与参数。
- 频谱快照经无锁、预分配的三重缓冲发布（三个按最大窗口预分配的固定槽位
  `MAX_SNAPSHOT_BINS = 16385` + 单个打包原子索引）：音频线程在自有槽位就地
  写入后做一次原子 compare-exchange，无堆分配、无 `Arc` 克隆、无互斥锁。
- 缓冲在 `initialize()` 按宿主 `max_buffer_size` 预分配：模块 scratch、STFT 干
  缓冲、Soft Vacuum 过采样/参数/slew scratch（最高 16× 块长）、Spectral
  Compressor 缓冲（构造时按 `MAX_WINDOW_SIZE = 32768` 分配，`resize_for_window`
  复用）、插件单声道 scratch；256 事件的 MIDI scratch
  （`PREALLOCATED_MIDI_EVENTS`）在构造时预留、`initialize()` 确保容量。三个
  快照槽位在压缩器构造时预分配（每槽 `MAX_SNAPSHOT_BINS = 16385`）。仅当宿主
  违约时增长：块长超过初始化的最大块长，或单块 MIDI 事件数超过 256。

## 4 · 参数、预设与状态

宿主保存的一切都在 `AkiFxParams`（加上链的 `module_order` / `module_enabled`
与 `ui_zoom`）：参数、模块电源状态与机架顺序随宿主状态块完整往返。参数 ID
稳定，预设按 ID 寻址。全新加载时所有模块默认旁路（`module_enabled` 全为
false），插件等价于直通线，启用模块前上报 PDC 为 0。

工厂预设（`src/presets.rs`）是归一化（0..1）数值补丁的编译期表。两条结构
性保证：

1. **红线模块不可寻址。** `is_red_line_module` 按注册表前缀匹配 Gain 与
   Safety Limiter；`apply_to_sink` 每次写入前重新校验，任何预设若引用它们
   测试即失败。因此预设动不了你的输出增益、限制器与全局旁路。
2. **预设只点亮它补丁里的模块。** 配方之外的模块保持用户的电源状态。
   `Init` 是唯一例外：把所有效果模块重置为默认并旁路。

本版本 v1.0.0 预设表**为空**（`PRESETS: &[ChainPreset] = &[]`）：标题栏预设
栏显示为预留的置灰槽位，直到条目回归；添加预设是纯数据改动。预设表为空时
`presets::*` 测试按空表通过（Init 契约测试提前返回），条目填充后即生效。

运行时 GUI 经 `PatchSink` 应用预设：驱动 nih-plug 的 `ParamSetter`
（begin / set-normalized / end 手势组，宿主自动化看到的是连贯动作），随后
把模块电源镜像到持久化的使能参数。

## 5 · GUI 实现

编辑器为 egui（经 `nih_plug_egui`），采用 Aki 设计语言，当前启用浅色
*Mint Fresh* 配色包（`gui/theme.rs::MINT_FRESH`，即活动的 `pal()`）。要点：

- **一个配色包，零裸色值。** `gui/theme.rs` 定义 `ColorPack`（表面、三级
  文字、强调色、状态色、三色坡道 `grad_a`/`grad_b`/`grad_c`、环境光强、
  液态玻璃材质令牌、阴影色调）。当前启用 *Mint Fresh*（家族浅色主题）；
  新增主题 = 增加一个 struct —— 组件代码只读 `pal()`。派生色一律经
  `mix()` / `with_alpha()`（`color-mix()` 等价物）。控件填充使用实色
  `accent`（滑杆填充与手柄描边）；坡道只用于环境光、流光边缘与频谱曲线。
- **四字体家族**，全部内嵌 OFL 字体，注册前以 sfnt magic 校验（坏字体会被
  跳过；若直接注册则会在宿主进程内 panic）：Plus Jakarta Sans（UI 文字）、
  Fraunces 72pt（展示/品牌）、IBM Plex Mono（读数）、Noto Sans SC（OTF，CJK
  回退）。许可文本为 `akifx/assets/fonts/OFL-*.txt` 四份（SIL OFL 1.1）。
  持久化的 `ui_zoom` 默认 AUTO（0.0），跟随系统显示缩放（Windows 经
  `GetDeviceCaps` 读取 DPI，96 DPI = 1.0；其他平台 1.0）缩放字号与窗口尺寸；
  手动缩放档位 60–200%，在字号层实现，因为 baseview 渲染器忽略
  `pixels_per_point`。
- **材质。** 内容卡为液态玻璃：极光幕布上的半透明填充、顶部 1 px 镜面高
  光、底部 1 px 内阴影、外描边 + 内缩 5 px 的双镶线、柔和有色阴影。极光
  幕布是沿坡道的四团椭圆径向渐变网格 + 确定性噪点纹理（缓存 `TextureHandle`）。
- **流光与光晕按预算**：shimmer ×1（全局旁路接通时）、neon ×2（选中机架
  药丸、频谱面板）、星芒 ×1（开窗绽放）、About 格言 ×1。光晕只出现在活跃
  元素上，用渐变网格而非 CPU 模糊。
- **性能门控。** 频谱面板只在发布快照携带能量时重绘曲线（持续静音帧跳过
  网格重建并以 10 Hz 轮询直到音频回归）；曲线按像素列 max-pool 至 ≤420 点；
  电平表在 GUI 侧即攻缓放衰减。编辑器内显式重绘定时器仅限静音轮询的 10 Hz
  与旁路 shimmer 的 30 Hz（33 ms）；`nih_plug_egui` 编辑器包装层仍会在每个
  更新帧请求重绘。
- **音频线程数据。** 峰值经 `Arc<AtomicF32>`；频谱快照每三块经无锁、预分配的
  三缓冲发布（三个按最大窗口预分配的固定槽位，各 16385 bin，外加单个打包
  原子索引保存 front/middle/back 与新鲜位）：音频线程在自有槽位就地写入后做
  一次原子 compare-exchange，无堆分配、无 `Arc` 克隆、无互斥锁；GUI 把最新
  槽位复制到自有快照（`SpectrumView::latest`）。GUI 线程除旁路/延迟原子、
  频谱快照副本与 `ParamSetter` 外不直接触碰模块状态。
- **预设栏。** 标题栏带预设栏；`PRESETS` 为空时绘制为预留的置灰槽位，而非
  可操作控件。

## 6 · 测试清单

`cargo test --workspace` 共 230 个单元测试（akifx lib）+ 31 个集成测试（12
`chain_test`、8 `full_chain`、5 `hardening`、6 `stft_engine`），外加 4 个文档
测试（3 通过、1 忽略）。承重项：

**立体声契约：** Crisp 默认 `Stereo` 模式有意去相关左右声道（两个独立噪声源；
`crisp_default_stereo_mode_decorrelates_channels`）。其余模块在相同 L/R 输入下
位一致；Crisp 的 `Mono` 模式按构造向两个声道送入同一噪声（`crisp.rs`
`process()`）。由于链级测试在宿主之外无法修改其默认模式，位一致断言中
Crisp 被旁路。

| 测试 | 断言 |
|---|---|
| `all_bypassed_produces_bit_identical_passthrough` | 旁路链位精确 |
| `stereo_consistency_identical_inputs` | 相同双声道输入经链后输出位一致（旁路 Sine Generator 与 Crisp；40 块 = 20 480 采样 > 链延迟 6 149；断言输出非静音）；Crisp 默认 `Stereo` 有意去相关由单独测试断言 |
| `crisp_default_stereo_mode_decorrelates_channels` | Crisp 默认 `StereoMode::Stereo`，相同输入下 L ≠ R |
| `latency_aligned_null_spectral_core` | 上报延迟 == fft（2048）；440 Hz / 15 kHz / DC 绝对增益 1.000 ± 0.01（不再预除增益；实测 0.999998–1.000000）；延迟对齐 RMSE < 0.05（实测 ≈ 1.1×10⁻⁵） |
| `no_nan_through_active_chain_with_noise` | 激活链 40 块输出有限且非静音（旁路 Sine Generator） |
| `extreme_gain_settings_stay_finite` | Gain 模块在 −30 / +30 dB 下对类噪声输入保持有限 |
| `stft_engine::*` | 恒等重构（绝对增益 1.000 ± 0.01，延迟对齐 RMSE < 0.05，512 点引擎实测 ≈ 4.4×10⁻⁵）、静音（< −120 dBFS）、440 Hz 相关性 ≥ 0.99、窗表数值、变化块长不 panic、非 hop 整除块长守恒 |
| `presets::*` | 表完整性、逐模块 ID 解析、表→sink 写入往返、Init 全重置契约（默认值 + 旁路，红线不触碰）；预设表为空时这些测试按空表通过 |
| `registry` / `full_chain` 结构测试 | 模块表、默认链、GUI 条目与测试保持同步；`chain_contains_11_modules`、`module_names_match_expected`、`global_bypass_param_contract`、`latency_sums_non_bypassed_modules`（全开链 = 6149：5 + 2048 + 2048 + 2048） |
| `steady_state_processing_has_zero_allocations` | 启用链（旁路 Sine Generator）携带 MIDI 事件跑 40 个立体声块并周期性跑单声道块，零堆分配 |
| MIDI / 旁路测试 | `process_forwards_all_input_midi_events`、`global_bypass_forwards_midi_and_keeps_audio_identical`、`latency_is_reported_while_globally_bypassed`、`global_bypass_exit_resets_module_state`、`bypass_reenable_does_not_replay_stale_spectral_audio` |
| 各模块单元测试 | 各模块行为（包络、滤波、声部、计量） |

参数值在宿主之外刻意不可写（nih-plug 将 `ParamMut` 保持为 crate 私有），
因此链级测试运行于默认参数，预设往返在表→sink 边界断言；GUI 的
`ParamSetter` 路径是通知宿主的写入口。
