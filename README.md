# AkiFX

[![Website](https://img.shields.io/badge/site-akiromusic.github.io-6D82FF)](https://akiromusic.github.io/AkiFX/)
[![Release](https://img.shields.io/github/v/release/AkiroMusic/AkiFX?style=flat-square&label=release&color=3D624C)](https://github.com/AkiroMusic/AkiFX/releases/latest)
[![License](https://img.shields.io/badge/license-GPL--3.0-6D82FF)](LICENSE)

> **v1.0.0 — Final stable release**
> Last planned release. The project is no longer maintained: no further updates are planned. The code and release history stay open source, downloadable and forkable.

**A free, open-source all-in-one effects rack for your DAW** — 11 core effect modules consolidated into a single VST3/CLAP plugin with one chain, one interface.

AkiFX unifies the core effects of two well-known open-source projects into a single instrument-grade effect chain: **[SpectralSuite](https://github.com/andrewreeman/SpectralSuite)** by Andrew Reeman (a C++/JUCE spectral processing suite) and the **[nih-plug](https://github.com/robbert-vdh/nih-plug)** framework's official plugin collection by Robbert van der Helm. Every module has been calibrated against its upstream source so that, at default settings, it sounds like the original.

- **Formats**: VST3 · CLAP · Standalone (WASAPI on Windows, CoreAudio on macOS, ALSA/JACK on Linux)
- **Platforms**: Windows 10/11 x64 (official) · macOS universal, `x86_64` + `arm64` (official) · Linux source build (unofficial, not verified in CI)
- **License**: GPLv3

![AkiFX](Assets/screenshot.png)

---

## Highlights

- **One plugin, 11 effects** — spectral processors, saturation, dynamics, a resonance sweep, glitch and mastering tools in one insert slot.
- **Free module ordering** — drag-and-drop the processing chain in real time; reorderings persist with your project.
- **Per-module power switches** — bypassed modules are skipped entirely (zero CPU) with a bit-identical passthrough guarantee; a re-enabled module resets its delay buffers / STFT state before processing again; power states are saved with the session.
- **Global bypass** — one host-automatable button turns the whole plugin into a bit-identical straight wire; leaving global bypass resets the chain so stale audio from before the bypass cannot replay. MIDI events are still forwarded while bypassed.
- **Preset bar slot reserved** — the title-bar preset slot is present as a grayed-out placeholder; the factory preset table for v1.0.0 ships empty (no factory presets). The preset machinery never touches master gain, the limiter or global bypass by design, so future forks can populate the table as a data-only change.
- **Live output metering** — stereo peak meters (−60…+6 dBFS, 0 dB reference, clip latch) fed from the audio thread.
- **Spectrum view** — the Spectral Compressor draws its live input spectrum with the threshold curve overlaid on a labeled log-frequency grid; snapshots publish through a lock-free pre-allocated triple buffer, so tune thresholds by eye with no audio-thread lock or allocation.
- **Correct plug-in delay compensation** — algorithmic latency is reported dynamically and updates within the same processing block whenever it changes.
- **Full MIDI support with passthrough** — notes, CC, pitch bend, polyphonic pressure, channel pressure, program change and per-note expression are broadcast to every enabled module, and every incoming MIDI event is forwarded unchanged to the plugin's MIDI output (also while global bypass is engaged), so a downstream instrument or MIDI monitor keeps receiving it.
- **Real-time safe** — after `initialize()`, steady-state processing performs no heap allocation and no panic; the only audio-thread lock is the short, allocation-free module-order read, and spectrum snapshots publish through a lock-free pre-allocated triple buffer. Buffers only grow on host contract violations (blocks larger than the initialized max block size, or more MIDI events per block than pre-allocated).
- **Mint Fresh light theme** — cream-green base, ink-green text, solid deep-green slider fills and a deep-green active-row tint, darker parameter labels, larger type throughout, and a rack that shows all 11 rows without a scrollbar at the default and minimum window sizes. Three-family type system (Plus Jakarta Sans · Fraunces · IBM Plex Mono) with Noto Sans SC as the CJK fallback — all OFL. Fresh installs default to **AUTO** zoom, which follows the system display scale read on Windows (96 DPI = 1.0; other platforms report 1.0 and leave HiDPI scaling to the OS/DAW); the footer zoom button cycles AUTO / 60–200%.

---

## The Modules

| # | Module | Origin | Description |
|---|---|---|---|
| 1 | **Sine Generator** | nih-plug `sine` | MIDI-triggered sine source: silent until a NoteOn, velocity/pressure gain control, fallback frequency and a 5 ms click-free envelope |
| 2 | **Soft Vacuum** | nih-plug `soft_vacuum` (Airwindows Hard Vacuum) | Multi-stage diode-bridge saturator with 1×–16× Lanczos3 oversampling |
| 3 | **Crisp** | nih-plug `crisp` | Noise ring-modulation high-frequency exciter |
| 4 | **Spectral Gate** | SpectralSuite | Frequency-domain gate with energy-weighted band retention and threshold tilt |
| 5 | **Frequency Shift** | SpectralSuite | Uniform bin shift and spectral scaling for metallic, inharmonic textures |
| 6 | **Spectral Compressor** | nih-plug `spectral_compressor` | Per-bin upward/downward compression — default 1025 bins (2048-point FFT), up to 16385 bins (32768-point window); live spectrum + threshold curve view |
| 7 | **Crossover** | nih-plug `crossover` | Linkwitz-Riley 24 dB/oct 2–5-band IIR splitter with phase compensation and per-band gains; the linear-phase FIR variant is deferred |
| 8 | **Diopser** | nih-plug `diopser` | Up to 512 cascaded all-pass filters — a phase-rotation resonance sweep |
| 9 | **Buffr Glitch** | nih-plug `buffr_glitch` | MIDI-triggered buffer repeats/stutter with 8 voices and per-note volume automation |
| 10 | **Gain** | nih-plug `gain` | Clean ±30 dB gain stage with click-free smoothing |
| 11 | **Safety Limiter** | nih-plug `safety_limiter` | The fuse: over-threshold or non-finite (NaN/Inf) input triggers the SOS Morse-code alarm |

---

## Installation

### Official release downloads

Grab the latest build from the [releases page](https://github.com/AkiroMusic/AkiFX/releases/latest):

| Platform | Asset | Notes |
|---|---|---|
| Windows 10/11 x64 | `AkiFX-v1.0.0-windows-x64.zip` | Static C runtime — no Visual C++ Redistributable required |
| macOS universal (Intel + Apple Silicon) | `AkiFX-v1.0.0-macos-universal.zip` | Ad-hoc signed, not notarised |

Each zip contains the plug-in bundles, `LICENSE`, the four `OFL-*.txt` font licence texts and `BUILD-INFO.txt` at the archive root.

**Windows x64** — copy `AkiFX.vst3` to `C:\Program Files\Common Files\VST3` and/or `AkiFX.clap` to `C:\Program Files\Common Files\CLAP`; run `AkiFX.exe` for the standalone application.

**macOS (universal)** — copy `AkiFX.vst3` to `~/Library/Audio/Plug-Ins/VST3` (or `/Library/Audio/Plug-Ins/VST3` for all users) and/or `AkiFX.clap` to `~/Library/Audio/Plug-Ins/CLAP` (or `/Library/Audio/Plug-Ins/CLAP`); run `AkiFX.app` for the standalone application. The build is ad-hoc signed and not notarised; if macOS quarantines a bundle, clear the attribute first:

```shell
xattr -dr com.apple.quarantine AkiFX.app
xattr -dr com.apple.quarantine AkiFX.vst3
xattr -dr com.apple.quarantine AkiFX.clap
```

**Linux (unofficial, source build only)** — not built or verified in CI. Install the system development packages first (Debian/Ubuntu: `libasound2-dev`, `libjack-jackd2-dev`, `libx11-dev`, plus any other X11/`pkg-config` packages your setup needs), then build from source with the command below; the standalone uses ALSA/JACK.

### Build from source

Rust 1.88+ (MSVC toolchain on Windows; the repository pins Rust 1.96.1 in `rust-toolchain.toml`). The first build fetches nih-plug from the pinned revision.

```shell
git clone https://github.com/AkiroMusic/AkiFX.git
cd AkiFX
cargo xtask bundle akifx --release                  # Windows
cargo xtask bundle-universal akifx --release        # macOS (x86_64 + arm64)
```

Artifacts land in `target/bundled/`:

| Format | File | Install to |
|---|---|---|
| VST3 | `AkiFX.vst3/` | `C:\Program Files\Common Files\VST3` (Windows) · `~/Library/Audio/Plug-Ins/VST3` or `/Library/Audio/Plug-Ins/VST3` (macOS) |
| CLAP | `AkiFX.clap` | `C:\Program Files\Common Files\CLAP` (Windows) · `~/Library/Audio/Plug-Ins/CLAP` or `/Library/Audio/Plug-Ins/CLAP` (macOS) |
| Standalone | `AkiFX.exe` (Windows) / `AkiFX.app` (macOS) | Run directly, no DAW required |

Run the test suite:

```shell
cargo test --workspace
```

### System requirements

| | |
|---|---|
| Windows | Windows 10 or 11, x64. Static C runtime — no Visual C++ Redistributable required. |
| macOS | Universal build (`x86_64` + `arm64`). A specific minimum macOS version has not been verified; use a current macOS release. |
| Linux | Not officially supported: source build only, not verified in CI. |
| Host | Any DAW that loads VST3 or CLAP for the plug-in formats; the standalone application needs no host. |

### Quick Start

1. Load **AkiFX** on a track. All modules start **bypassed** — the plugin is a straight wire.
2. Click the rack **LEDs** to enable the modules you need (states persist with the project). The title-bar preset slot is reserved — v1.0.0 ships no factory presets.
3. Select a module to edit its **parameters** on the right; hover any control for a tooltip. Booleans are pill switches, enums are segmented selectors, numbers are solid-fill sliders (bipolar ranges fill from the neutral point).
4. **Drag the handles** on the left of each row to reorder the chain in real time.
5. Use **GLOBAL BYPASS** in the bottom strip to A/B the whole chain, and the **peak meters** to watch your output level.

> No sound? Light at least one module. Hearing SOS Morse code? That's the Safety Limiter telling you something upstream is clipping.

---

## Latency & PDC

Spectral modules carry algorithmic latency which is reported to the host and re-reported **within the same processing block** whenever it changes (toggling modules, resizing STFT windows, changing oversampling). The global `PDC` total is the sum of the latencies of all enabled modules. No manual compensation required.

| Modules | Latency |
|---|---|
| Spectral Gate / Frequency Shift | 2048 samples (one FFT frame — the true signal delay) |
| Spectral Compressor | window length (default 2048) |
| Soft Vacuum | oversampler kernel latency (0 at 1×, 5 samples at the default 2×, 8 at 4×, 10 at 8×, 11 at 16×) |

---

## Documentation

| Document | |
|---|---|
| [User Manual — interface, all 11 modules, known limitations, troubleshooting](docs/MANUAL.md) | English + 中文 |
| [Technical Overview — architecture, STFT engine, DSP internals, UI implementation, test inventory](docs/TECHNICAL.md) | English + 中文 |

---

## Fidelity & Attribution

AkiFX is calibrated against the upstream repositories (SpectralSuite @ `5dfd294`, nih-plug @ `f36931f`): formulas, constants, default values and control flow were audited module by module, and upstream quirks are preserved on purpose. Intentional integration differences and trimmed upstream features are documented in the user manual (see **Known limitations**).

Standing on the shoulders of:

- **[SpectralSuite](https://github.com/andrewreeman/SpectralSuite)** by Andrew Reeman — Unlicense
- **[nih-plug](https://github.com/robbert-vdh/nih-plug)** by Robbert van der Helm and its plugins — ISC / GPL-3.0
- **Hard Vacuum** algorithm by Chris Johnson ([Airwindows](https://www.airwindows.com/))

Heartfelt thanks to both authors for releasing their work as free software.

## Maintenance

v1.0.0 is the **final release** of AkiFX. The project is no longer maintained: no further feature work, bug fixes or support are planned, and issues and pull requests may not be answered. The repository stays public, the release history remains downloadable, and you are welcome to **fork** it — the source is complete and reproducible (pinned Rust toolchain, pinned nih-plug revision, clippy gate in CI).

## License

AkiFX is licensed under the **[GNU GPLv3](LICENSE)** (required by the VST3 binding of nih-plug). See [LICENSE](LICENSE). The bundled fonts — Plus Jakarta Sans, Fraunces, IBM Plex Mono and Noto Sans SC — are under the SIL OFL 1.1; their licence texts ship in `akifx/assets/fonts/` and in the root of each release zip.

---

<!-- 中文文档 ↓ -->

# AkiFX（中文说明）

[![Website](https://img.shields.io/badge/site-akiromusic.github.io-6D82FF)](https://akiromusic.github.io/AkiFX/)
[![Release](https://img.shields.io/github/v/release/AkiroMusic/AkiFX?style=flat-square&label=release&color=3D624C)](https://github.com/AkiroMusic/AkiFX/releases/latest)
[![License](https://img.shields.io/badge/license-GPL--3.0-6D82FF)](LICENSE)

> **v1.0.0 —— 最终稳定版**
> 计划中的最后一个版本。项目此后不再维护，不再发布更新。代码与发布历史保持开源、可下载、可 fork。

**免费开源的 DAW 全家桶效果器机架** —— 11 个核心效果模块整合为单个 VST3/CLAP 插件，一条链、一个界面。

AkiFX 将两个知名开源项目的核心效果整合到一条乐器级效果链中：Andrew Reeman 的 **SpectralSuite**（C++/JUCE 频谱处理套件）与 Robbert van der Helm 的 **nih-plug** 框架及其官方插件集。所有模块均对照上游源码逐行校准，默认参数下与原版插件听感一致。

- **格式**：VST3 · CLAP · 独立运行版（Windows 为 WASAPI，macOS 为 CoreAudio，Linux 为 ALSA/JACK）
- **平台**：Windows 10/11 x64（官方）· macOS universal，`x86_64` + `arm64`（官方）· Linux 源码构建（非官方，未在 CI 验证）
- **许可证**：GPLv3

![AkiFX](Assets/screenshot.png)

---

## 特性

- **一个插件，11 个效果**——频谱处理、饱和、动态、共鸣扫频、故障与母带工具，只占一个插入槽位。
- **模块顺序自由**——实时拖拽重排处理链，顺序随工程保存。
- **逐模块电源开关**——旁路模块完全跳过（零 CPU），保证位一致直通；重新启用时先复位其延迟缓冲 / STFT 状态再开始处理；开关状态随工程持久化。
- **全局旁路**——一个可在宿主中自动化的按钮，把整个插件变成位一致的直通线；退出全局旁路时复位整条链，旁路前的残留音频不会重放。全局旁路期间 MIDI 事件照常透传。
- **预设栏槽位预留**——标题栏预设槽位以置灰占位形式存在；v1.0.0 的工厂预设表为空（不含任何工厂预设）。按设计，预设机制绝不触碰主增益、限制器或全局旁路，后续 fork 只需填充数据表即可启用。
- **实时输出表**——立体声峰值表（−60…+6 dBFS、0 dB 参考线、过载锁存），数据来自音频线程。
- **频谱视图**——Spectral Compressor 在带标注的对数频率网格上实时绘制输入频谱与门限曲线；快照经无锁预分配三缓冲发布，音频线程无锁、无分配，调门限所见即所得。
- **正确的自动延迟补偿**——算法延迟动态上报宿主，变化时同一处理块内更新。
- **完整 MIDI 支持（含透传）**——音符、CC、弯音、复音压力、通道压力、音色切换、逐音符表达全部广播给已启用模块，同时所有输入 MIDI 事件原样转发到插件的 MIDI 输出（全局旁路开启时同样转发），下游乐器或 MIDI 监视器不会断流。
- **实时安全**——`initialize()` 之后，稳态处理无堆分配、无 panic；音频线程唯一的锁是模块顺序读取的短临界区（无分配），频谱快照经无锁预分配三缓冲发布。仅当宿主违约（块长超过初始化的最大块长，或单块 MIDI 事件数超过预分配）时缓冲才增长。
- **Mint Fresh 浅色主题**——奶绿底色、墨绿文字、实色深绿滑杆填充与深绿激活行底色，参数标签加深，整体字号加大，默认与最小窗口尺寸下 11 行机架全部可见且无滚动条。三字体系统（Plus Jakarta Sans · Fraunces · IBM Plex Mono）加 Noto Sans SC 作为 CJK 回退——全部 OFL 许可。全新安装默认 **AUTO** 缩放，跟随 Windows 上读取的系统显示缩放（96 DPI = 1.0；其他平台返回 1.0，HiDPI 缩放交给系统/宿主）；页脚缩放按钮在 AUTO / 60–200% 之间循环。

---

## 模块一览

| # | 模块 | 来源 | 一句话说明 |
|---|---|---|---|
| 1 | **Sine Generator** | nih-plug `sine` | MIDI 正弦音源：收到 NoteOn 前保持静音，力度/压力控制增益，带 Fallback 频率与 5 ms 无爆音包络 |
| 2 | **Soft Vacuum** | nih-plug `soft_vacuum`（Airwindows Hard Vacuum） | 二极管桥式多级饱和，1×–16× Lanczos3 过采样 |
| 3 | **Crisp** | nih-plug `crisp` | 噪声环调高频激励器 |
| 4 | **Spectral Gate** | SpectralSuite | 频域门限，能量加权保留 + 门限倾斜 |
| 5 | **Frequency Shift** | SpectralSuite | 频谱整体搬移/缩放，金属非谐波质感 |
| 6 | **Spectral Compressor** | nih-plug `spectral_compressor` | 逐 bin 上行/下行压缩——默认 1025 bins（2048 点 FFT），最大 16385 bins（32768 点窗口）；实时频谱 + 门限曲线视图 |
| 7 | **Crossover** | nih-plug `crossover` | Linkwitz-Riley 24 dB/oct、2–5 段 IIR 分频 + 相位补偿 + 频段增益；线性相位 FIR 变体暂缓 |
| 8 | **Diopser** | nih-plug `diopser` | 最多 512 级全通滤波器——相位旋转共鸣扫频 |
| 9 | **Buffr Glitch** | nih-plug `buffr_glitch` | MIDI 触发缓冲口吃，8 复音 + 逐音符音量自动化 |
| 10 | **Gain** | nih-plug `gain` | ±30 dB 纯净增益，无爆音平滑 |
| 11 | **Safety Limiter** | nih-plug `safety_limiter` | 超阈值或非有限值（NaN/Inf）输入触发 SOS 摩尔斯告警的保险丝 |

---

## 安装

### 官方发布下载

从 [Releases 页面](https://github.com/AkiroMusic/AkiFX/releases/latest) 获取最新构建：

| 平台 | 资产 | 说明 |
|---|---|---|
| Windows 10/11 x64 | `AkiFX-v1.0.0-windows-x64.zip` | 静态 C 运行时——无需安装 Visual C++ Redistributable |
| macOS universal（Intel + Apple Silicon） | `AkiFX-v1.0.0-macos-universal.zip` | ad-hoc 签名，未经公证 |

每个 zip 根目录均含插件包、`LICENSE`、四份 `OFL-*.txt` 字体许可文本与 `BUILD-INFO.txt`。

**Windows x64** —— 将 `AkiFX.vst3` 复制到 `C:\Program Files\Common Files\VST3`，和/或将 `AkiFX.clap` 复制到 `C:\Program Files\Common Files\CLAP`；运行 `AkiFX.exe` 即为独立程序。

**macOS（universal）** —— 将 `AkiFX.vst3` 复制到 `~/Library/Audio/Plug-Ins/VST3`（或所有用户可用的 `/Library/Audio/Plug-Ins/VST3`），和/或将 `AkiFX.clap` 复制到 `~/Library/Audio/Plug-Ins/CLAP`（或 `/Library/Audio/Plug-Ins/CLAP`）；运行 `AkiFX.app` 即为独立程序。构建采用 ad-hoc 签名、未经公证；若被 macOS 隔离，请先移除隔离属性：

```shell
xattr -dr com.apple.quarantine AkiFX.app
xattr -dr com.apple.quarantine AkiFX.vst3
xattr -dr com.apple.quarantine AkiFX.clap
```

**Linux（非官方，仅源码构建）** —— 未在 CI 构建或验证。请先安装系统开发包（Debian/Ubuntu：`libasound2-dev`、`libjack-jackd2-dev`、`libx11-dev`，以及你的环境所需的其他 X11 / `pkg-config` 包），再用下方命令从源码构建；独立程序使用 ALSA/JACK。

### 从源码构建

需要 Rust 1.88 或更新版本（Windows 使用 MSVC 工具链；仓库通过 `rust-toolchain.toml` 固定为 Rust 1.96.1）。首次构建会拉取锁定版本的 nih-plug。

```shell
git clone https://github.com/AkiroMusic/AkiFX.git
cd AkiFX
cargo xtask bundle akifx --release                  # Windows
cargo xtask bundle-universal akifx --release        # macOS（x86_64 + arm64）
```

产物位于 `target/bundled/`：

| 格式 | 文件 | 安装位置 |
|---|---|---|
| VST3 | `AkiFX.vst3/` | `C:\Program Files\Common Files\VST3`（Windows）· `~/Library/Audio/Plug-Ins/VST3` 或 `/Library/Audio/Plug-Ins/VST3`（macOS） |
| CLAP | `AkiFX.clap` | `C:\Program Files\Common Files\CLAP`（Windows）· `~/Library/Audio/Plug-Ins/CLAP` 或 `/Library/Audio/Plug-Ins/CLAP`（macOS） |
| 独立程序 | `AkiFX.exe`（Windows）/ `AkiFX.app`（macOS） | 直接运行，无需宿主 |

运行测试：

```shell
cargo test --workspace
```

### 系统要求

| | |
|---|---|
| Windows | Windows 10 或 11，x64。静态 C 运行时——无需安装 Visual C++ Redistributable。 |
| macOS | Universal 构建（`x86_64` + `arm64`）。具体最低 macOS 版本尚未验证；请使用较新的正式版 macOS。 |
| Linux | 非官方支持：仅源码构建，未在 CI 验证。 |
| 宿主 | 插件格式需要支持 VST3 或 CLAP 的 DAW；独立程序无需宿主。 |

### 快速上手

1. 在音轨上加载 **AkiFX**。所有模块默认**旁路**——插件等价于直通线。
2. 点击机架 **LED** 点亮需要的模块（状态随工程保存）。标题栏预设槽位为预留槽位——v1.0.0 不含任何工厂预设。
3. 选中模块后在右侧编辑**参数**；悬停任意控件可看提示。布尔是药丸开关，枚举是分段选择器，数值是实色填充滑杆（双极参数从中心中性点填充）。
4. **拖拽**每行左侧的把手实时重排处理链。
5. 底部条的 **GLOBAL BYPASS** 一键对比整条链，**峰值表**监视输出电平。

> 没有声音？先点亮至少一个模块。听到 SOS 摩尔斯电码？那是 Safety Limiter 在提示上游削波了。

---

## 延迟与 PDC

频谱模块带有算法延迟，插件会动态上报宿主，并在开关模块、调整 STFT 窗口或过采样倍数时**同一处理块内**更新。全局 `PDC` 总值为所有已启用模块延迟之和——无需手动补偿。

| 模块 | 延迟 |
|---|---|
| Spectral Gate / Frequency Shift | 2048 samples（一个 FFT 帧，即真实信号延迟） |
| Spectral Compressor | 窗口长度（默认 2048） |
| Soft Vacuum | 过采样核延迟（1× 为 0，默认 2× 为 5 samples，4× 为 8，8× 为 10，16× 为 11） |

---

## 文档

| 文档 | |
|---|---|
| [用户手册 —— 界面、11 个模块、已知限制、故障排查](docs/MANUAL.md) | 中文 + English |
| [技术文档 —— 架构、STFT 引擎、DSP 实现、UI 实现、测试清单](docs/TECHNICAL.md) | 中文 + English |

---

## 上游与致谢

AkiFX 对照上游仓库（SpectralSuite @ `5dfd294`、nih-plug @ `f36931f`）逐行校准：公式、常数、默认值与控制流均经模块级审计，上游怪癖被有意保留。有意的集成差异与裁剪的上游功能记录在用户手册中（见**已知限制**）。

站在以下项目的肩膀上：

- **[SpectralSuite](https://github.com/andrewreeman/SpectralSuite)**（Andrew Reeman）— Unlicense
- **[nih-plug](https://github.com/robbert-vdh/nih-plug)** 及其插件（Robbert van der Helm）— ISC / GPL-3.0
- **Hard Vacuum** 算法 — Chris Johnson（[Airwindows](https://www.airwindows.com/)）

向两位作者以自由软件发布作品致以诚挚感谢。

## 维护状态

v1.0.0 是 AkiFX 的**最终版本**。项目此后停止维护：不再计划新功能、缺陷修复或支持，issue 与 pull request 可能不再回复。仓库保持公开，历史版本可继续下载，欢迎 **fork**——源码完整且构建可复现（固定 Rust 工具链、固定 nih-plug 修订、CI 含 clippy 门禁）。

## 许可证

AkiFX 以 **[GNU GPLv3](LICENSE)** 授权（nih-plug 的 VST3 绑定所要求），详见 [LICENSE](LICENSE)。内置字体——Plus Jakarta Sans、Fraunces、IBM Plex Mono、Noto Sans SC——采用 SIL OFL 1.1 许可，许可文本随附于 `akifx/assets/fonts/` 与每个发布 zip 的根目录。
