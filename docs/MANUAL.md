# AkiFX User Manual

*AkiFX — an all-in-one FX rack for Windows and macOS (Linux source build), in the Aki "Mint Fresh" light theme.*

![AkiFX main window](../Assets/screenshot.png)

---

## 1 · Welcome

AkiFX bundles eleven effects into a single VST3/CLAP plugin and a standalone
application. Modules live in a rack you can reorder by dragging; every module
can be powered on or off independently; the whole chain has one global bypass
your DAW can automate. v1.0.0 is the final stable release — the project is no
longer maintained, but the release history stays downloadable and the source
stays open for forking.

This manual covers the interface, installation, every module, known
limitations, and troubleshooting. A companion document,
[TECHNICAL.md](TECHNICAL.md), explains the underlying signal processing.

## 2 · Interface

![Spectral Compressor view](../Assets/screenshot-spectrum.png)

| Region | What it does |
|---|---|
| Title bar | Brand wordmark with the signature star and subtitle; the **Preset** slot is a reserved, grayed-out placeholder (the factory preset table ships empty); the live **PDC** badge shows the total chain latency in samples contributed by the modules that are powered on. |
| Effect Rack (left) | The 11 modules in processing order, all visible at the default and minimum window sizes without a scrollbar. Each row has a power LED, a drag grip (≡), the processing position number, the module name, and a latency badge (e.g. `2048 smp`) when the module delays the signal. Click the LED to power the module on or off; click the name area to select it; drag the grip (≡) to reorder. Keyboard: Arrow Up/Down, PageUp/PageDown and Home/End move the selection. |
| Module card (right) | The selected module's name, a one-line introduction, its power toggle with an ACTIVE/BYPASSED label, and its parameters: solid-fill sliders (bipolar ranges and dB ranges with a neutral point fill from the neutral reference tick), segmented selectors for enum choices, and pill switches for booleans. Every visible parameter has a hover tooltip. The Spectral Compressor adds a live dark spectrum panel with its threshold curve overlaid on a labelled log-frequency grid. |
| Footer | **MASTER** section: global bypass pill (reads `GLOBAL BYPASS · ON` and uses the warning tint while engaged), master gain slider, L/R output meters (−60…+6 dBFS with a 0 dB reference tick; accent fill below 0 dB, deepened red above 0 dB, click to clear the latched clip bar), UI zoom button (`AUTO` or a percent), About. |

**Theme:** the interface uses the light **Mint Fresh** colour pack — cream-green
surfaces, ink-green text, deep-green accent (`#3D624C`). Slider fills are solid
accent colour. A powered-on module is marked by a deep-green
LED and a deep-green tinted row; a bypassed module has a muted grey LED and no
row tint. The spectrum panel keeps its dark contrast surface.

**Power semantics:** a bypassed module is skipped entirely and uses no CPU
(bit-identical passthrough). Re-enabling a module resets its delay buffers /
STFT state before it processes again; leaving global bypass resets the whole
chain, so audio from before the bypass cannot replay. The global bypass in the
footer turns the whole chain into a bit-identical straight wire while the
plugin stays loaded — automatable from the host; incoming MIDI is still
forwarded downstream while bypassed.

**Zoom:** fresh installs default to **AUTO** (`ui_zoom` = AUTO), which follows
the system display scale read on Windows (96 DPI = 1.0; other platforms report
1.0 and leave HiDPI scaling to the OS/DAW). AUTO multiplies both font sizes
and the default/minimum window sizes by that scale. The footer zoom button
cycles `AUTO → 60% → 80% → 100% → 125% → 150% → 200% → AUTO`; the default
window is 1280×800 design points with a 1040×680 design-point minimum.

## 3 · Installation

### Official release downloads

Get the latest build from the [releases page](https://github.com/AkiroMusic/AkiFX/releases/latest):

| Platform | Asset | Notes |
|---|---|---|
| Windows 10/11 x64 | `AkiFX-v1.0.0-windows-x64.zip` | Static C runtime — no Visual C++ Redistributable required |
| macOS universal (x86_64 + arm64) | `AkiFX-v1.0.0-macos-universal.zip` | Ad-hoc signed, not notarised |

Each zip contains `AkiFX.vst3`, `AkiFX.clap`, the standalone (`AkiFX.exe` on
Windows, `AkiFX.app` on macOS), `LICENSE`, the four `OFL-*.txt` font licence
texts and `BUILD-INFO.txt` at the archive root.

**Windows x64**

1. Extract the archive.
2. Copy `AkiFX.vst3` to `C:\Program Files\Common Files\VST3` and/or `AkiFX.clap` to `C:\Program Files\Common Files\CLAP`.
3. Run `AkiFX.exe` for the standalone application — no DAW required. It requests a 2048-sample audio period internally so shared-mode WASAPI devices do not trip oversized buffers; `--period-size`/`-p` overrides it.

**macOS (universal)**

1. Extract the archive.
2. Copy `AkiFX.vst3` to `~/Library/Audio/Plug-Ins/VST3` (or `/Library/Audio/Plug-Ins/VST3` for all users) and/or `AkiFX.clap` to `~/Library/Audio/Plug-Ins/CLAP` (or `/Library/Audio/Plug-Ins/CLAP`).
3. Run `AkiFX.app` for the standalone application.

The macOS builds are ad-hoc signed and not notarised. If macOS quarantines a
bundle, clear the attribute first:

```shell
xattr -dr com.apple.quarantine AkiFX.app
xattr -dr com.apple.quarantine AkiFX.vst3
xattr -dr com.apple.quarantine AkiFX.clap
```

**Linux (unofficial, source build only)** — not built or verified in CI.
Install the system development packages first (Debian/Ubuntu:
`libasound2-dev`, `libjack-jackd2-dev`, `libx11-dev`, plus any other X11 /
`pkg-config` packages your setup needs), then build from source below; the
standalone uses ALSA/JACK. Use of Linux is at your own risk.

### Building from source

Rust 1.88 or newer is required (MSVC toolchain on Windows; the repository pins
Rust 1.96.1 in `rust-toolchain.toml`). The first build fetches nih-plug from
the pinned revision.

```shell
git clone https://github.com/AkiroMusic/AkiFX.git
cd AkiFX
cargo xtask bundle akifx --release                  # Windows (and Linux)
cargo xtask bundle-universal akifx --release        # macOS (x86_64 + arm64)
```

Artifacts land in `target/bundled/`: `AkiFX.vst3/`, `AkiFX.clap` and the
standalone (`AkiFX.exe` on Windows, `AkiFX.app` on macOS). Run the test suite
with `cargo test --workspace`.

### System requirements

| | |
|---|---|
| Windows | Windows 10 or 11, x64. Static C runtime — no Visual C++ Redistributable required. |
| macOS | Universal build (`x86_64` + `arm64`). A specific minimum macOS version has not been verified; use a current macOS release. |
| Linux | Unofficial: source build only, not verified in CI. |
| Host | Any DAW supporting VST3 or CLAP; the standalone application needs no host. |

## 4 · Quick start

1. Insert AkiFX on a track. All modules start **bypassed** — the plugin is a straight wire.
2. Click the rack **LEDs** to enable the modules you need; power states, module order and zoom are saved with the project. The title-bar preset slot is reserved — v1.0.0 ships no factory presets.
3. Select a module and adjust its parameters on the right; hover any control for a tooltip. The Spectral Compressor's spectrum panel shows the threshold curve against your live signal.
4. Drag the grip (≡) on the left of a row to reorder the chain in real time; the insertion bar shows where the row will land.
5. Automate **Global Bypass** in the footer for A/B comparisons, and watch the **peak meters** for output level and clipping.

> No sound? Enable at least one module. Note that the Sine Generator is silent until it receives a MIDI NoteOn — it is not a free-running oscillator. Hearing SOS Morse code? That's the Safety Limiter warning that the signal crossed its threshold.

## 5 · Signal chain

Signal flows top to bottom in the rack order:

```
Sine Generator → Soft Vacuum → Crisp → Spectral Gate → Frequency Shift
  → Spectral Compressor → Crossover → Diopser → Buffr Glitch → Gain
  → Safety Limiter → output
```

Reordering the rack re-wires the chain; the number badge is the processing
position. Host delay compensation receives the sum of all powered modules'
latencies, re-reported dynamically within the same processing block whenever
it changes (including while globally bypassed).

## 6 · Control reference

Common behavior: drag the track to set a slider; double-click anywhere on a
slider row to reset it to its default; the mouse wheel over a slider row nudges
it (Shift = fine steps) without scrolling the parameter list; Left/Right arrow
keys adjust a focused slider (Shift = fine); holding Shift while dragging moves
at 1/5 speed. Every visible parameter has a hover tooltip.

| Module | Parameters (range) | What it does |
|---|---|---|
| **Sine Generator** | Level (−24…+6 dB), Fallback Frequency (20 Hz–20 kHz) | MIDI-controlled sine source. Silent (0.0 output) until a NoteOn arrives; the note sets pitch, velocity sets note gain, PolyPressure adjusts the active note's gain, and NoteOff ramps to silence with a 5 ms click-free envelope. Fallback Frequency seeds the frequency smoother before the first note. |
| **Soft Vacuum** | Drive (0–200%), Warmth (0–100%), Aura (0–100%, mapped internally to 0–π), Output Gain (−40…0 dB), Mix (0–100%), Oversampling (1× / 2× / 4× / 8× / 16×, default 2×) | Airwindows Hard Vacuum tube-style diode-bridge saturator. Drive above 100% adds up to 4 distortion stages; Lanczos3 oversampling keeps harmonics clean. |
| **Crisp** | Amount (0–100%), Mode (Soggy / Crispy), Stereo Mode (Mono / Stereo), RM LP Frequency & Resonance (5 Hz–22 kHz, Q 0.707–10), Noise HP/LP Frequency & Resonance (5 Hz–22 kHz, Q 0.707–10), Output (−24…0 dB), Wet Only (bool) | Ring-modulation noise exciter. Low-passes the input, ring-modulates it with filtered noise, and mixes the result. Mode `Soggy` modulates the whole waveform, `Crispy` only the positive half. `Stereo` (default) uses independent noise per channel (deliberately decorrelating L/R); `Mono` uses the same noise on both. Frequency readouts show `Disabled` at the bypass end of each filter's range. |
| **Spectral Gate** | Cutoff (0–1, shown in dB, default 0.6), Balance / Weak–Strong (0–1, default 0.7), Tilt (0–1, default 0.5), Enable Tilt (bool, default off) | Per-bin frequency-domain gate: bins above the upper threshold pass scaled by the strong gain, bins below the lower threshold pass scaled by the weak gain, and bins between are zeroed. DC passes, phase is untouched. `Enable Tilt` bends the thresholds across frequency. |
| **Frequency Shift** | Shift (−500…+500 Hz, default 0), Scale (0.25–3.0, default 1.0) | Remaps FFT bins: Scale compresses (<1) or expands (>1) bin positions, then Shift moves bins up or down (the Hz value is truncated to an integer before computing the bin shift). Produces metallic, inharmonic textures. |
| **Spectral Compressor** | Output (−50…+50 dB), Mix (0–100%), Window Size (64–32768 points, default 2048), Window Overlap (4×–32×, default 16×), Attack / Release (0–10000 ms, defaults 150 / 300 ms), threshold curve: Global Threshold (−100…+20 dB), Threshold Center (20 Hz–20 kHz), Threshold Slope (−36…+36 dB/oct), Threshold Curve (−24…+24 dB/oct²), SC Channel Link (0–100%, not wired — no effect); Downwards and Upwards: Offset (−50…+50 dB), Ratio (1:1–500:1), Hi-Freq Rolloff (0–100%), Knee (0–36 dB) | Independent realfft overlap-add spectral compressor with a Hann window, per-bin upward and downward compression driven by the threshold curve and envelope followers. Default 1025 bins (2048-point window); up to 16385 bins (32768-point window). The spectrum panel draws the live input spectrum with the downward threshold curve as a tuning surface. External sidechain is not implemented (see Known limitations). |
| **Crossover** | Band Count (2–5, default 2), Crossover 1–4 (40 Hz–20 kHz; defaults 200 Hz / 1 kHz / 5 kHz / 10 kHz), Band 1–5 Gain (−24…+24 dB, default 0 dB) | Splits the signal into 2–5 bands with Linkwitz-Riley 24 dB/oct IIR crossovers, applies per-band gain, and sums the bands back to stereo. Lower bands get all-pass phase compensation so the sum is transparent at 0 dB gains. The linear-phase FIR variant is deferred. |
| **Diopser** | Filter Stages (0–512, default 0), Filter Frequency (5 Hz–20 kHz, default 200 Hz), Resonance (Q 0.01–30, default 0.5), Spread (−5…+5 octaves, default 0), Spread Style (Octaves / Linear) | Up to 512 cascaded all-pass filter sections that rotate phase around the centre frequency; Spread offsets each stage's frequency. At high resonance the filter itself becomes the instrument. |
| **Buffr Glitch** | Dry Level (−∞…0 dB, default 0 dB), Velocity Sensitive (bool, default off), Octave Shift (−2…+2, default 0), Attack / Release / Crossfade (0–50 ms, each default 2 ms) | Records input into a ring buffer. Each MIDI NoteOn captures one period at the note frequency and loops it as a voice (up to 8 voices); polyphonic per-note volume (`PolyVolume`) automation is supported. Attack/Release shape the AR envelope and Crossfade smooths loop boundaries. |
| **Gain** | Gain (−30…+30 dB, default 0 dB, centred at the slider midpoint) | Clean master-output gain stage before the Safety Limiter, with logarithmic smoothing. |
| **Safety Limiter** | Threshold (−24…+12 dB, default 0 dB) | The fuse. When either channel exceeds the threshold or contains a non-finite sample, non-finite samples are replaced by silence and the module takes over with a 420 Hz SOS Morse-code alarm; once the input stays below the threshold, the original signal fades back in (fade starts after 500 ms, ends at 2000 ms). |

## 7 · Known limitations

- **Spectral Compressor sidechain input is not implemented** — only the internal threshold mode (pink-noise offset) is active; no external sidechain audio input is routed. The `SC Channel Link` parameter is present but not wired, so it has no audible effect.
- **Crossover linear-phase FIR variant is deferred** — only the Linkwitz-Riley 24 dB/oct IIR path is implemented.
- **Factory preset table is empty** — the title-bar preset bar slot is reserved and grayed out; v1.0.0 contains no factory presets. The preset application machinery exists (and still never touches master gain, the limiter, or global bypass by design) so a fork can populate the table as a data-only change.
- **Linux is unofficial** — source build only, not verified in CI; it requires system development packages such as `libasound2-dev`, `libjack-jackd2-dev` and `libx11-dev` (Debian/Ubuntu names).
- **macOS builds are ad-hoc signed, not notarised** — first launch may require clearing the quarantine attribute with `xattr -dr com.apple.quarantine`.

## 8 · Troubleshooting

- **No sound after loading** — every module ships bypassed. Check the module LEDs first, then the global bypass pill. Remember the Sine Generator stays silent until a MIDI NoteOn arrives.
- **Enabling Sine Generator gives no tone** — it is a MIDI-controlled source, not a free-running oscillator: send it a MIDI note. The Fallback Frequency only seeds the frequency smoother before the first note.
- **The meters move but levels look small** — meters are peak dBFS on a −60…+6 scale; the 0 dB tick is full scale, not the top of the bar (the bar extends to +6 dB).
- **Latency changed after reordering or editing** — Spectral Gate and Frequency Shift delay by 2048 samples each (one FFT frame, the true signal delay); Spectral Compressor delays by its window length (default 2048); Soft Vacuum delays by its oversampler kernel latency (0 at 1×, 5 samples at 2×, 8 at 4×, 10 at 8×, 11 at 16×). The `PDC` badge shows the sum for the powered-on modules; leave plugin delay compensation enabled in your DAW.
- **Standalone has no input** — inputs are never auto-connected (feedback protection); pick one explicitly with `--input-device` if you need to process a live source.
- **Plugin scan fails** — delete the `.vst3` folder and re-extract; a partial copy is the usual culprit. On macOS also clear the quarantine attribute (see Installation).
- **Hearing SOS Morse code** — the Safety Limiter is engaged because the signal crossed its threshold (or a non-finite sample appeared). Lower the level upstream or raise its threshold.
- **The null test numbers** — with the spectral callback neutral, absolute unity gain (1.000 ± 0.01 at 440 Hz, 15 kHz and DC) and latency-aligned reconstruction error ≈ 4.7×10⁻⁴ (window ripple floor, ~1/FFT-size, inaudible). See TECHNICAL.md for the test inventory.

## 9 · Specifications

| | |
|---|---|
| Formats | VST3, CLAP, standalone |
| Platforms | Windows 10/11 x64 (official); macOS universal `x86_64` + `arm64` (official, minimum version not verified); Linux source build (unofficial, not verified in CI) |
| Channels | Stereo in / stereo out (32-bit float); a mono (1-in / 1-out) layout is also accepted |
| Sample rates | Follows the host / audio device |
| Latency | Spectral Gate / Frequency Shift: 2048 samples each; Spectral Compressor: window length (default 2048); Soft Vacuum: oversampler kernel latency (0 at 1×, 5 at 2×, 8 at 4×, 10 at 8×, 11 at 16×). Total = sum of powered-on modules; reported dynamically, including while globally bypassed |
| Spectral Gate / Frequency Shift engine | Shared STFT engine: 2048-point FFT, 4× overlap, Hann window, one FFT-frame (2048-sample) true delay, output-side unity-gain compensation |
| Spectral Compressor engine | Independent realfft overlap-add: window 64–32768 (default 2048), overlap 4×–32× (default 16×), Hann window, 1025 bins default / 16385 bins maximum, latency = window length |
| MIDI | MIDI input and MIDI output (notes, velocity, poly/channel pressure, per-note expression, CC, pitch bend, program change). Input events are broadcast to every enabled module and forwarded unchanged to the plugin's MIDI output (also during global bypass); host modulation bookkeeping events are not echoed |
| Real-time safety | After `initialize()`: no heap allocation and no panic in steady-state processing; the audio-thread module-order read holds a short allocation-free lock; spectrum snapshots publish through a lock-free pre-allocated triple buffer. Buffers only grow on host contract violations (block larger than the initialized max block size, or more MIDI events per block than pre-allocated) |
| Presets | Preset-bar slot reserved; factory preset table empty (no factory presets) |
| State | All parameters + module order + per-module power state + UI zoom, saved by the host |
| Fonts | Plus Jakarta Sans (Regular / Medium / SemiBold), Fraunces 72pt (SemiBold / Italic), IBM Plex Mono (Regular / Medium / SemiBold), Noto Sans SC (Regular, CJK fallback) — all SIL OFL 1.1; licence texts in `akifx/assets/fonts/OFL-*.txt` and in every release zip root |
| License | GPL-3.0 (see LICENSE); bundled fonts under the SIL OFL 1.1 |

---

# AkiFX 用户手册（中文）

*AkiFX —— 面向 Windows 与 macOS（Linux 为源码构建）的一体化效果机架，Aki「Mint Fresh」浅色主题。*

![AkiFX 主界面](../Assets/screenshot.png)

---

## 1 · 欢迎

AkiFX 将十一个效果模块集成到一个 VST3/CLAP 插件与独立程序中。机架支持拖拽排序，每个模块可独立开关，整链另有全局旁路可供宿主自动化。v1.0.0 是最终稳定版——项目此后不再维护，但发布历史保持可下载、源码保持开源，欢迎 fork。

本文介绍界面、安装、每个模块、已知限制与故障排查；底层实现见 [TECHNICAL.md](TECHNICAL.md)。

## 2 · 界面

![Spectral Compressor 视图](../Assets/screenshot-spectrum.png)

| 区域 | 功能 |
|---|---|
| 标题栏 | 带标志星标的品牌字标与副标题；**Preset** 槽位是预留的置灰占位符（工厂预设表为空）；**PDC** 徽标实时显示已启用模块贡献的整链延迟（采样数）。 |
| Effect Rack（左） | 按处理顺序排列的 11 个模块；默认与最小窗口尺寸下全部可见，无滚动条。每行含电源 LED、拖拽手柄（≡）、处理位置编号、模块名，以及会延迟信号的模块的延迟徽标（如 `2048 smp`）。点击 LED 开关电源，点击名称区选中，拖动把手（≡）重排。键盘：上下方向键、PageUp/PageDown 与 Home/End 移动选中项。 |
| 模块卡（右） | 选中模块的名称、一句介绍、电源开关与 ACTIVE/BYPASSED 状态；参数为实色填充滑杆（双极量程与带中性点的 dB 量程从中性参考刻度展开填充）、枚举分段选择器、布尔药丸开关。所有可见参数都有悬停提示。Spectral Compressor 额外带深色频谱面板，在带标注的对数频率网格上实时叠加门限曲线。 |
| 底栏 | **MASTER** 区：全局旁路药丸（接通时显示 `GLOBAL BYPASS · ON` 并使用警示色）、主增益滑杆、L/R 输出电平表（−60…+6 dBFS，带 0 dB 参考刻度；0 dB 以下为 accent 填充，以上转为加深红；点击清除过载锁存条）、界面缩放按钮（`AUTO` 或百分比）、About。 |

**主题**：界面采用浅色 **Mint Fresh** 配色——奶绿表面、墨绿文字、深绿强调色（`#3D624C`）。滑杆为实色 accent 填充。已启用模块以深绿 LED 与深绿行底色标记；旁路模块为灰色 LED 且无行底色。频谱面板保留深色对比表面。

**电源语义**：旁路模块完全跳过、不消耗 CPU（位一致直通）。重新启用模块时，先复位其延迟缓冲 / STFT 状态再处理；退出全局旁路时复位整条链，旁路前的音频不会重放。底栏全局旁路在插件保持加载的状态下把整链变成位一致直通线，可由宿主自动化；旁路期间输入 MIDI 仍继续向下游转发。

**缩放**：全新安装默认 **AUTO**（`ui_zoom` = AUTO），跟随 Windows 上读取的系统显示缩放（96 DPI = 1.0；其他平台返回 1.0，HiDPI 缩放交给系统/宿主）。AUTO 同时按该缩放系数放大字号以及默认/最小窗口尺寸。底栏缩放按钮循环 `AUTO → 60% → 80% → 100% → 125% → 150% → 200% → AUTO`；默认窗口 1280×800 设计点，最小 1040×680 设计点。

## 3 · 安装

### 官方发布下载

从 [Releases 页面](https://github.com/AkiroMusic/AkiFX/releases/latest) 获取最新构建：

| 平台 | 资产 | 说明 |
|---|---|---|
| Windows 10/11 x64 | `AkiFX-v1.0.0-windows-x64.zip` | 静态 C 运行时——无需安装 Visual C++ Redistributable |
| macOS universal（x86_64 + arm64） | `AkiFX-v1.0.0-macos-universal.zip` | ad-hoc 签名，未经公证 |

每个 zip 根目录均含 `AkiFX.vst3`、`AkiFX.clap`、独立程序（Windows 为 `AkiFX.exe`，macOS 为 `AkiFX.app`）、`LICENSE`、四份 `OFL-*.txt` 字体许可文本与 `BUILD-INFO.txt`。

**Windows x64**

1. 解压归档。
2. 将 `AkiFX.vst3` 复制到 `C:\Program Files\Common Files\VST3`，和/或将 `AkiFX.clap` 复制到 `C:\Program Files\Common Files\CLAP`。
3. 运行 `AkiFX.exe` 即为独立程序，无需 DAW。它内部默认请求 2048 采样音频周期，避免共享模式 WASAPI 设备触发超大缓冲；可用 `--period-size`/`-p` 覆盖。

**macOS（universal）**

1. 解压归档。
2. 将 `AkiFX.vst3` 复制到 `~/Library/Audio/Plug-Ins/VST3`（或所有用户可用的 `/Library/Audio/Plug-Ins/VST3`），和/或将 `AkiFX.clap` 复制到 `~/Library/Audio/Plug-Ins/CLAP`（或 `/Library/Audio/Plug-Ins/CLAP`）。
3. 运行 `AkiFX.app` 即为独立程序。

macOS 构建采用 ad-hoc 签名、未经公证。若被 macOS 隔离，请先移除隔离属性：

```shell
xattr -dr com.apple.quarantine AkiFX.app
xattr -dr com.apple.quarantine AkiFX.vst3
xattr -dr com.apple.quarantine AkiFX.clap
```

**Linux（非官方，仅源码构建）** —— 未在 CI 构建或验证。请先安装系统开发包（Debian/Ubuntu：`libasound2-dev`、`libjack-jackd2-dev`、`libx11-dev`，以及你的环境所需的其他 X11 / `pkg-config` 包），再用下方命令从源码构建；独立程序使用 ALSA/JACK。Linux 使用风险自负。

### 从源码构建

需要 Rust 1.88 或更新版本（Windows 使用 MSVC 工具链；仓库通过 `rust-toolchain.toml` 固定为 Rust 1.96.1）。首次构建会拉取锁定版本的 nih-plug。

```shell
git clone https://github.com/AkiroMusic/AkiFX.git
cd AkiFX
cargo xtask bundle akifx --release                  # Windows（及 Linux）
cargo xtask bundle-universal akifx --release        # macOS（x86_64 + arm64）
```

产物位于 `target/bundled/`：`AkiFX.vst3/`、`AkiFX.clap` 与独立程序（Windows 为 `AkiFX.exe`，macOS 为 `AkiFX.app`）。运行测试：`cargo test --workspace`。

### 系统要求

| | |
|---|---|
| Windows | Windows 10 或 11，x64。静态 C 运行时——无需安装 Visual C++ Redistributable。 |
| macOS | Universal 构建（`x86_64` + `arm64`）。具体最低 macOS 版本尚未验证；请使用较新的正式版 macOS。 |
| Linux | 非官方：仅源码构建，未在 CI 验证。 |
| 宿主 | 任意支持 VST3 或 CLAP 的 DAW；独立程序无需宿主。 |

## 4 · 快速上手

1. 在音轨上插入 AkiFX。所有模块默认**旁路**——插件等价于直通线。
2. 点击机架 **LED** 启用需要的模块；电源状态、模块顺序与缩放随工程保存。标题栏预设槽位为预留槽位——v1.0.0 不含任何工厂预设。
3. 选中模块后在右侧调整参数；悬停任意控件可看提示。Spectral Compressor 的频谱面板实时显示门限曲线与信号的关系。
4. 拖动每行左侧的把手（≡）实时重排处理链；插入指示条会显示行的落点。
5. 自动化底栏 **Global Bypass** 做 A/B 对比，用**峰值表**监视输出电平与削波。

> 没有声音？先启用至少一个模块。注意 Sine Generator 在收到 MIDI NoteOn 前保持静音——它不是自由振荡器。听到 SOS 摩尔斯电码？那是 Safety Limiter 在提示信号越过了门限。

## 5 · 信号链

信号按机架顺序自上而下流动：

```
Sine Generator → Soft Vacuum → Crisp → Spectral Gate → Frequency Shift
  → Spectral Compressor → Crossover → Diopser → Buffr Glitch → Gain
  → Safety Limiter → 输出
```

拖拽排序即重新接线，数字徽标即处理位置。宿主 PDC 收到的是所有已启用模块延迟之和，并随变化在同一处理块内动态重新上报（全局旁路期间同样保持上报）。

## 6 · 控件参考

通用操作：在轨道上拖动设定滑杆；双击滑杆行任意位置恢复默认；鼠标悬停在滑杆行上滚动滚轮微调（Shift 为细步）且不会滚动参数列表；聚焦滑杆后左右方向键调整（Shift 为细步）；拖动时按住 Shift 以 1/5 速度精调。所有可见参数都有悬停提示。

| 模块 | 参数（量程） | 作用 |
|---|---|---|
| **Sine Generator** | 电平 Level（−24…+6 dB）、Fallback 频率（20 Hz–20 kHz） | MIDI 控制的正弦音源。收到 NoteOn 前静音（输出 0.0）；音符决定音高，力度决定音符增益，PolyPressure 调整当前音符增益，NoteOff 以 5 ms 无爆音包络渐至静音。Fallback 频率只在首个音符之前为频率平滑器设初值。 |
| **Soft Vacuum** | Drive（0–200%）、Warmth（0–100%）、Aura（0–100%，内部映射到 0–π）、Output Gain（−40…0 dB）、Mix（0–100%）、过采样（1× / 2× / 4× / 8× / 16×，默认 2×） | Airwindows Hard Vacuum 真空管式二极管桥饱和。Drive 超过 100% 最多叠加 4 级失真；Lanczos3 过采样保持谐波干净。 |
| **Crisp** | Amount（0–100%）、Mode（Soggy / Crispy）、Stereo Mode（Mono / Stereo）、RM LP 频率与共振（5 Hz–22 kHz，Q 0.707–10）、Noise HP/LP 频率与共振（5 Hz–22 kHz，Q 0.707–10）、Output（−24…0 dB）、Wet Only（布尔） | 环形调制噪声激励器。输入先低通，再与滤波噪声环形调制后混合。`Soggy` 调制整个波形，`Crispy` 仅调制正半周。`Stereo`（默认）左右声道使用独立噪声（有意去相关）；`Mono` 两声道使用同一噪声。滤波频率在各自范围的关闭端显示 `Disabled`。 |
| **Spectral Gate** | Cutoff（0–1，以 dB 显示，默认 0.6）、Balance / Weak–Strong（0–1，默认 0.7）、Tilt（0–1，默认 0.5）、Enable Tilt（布尔，默认关） | 频域逐 bin 门：高于上门限的 bin 以强增益通过，低于下门限的 bin 以弱增益通过，中间区间的 bin 置零。DC 直通，相位不变。`Enable Tilt` 让门限随频率倾斜。 |
| **Frequency Shift** | Shift（−500…+500 Hz，默认 0）、Scale（0.25–3.0，默认 1.0） | 重映射 FFT bin：Scale 压缩（<1）或扩张（>1）bin 位置，随后 Shift 上下搬移 bin（Hz 数值先截断为整数再计算 bin 偏移）。产生金属、非谐波质感。 |
| **Spectral Compressor** | Output（−50…+50 dB）、Mix（0–100%）、Window Size（64–32768 点，默认 2048）、Window Overlap（4×–32×，默认 16×）、Attack / Release（0–10000 ms，默认 150 / 300 ms）、门限曲线：Global Threshold（−100…+20 dB）、Threshold Center（20 Hz–20 kHz）、Threshold Slope（−36…+36 dB/oct）、Threshold Curve（−24…+24 dB/oct²）、SC Channel Link（0–100%，未接线——无效果）；Downwards 与 Upwards：Offset（−50…+50 dB）、Ratio（1:1–500:1）、Hi-Freq Rolloff（0–100%）、Knee（0–36 dB） | 独立 realfft 重叠相加频谱压缩器，Hann 窗，基于门限曲线与包络跟随器的逐 bin 上行/下行压缩。默认 1025 bins（2048 点窗口），最大 16385 bins（32768 点窗口）。频谱面板绘制实时输入频谱与下行门限曲线作为调参面。外部侧链未实现（见已知限制）。 |
| **Crossover** | Band Count（2–5，默认 2）、Crossover 1–4（40 Hz–20 kHz；默认 200 Hz / 1 kHz / 5 kHz / 10 kHz）、Band 1–5 Gain（−24…+24 dB，默认 0 dB） | 以 Linkwitz-Riley 24 dB/oct IIR 分频器拆成 2–5 段，施加逐段增益后将各段加回立体声。较低频段带全通相位补偿，0 dB 增益时求和透明。线性相位 FIR 变体暂缓。 |
| **Diopser** | Filter Stages（0–512，默认 0）、Filter Frequency（5 Hz–20 kHz，默认 200 Hz）、Resonance（Q 0.01–30，默认 0.5）、Spread（−5…+5 倍频程，默认 0）、Spread Style（Octaves / Linear） | 最多 512 级全通滤波器级联，围绕中心频率旋转相位；Spread 偏移每级的频率。高共振时滤波器本身即乐器。 |
| **Buffr Glitch** | Dry Level（−∞…0 dB，默认 0 dB）、Velocity Sensitive（布尔，默认关）、Octave Shift（−2…+2，默认 0）、Attack / Release / Crossfade（0–50 ms，各默认 2 ms） | 输入持续录入环形缓冲。每次 MIDI NoteOn 按音符频率捕获一个周期并作为一个声部循环（最多 8 个声部）；支持逐音符音量（`PolyVolume`）自动化。Attack/Release 塑造 AR 包络，Crossfade 平滑循环边界。 |
| **Gain** | Gain（−30…+30 dB，默认 0 dB，0 dB 位于滑杆中点） | Safety Limiter 之前的纯净主输出增益级，带对数平滑。 |
| **Safety Limiter** | Threshold（−24…+12 dB，默认 0 dB） | 保险丝。任一通道超过门限或出现非有限采样时，非有限采样被替换为静音，模块以 420 Hz SOS 摩尔斯电码告警音接管输出；输入持续低于门限后原信号渐回（500 ms 开始淡入，2000 ms 完成）。 |

## 7 · 已知限制

- **Spectral Compressor 的侧链输入未实现** —— 仅内部门限模式（粉噪偏移）工作，没有路由外部侧链音频输入。`SC Channel Link` 参数存在但未接线，因此没有听觉效果。
- **Crossover 的线性相位 FIR 变体暂缓** —— 仅实现了 Linkwitz-Riley 24 dB/oct IIR 路径。
- **工厂预设表为空** —— 标题栏预设槽位是预留的置灰占位符；v1.0.0 不含任何工厂预设。预设应用机制仍然存在（按设计绝不触碰主增益、限制器或全局旁路），fork 只需填充数据表即可启用。
- **Linux 非官方** —— 仅源码构建，未在 CI 验证；需要 `libasound2-dev`、`libjack-jackd2-dev`、`libx11-dev` 等系统开发包（Debian/Ubuntu 名称）。
- **macOS 构建为 ad-hoc 签名，未经公证** —— 首次启动可能需要用 `xattr -dr com.apple.quarantine` 清除隔离属性。

## 8 · 故障排查

- **加载后无声** —— 所有模块默认旁路。先看模块 LED，再看全局旁路药丸。注意 Sine Generator 在收到 MIDI NoteOn 前保持静音。
- **启用 Sine Generator 没有声音** —— 它是 MIDI 控制音源，不是自由振荡器：请发送 MIDI 音符。Fallback 频率只在首个音符之前为频率平滑器设初值。
- **电平表数值偏小** —— 电平表是 −60…+6 的峰值 dBFS；0 dB 刻度是满量程，不是条顶端（条上报到 +6 dB）。
- **排序或编辑后延迟变化** —— Spectral Gate 与 Frequency Shift 各延迟 2048 采样（一个 FFT 帧，即真实信号延迟）；Spectral Compressor 延迟等于窗口长度（默认 2048）；Soft Vacuum 延迟为过采样核延迟（1× 为 0，2× 为 5 samples，4× 为 8，8× 为 10，16× 为 11）。`PDC` 徽标显示已启用模块之和；请保持 DAW 的插件延迟补偿开启。
- **独立程序无输入** —— 输入永远不会自动连接（防啸叫）；需要处理实时信号时用 `--input-device` 显式选择。
- **插件扫描失败** —— 删除 `.vst3` 目录重新解压；拷贝不完整是最常见原因。macOS 上还请清除隔离属性（见安装）。
- **听到 SOS 摩尔斯电码** —— Safety Limiter 因信号越过门限（或出现非有限采样）而启动。降低上游电平或提高其门限。
- **零测试（null test）数值** —— 频谱回调中性时，绝对单位增益（440 Hz、15 kHz、DC 均为 1.000 ± 0.01），真实延迟处重构误差约 4.7×10⁻⁴（窗纹波底线，约 1/FFT 长度，不可闻）。测试清单见 TECHNICAL.md。

## 9 · 规格

| | |
|---|---|
| 格式 | VST3、CLAP、独立程序 |
| 平台 | Windows 10/11 x64（官方）；macOS universal `x86_64` + `arm64`（官方，最低版本未验证）；Linux 源码构建（非官方，未在 CI 验证） |
| 声道 | 立体声入 / 立体声出（32-bit 浮点）；也接受单声道（1 入 / 1 出）布局 |
| 采样率 | 跟随宿主 / 音频设备 |
| 延迟 | Spectral Gate / Frequency Shift 各 2048 采样；Spectral Compressor 为窗口长度（默认 2048）；Soft Vacuum 为过采样核延迟（1× 为 0，2× 为 5，4× 为 8，8× 为 10，16× 为 11）。总值为已启用模块之和；动态上报宿主，全局旁路期间同样保持上报 |
| Spectral Gate / Frequency Shift 引擎 | 共享 STFT 引擎：2048 点 FFT、4× 重叠、Hann 窗、一个 FFT 帧（2048 采样）真实延迟、输出侧单位增益补偿 |
| Spectral Compressor 引擎 | 独立 realfft 重叠相加：窗口 64–32768（默认 2048）、重叠 4×–32×（默认 16×）、Hann 窗、默认 1025 bins / 最大 16385 bins，延迟 = 窗口长度 |
| MIDI | MIDI 输入与 MIDI 输出（音符、力度、复音/通道压力、逐音符表达、CC、弯音、音色切换）。输入事件广播给所有已启用模块，并原样转发到插件的 MIDI 输出（全局旁路期间同样转发）；宿主调制记账类事件不回显 |
| 实时安全 | `initialize()` 之后：稳态处理无堆分配、无 panic；音频线程的模块顺序读取持有一把短且无分配的锁；频谱快照经无锁预分配三缓冲发布。仅当宿主违约（块长超过初始化的最大块长，或单块 MIDI 事件数超过预分配）时缓冲才增长 |
| 预设 | 预设槽位预留；工厂预设表为空（不含工厂预设） |
| 状态 | 全部参数 + 模块顺序 + 逐模块电源状态 + 界面缩放，由宿主保存 |
| 字体 | Plus Jakarta Sans（Regular / Medium / SemiBold）、Fraunces 72pt（SemiBold / Italic）、IBM Plex Mono（Regular / Medium / SemiBold）、Noto Sans SC（Regular，CJK 回退）——均为 SIL OFL 1.1；许可文本位于 `akifx/assets/fonts/OFL-*.txt` 与每个发布 zip 根目录 |
| 许可 | GPL-3.0（见 LICENSE）；内置字体采用 SIL OFL 1.1 许可 |
