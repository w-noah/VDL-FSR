# VDL-FSR

**English** · [简体中文](README.zh-CN.md)

[![Platform: Windows x64](https://img.shields.io/badge/platform-Windows%20x64-blue)](#requirements) [![GPU: AMD Radeon](https://img.shields.io/badge/GPU-AMD%20Radeon-red)](#requirements) [![License: GPL-3.0-or-later](https://img.shields.io/badge/license-GPL--3.0--or--later-green)](LICENSE) [![Release: v0.5.0p4](https://img.shields.io/badge/release-v0.5.0-p4-orange)](../../releases)

> **VDL-FSR** is an AMD-focused downstream iteration of the VODKA / larp compatibility layer and **one of the VDK iterations**. It is the **first branch to ship native, built-in XeSS multi-frame generation** — the implementation has been jointly submitted to the VDK-RDNA branch author — unlocking **2× / 3× / 4× / 6×** frame generation directly inside the compatibility layer, **not through OptiScaler or external DLL injection**.
>
> The multi-frame path is implemented in-memory for `libxess_fg.dll 1.3.1.78` (`xeunlock.rs`), paired with the built-in **XeFGPacing** scheduler (`xepacing.rs`) so generated frames are paced evenly instead of bursting, live **Off / 2× / 3× / 4× / 6×** switching in F10 (`xefg.rs`), and a wall-clock pacing fallback for stability. The implementation is kept modular so the feature work can also be contributed upstream to the VODKA / larp lineage.

> **Highlights — built in:** **AMD Neural Rendering (NR · Mochizuki, experimental)** with a launcher switch, in-game **F10 → Neural Rendering** page and **F11** live toggle · **Intel XeSS 2× / 3× / 4× / 6× (experimental) frame generation** with **XeFGPacing** and live **2× / 3× / 4× / 6× / Off** switching in F10.

AMD-focused compatibility layer and launcher for running the **Xbox Series version of the game** on Windows PC — with **FSR 4 upscaling**, **XeSS 2× / 3× / 4× / 6× (experimental) frame generation**, a real-time **XeFGPacing** scheduler, **built-in AMD Neural Rendering (NR · Mochizuki, experimental)**, in-game performance overlays and a frosted-glass (glassmorphism) launcher.

> **Bring your own game copy.** This repository contains only source code, tools and documentation. It does **not** include game files, game assets, saves, caches, proprietary SDK binaries or anti-cheat bypasses. The project is independent of the game's developer/publisher and of AMD / Intel / NVIDIA.

---

## DualSense support in this fork

This build is upstream 0.5.0-p4 plus a full **DualSense / PS5 pad parity stack**, ported on the same basis as the larp-amd and vodka-rdna ports:

- **Adaptive triggers**: every effect the title sends (feedback, weapon, vibration, slope, multi-zone) reaches the pad, with strength control (`LARP_DS_TRIGGER_STRENGTH`) and an R2 throttle notch for driving.
- **Light bar** colour, and **PS5 haptics** (`LARP_DS_HAPTICS`) with the vehicle-engine curve.
- **Pad speaker** at the Windows endpoint volume, engine haptics, and the PS5 rumble curve.
- **Adaptive speed limiter** (`LARP_DS_SPEED_LIMITER`), DualSense master switch (`LARP_DUALSENSE`), logs behind `LARP_DS_LOG`, and a haptics recording (`LARP_DS_RECORD`).
- **Touchpad gestures over SDL** (unique to this fork): pan, pinch and swipe map to mouse drag, zoom and the D-pad, so the touchpad works without Steam Input. Configure with `LARP_DS_TOUCHPAD` (`off`, `gestures`, `cursor`).

## Why VDL-FSR

- **AMD-only pipeline, simplified.** Upscaling is automatic: RX 9000 uses FSR 4 FP8; RX 7000 / 6000 use FSR 4 INT8 when the driver supports it, otherwise FSR 3.1.6.
- **Built-in AMD Neural Rendering (experimental).** Mochizuki neural rendering runs before FSR upscaling inside VDL-FSR (runtime dependencies install or repair from the launcher's Runtimes page), with launcher switches, an F10 Neural Rendering page, F11 live toggle and F9 status. When off, no AMD-NR hooks are mounted.
- **Intel XeSS 2× / 3× / 4× / 6× frame generation (6× experimental).** Officially XeSS frame generation tops out at 2×; VDL-FSR unlocks up to 6× (up to 5 generated frames per real frame) for `libxess_fg.dll 1.3.1.78` in memory and adds a pacing engine so generated frames are scheduled evenly instead of bursting. 6× is experimental and significantly heavier on the GPU — use 4× or 2× if you see pacing issues or artifacts.
- **Live F10 switching.** While XeSS frame generation is active, switch **2× / 3× / 4× / 6× / Off** in-game without restarting. Frame generation *technology* (FSR 4 vs XeSS) still requires a restart.
- **Smart RX 7000 and older handling.** RX 9000 can choose FSR 4 or XeSS. RX 7000 and older are forced to XeSS, with FSR 4 frame generation greyed out and explained in the launcher.
- **Shader compile process limit.** Cap concurrent pipeline compiler processes in **Settings → Advanced** (`Auto` / `8` / `12` / `16`) to avoid AMD `amdxc64` instability and keep shader preparation predictable.
- **RX 9000 memory tuning.** On RX 9000 (RDNA 4), staged texture trimming and early release of unseen fine textures reduce long-session VRAM growth, alongside tighter growth accounting and idle buffer trimming.
- **RX 7000 and older memory tuning.** An optional **Memory tuning (RX 7000)** row (on by default) applies the same staged texture trimming and early release of unseen fine textures to RX 7000 and older Radeon cards.
- **Mouse, keyboard and vehicle polish.** Self-adapting mouse/right-stick prediction, logical mouse-button swap (`SM_SWAPBUTTON`), keyboard-edge menu focus, drill/train trigger context, per-slice mip completion masks and stock camera auto-centering after mouse idle.
- **Real stability fixes.** GPU use-after-free on F10 frame-generation off, startup RT `ExecuteIndirect` crash, breakable-glass flicker, missing rain, night-light/glass stripes, and VRAM paging guards are all included.
- **Modern overlays and launcher.** Frosted-glass (glassmorphism) UI styling, F9 performance cockpit, F10 console-style settings menu, GPU/CPU/VRAM telemetry, 13 launcher languages, and in-game English / Chinese overlays.

---

## Quick start

1. Download **`VDL-FSR-0.5.0p4-ds.1-win64.zip`** from the [latest release](../../releases/latest) and extract it outside your game folder.
2. Run **`vdl-fsr-launcher.exe`**.
3. Select your game folder (the folder containing `MicrosoftGame.config`) and your VDL-FSR core if needed.
4. Open **Runtimes** in the launcher and install or import the required runtimes:
   - Microsoft Direct3D 12 Agility SDK
   - AMD FidelityFX (FSR 4 / FSR 3)
   - Intel XeSS 3.0.2 (`libxess.dll`, `libxess_fg.dll`, `libxell.dll`)
   - SDL3
5. For **Neural Rendering** (optional, experimental), install **AMD Neural Rendering dependencies (AMD-NR / Mochizuki)** from the Runtimes page, or import `VDL-FSR-NR-deps.zip`.
6. Pick graphics settings and press **Play**.

Runtime DLLs are **not** bundled with the win64 archive. Install them online from the launcher's Runtimes page, or import the offline runtime packages.

### Frame generation matrix

| GPU | Upscaling | Frame generation | Max rate |
| --- | --- | --- | --- |
| RX 9000 (RDNA 4) | FSR 4 FP8 | FSR 4 FG (default) or XeSS | FSR 4: 2× · XeSS: 6× (experimental; 2×/3×/4× available) |
| RX 7000 / 6000 | FSR 4 INT8 if supported, else FSR 3.1.6 | XeSS only | 6× (experimental; 2×/3×/4× available) |
| Older Radeon | FSR 3.1.6 where supported | XeSS only | 6× (experimental; 2×/3×/4× available) |

> **XeSS 3× / 4× / 6× requirement:** `xess\libxess_fg.dll` version **1.3.1.78** (Intel XeSS SDK 3.0.2). Other builds fail the compatibility check and automatically fall back to 2×. XeSS must be selected at startup to create the XeSS swap chain; after startup you can switch between Off / 2× / 3× / 4× / 6× live in F10. 6× is experimental; 3× / 4× / 6× are only available with XeSS frame generation (FSR 4 stays at 2× max).

### Mode comparison

| Mode | Output frames per real frame | Multi-frame unlock | Pacing | Live switch in F10 |
| --- | --- | --- | --- | --- |
| Native / Off | 1 | No | — | — |
| XeSS 2× | 2 | No | Provider native 2× | Yes |
| XeSS 3× | 3 | Yes | XeFGPacing | Yes |
| XeSS 4× | 4 | Yes (up to 3 generated frames) | XeFGPacing | Yes |
| XeSS 6× (experimental) | 6 | Yes (up to 5 generated frames) | XeFGPacing | Yes |
| FSR 4 frame generation | 2 max | — | — | — |

### Why not FSR 3 frame generation

- FSR 3 frame generation has known compatibility issues in this AMD pipeline (visual or stability problems), so it is not the recommended path.
- RX 9000: prefer FSR 4 frame generation (up to 2×), or switch to XeSS for 2×/3×/4×/6×.
- RX 7000 and older: FSR 4 frame generation is unavailable and FSR 3 frame generation is avoided; use XeSS 2×/3×/4×/6× instead.
- FSR 4 frame generation itself tops out at 2×; multi-frame 3×/4×/6× is provided by the XeSS path with XeFGPacing.
- RX 9000 therefore prefers FSR 4 frame generation, while RX 7000 and older use XeSS frame generation because FSR 4 FG is unavailable.

### AMD upscaler + frame generator pairing

Upscaling and frame generation are selected independently — they do not need to come from the same vendor:

| GPU | Upscaler | Frame generator | Max FG rate | Notes |
| --- | --- | --- | --- | --- |
| RX 9000 | FSR 4 FP8 | FSR 4 frame generation | 2× | Native FSR 4 pairing; quality and stability first |
| RX 9000 | FSR 4 FP8 | XeSS | 6× (experimental) | Use for multi-frame 2×/3×/4×/6× while keeping FSR 4 upscaling |
| RX 7000 / 6000 | FSR 4 INT8 when supported, else FSR 3.1.6 | XeSS | 6× (experimental) | Avoid FSR 3 frame generation; FSR 4 upscaling works with XeSS FG |
| Older Radeon | FSR 3.1.6 | XeSS | 6× (experimental) | XeSS frame generation only |

- **FSR 4 upscaling + XeSS frame generation** is a recommended AMD configuration, especially on RX 7000 / 6000 where it combines FSR 4 upscaling with XeSS multi-frame generation (up to 6×, experimental).
- On RX 9000, FSR 4 frame generation is capped at 2×; select XeSS as the frame generator to unlock 3×/4×/6×.
- Changing the frame generation technology (FSR 4 ↔ XeSS) requires a restart; while XeSS is active, Off / 2× / 3× / 4× / 6× can be switched live in F10.
- RX 7000 and older: FSR 4 frame generation is unavailable and FSR 3 frame generation has compatibility issues, so the launcher greys out FSR 4 FG with a yellow explanation and points to XeSS.

---

## Built-in Neural Rendering (Experimental)

AMD Neural Rendering (NR · Mochizuki) is a **built-in, optional experimental** feature that runs before FSR upscaling, controlled entirely from VDL-FSR (its AMD-NR / Mochizuki runtime dependencies install from the launcher's Runtimes page). Back up your saves and configuration before testing.

- **Launcher switches** — enable or disable NR in **Play → Graphics** and **Settings → Upscaling & Frame Generation**.
- **F10 → Neural Rendering** — exposes NR model, render scale, passes, intensity, style, temporal stability and remaining Mochizuki controls, with live hot-apply while NR is running.
- **F11 live toggle** — turns NR on or off in-game with VDL-FSR–style feedback.
- **F9 performance overlay** — reports Neural Rendering as started / not started.
- **Clean off state** — when NR is off in the launcher, `winmm.dll` is parked as `winmm.dll.nr`; the game launches with no AMD-NR hooks, no NR prompts, and F11 does nothing. The F10 Neural Rendering page stays editable when the runtime is installed and writes `OptiScaler.ini` so the launcher switch follows; changes apply on the next launch while NR is not mounted.
- **Native AMD-NR UI hidden** — the F12 native AMD-NR/OptiScaler menu is disabled (`[Menu] ShortcutKey = 0`); native splash, native running notice and native F11 toast are suppressed. All banners, status bars and toggle feedback use VDL-FSR's own style, and the bundled default `OptiScaler.ini` hides the native menu for new users.
- **Dependency bundle** — install or repair **AMD Neural Rendering dependencies (AMD-NR / Mochizuki)** from the Runtimes page, or import `VDL-FSR-NR-deps.zip` via **Import file…**. The bundle includes the patched AMD-NR proxy, Mochizuki runtime, image-flow DLL, model weights/shaders, OptiScaler modules, default `OptiScaler.ini`, and app-local VC++ runtime DLLs.
- **When dependencies are missing or incomplete**, the NR switch is greyed out with a yellow warning; inside the game, F10 → Neural Rendering is also greyed out and shows a "runtime not installed" prompt.

If automatic installation is unavailable, download `VDL-FSR-NR-deps.zip` from the release and use **Import file…** on the Runtimes page.

---

### Measured performance (RX 9070, XeSS 4×)

> Test platform: **AMD Ryzen 7 9700X · Radeon RX 9070 16GB · 32GB DDR5 · 2560×1440 native resolution**. Log samples from a local run; **not a controlled benchmark**. Scene, graphics quality, driver and background load are not normalized; values only illustrate live multiplier and pacing counters in a high but stable log window.

| Metric | Reading (high stable log window) |
| --- | --- |
| Real frame interval | 24.1 ms (~41.5 fps) |
| Per-generated-frame target | 6.03 ms/frame |
| Output presentation | 41.9 presents/s; 167.7 pictures/s (~4×) |
| Pacing gap | 12.0 ms avg / 4.9 ms min / 56.3 ms max |
| Scheduler | 0 refused; 8.96 ms avg inside |
| Longest Present gap (5 s window) | 34.0 ms; 0 over 50 ms in that window |

**Cross-multiplier log samples** (same test platform: Ryzen 7 9700X / Radeon RX 9070 16GB / 32GB / 2560×1440 native; higher stable windows from different runs, not a controlled same-scene FPS comparison). The Off row uses 51.0 fps as a 2K native reference estimate (not separately benchmarked; the earlier 60 fps reading came from a 60 fps-capped window). Run an Off test with F9/logs to replace it with exact numbers.

| Mode | Real presents/s | Output pictures/s | Output factor | Pacing |
| --- | --- | --- | --- | --- |
| Frame generation Off (baseline estimate) | 51.0 | 51.0 | 1.0× | 2K native Off reference estimate; not separately benchmarked |
| XeSS 2× | 43.2 | 86.4 | 2.0× | Provider native |
| XeSS 3× | 39.0 | 117.1 | 3.0× | XeFGPacing |
| XeSS 4× | 41.9 | 167.7 | 4.0× | XeFGPacing |

**XeSS 6× note:** 6× is experimental; the table above covers the validated 2× / 3× / 4× path. There is no controlled 6× benchmark yet; enable it for testing and expect higher GPU load and frame-pacing pressure.

### In-game keys

- **F9** — cycle performance overlay (Off → simple → full)
- **F10** — open settings menu (graphics, advanced, controls, and **Neural Rendering** when available)
- **F11** — live toggle for Neural Rendering (when installed and mounted)

---

## Launcher

- **Play**: GPU / VRAM detection, game folder, runtime and shader status, console profile, resolution, upscaler, frame generation, FPS cap, **Neural Rendering** switch, **Prepare shaders** and **Play**.
- **Runtimes**: one-click install or offline import for Direct3D 12 Agility SDK, AMD FidelityFX, Intel XeSS 3.0.2, SDL3, and the optional **AMD Neural Rendering dependencies (AMD-NR / Mochizuki)**, with SHA-256 verification and repair/import.
- **Saves**: current saves, manual backups, automatic backups before update/import, restore and import from another installation.
- **Mods**: extra Mods folder for `.dll` / `.asi` mods.
- **Logs**: in-app launcher and runtime log viewer.
- **Settings**: English by default, 13 languages, remembered window state, UI scale, desktop shortcut, F9/F10 font size, PlayStation input / DualSense adaptive trigger / light bar options, **Shader compile process limit** and **Memory tuning (RX 9000)** in **Settings → Advanced**.

### Advanced performance settings

- **Shader compile process limit** — `Auto` / `8` / `12` / `16`. Caps how many pipeline compiler processes run at once. `Auto` uses 8, or 12 on CPUs with 16+ threads and 32 GB+ RAM. `16` is faster but AMD's `amdxc64` may be unstable with too many concurrent workers. An explicit `LARP_PIPELINE_WORKERS` environment variable still takes priority.
- **Memory tuning (RX 9000)** — on by default on RX 9000 (RDNA 4). Trims kept textures in steps with small ones kept last, releases fine textures unseen for about a second early (`LARP_SMART_TRIM`, `LARP_VIEW_RESIDENCY`), and works with idle list-buffer trimming and growth accounting fixes to reduce long-session VRAM growth.
- **Memory tuning (RX 7000)** — on by default for RX 7000 and older Radeon cards (not applied to RX 9000, which has its own row). Same staged trimming and early release of unseen fine textures (`LARP_SMART_TRIM`, `LARP_VIEW_RESIDENCY`).

---

## Requirements

- Windows 10 / 11 x64 with a Direct3D 12 GPU
- AMD Radeon GPU with Direct3D 12, Shader Model 6.6 and hardware ray tracing
- x86-64-v3 CPU with AVX2
- Your own copy of the Xbox Series version of the game
- Direct3D 12 Agility SDK, AMD FidelityFX, Intel XeSS 3.0.2 and SDL3 (installable/importable from the launcher)
- For **Neural Rendering**: optionally install **AMD Neural Rendering dependencies (AMD-NR / Mochizuki)** from the launcher's Runtimes page. This is an experimental feature and requires an AMD GPU
- RX 7000 / 6000 FSR 4 INT8 requires a recent Adrenalin driver (26.6.2+ / 26.10.1+); otherwise VDL-FSR falls back to FSR 3.1.6
- For NVIDIA cards, use https://github.com/skuza-oss/vodka instead

---

## Build from source

Prerequisites: Rust toolchain (see `rust-toolchain.toml`), Node.js + npm, Windows build tools.

```bash
# 1) Main executable
cargo build --release -p larp
# output: target/release/vodka.exe  (shipped as vdl-fsr.exe)

# 2) Launcher frontend + Tauri executable
cd launcher
npm ci
npm run build
cargo build --release --manifest-path src-tauri/Cargo.toml
# output: launcher/src-tauri/target/release/larp-launcher.exe
#         (shipped as vdl-fsr-launcher.exe)
```

Useful source files:

- `crates/larp-gpu/src/xeunlock.rs` — validated in-memory multi-frame unlock up to 6× for `libxess_fg.dll 1.3.1.78`
- `crates/larp-gpu/src/xepacing.rs` — XeFGPacing scheduler / wall-clock fallback
- `crates/larp-gpu/src/xefg.rs` — XeSS frame generation and live 2× / 3× / 4× / 6× / off switching
- `crates/larp-gpu/src/cardmem.rs`, `host.rs`, `heaps.rs`, `perf_flags.rs` — RX 9000 VRAM tuning and texture trimming
- `crates/larp-gpu/src/pipeline/make.rs` — AMD pipeline worker cap and `LARP_PIPELINE_WORKERS` handling
- `crates/larp-hle/src/settings/nr.rs`, `notices.rs` — in-game Neural Rendering settings and notices
- `launcher/src/` — Tauri launcher UI and localization
- `launcher/src/nr.ts`, `launcher/src-tauri/src/nr_manifest.tsv` — Neural Rendering launcher controls and dependency manifest
- `scripts/verify-xess-rx7000.ps1` — validates XeSS swap-chain usage on RX 7000 and older from logs
- `scripts/test-xess-rx7000-sim.ps1` — self-test for the verification script

---

## FAQ

**Is this free?** Yes. Free to use, share and redistribute. It is never sold, and nobody is authorized to charge for it.

**Why are 3× / 4× / 6× available on XeSS but not FSR 4?** FSR 4 frame generation in this pipeline is limited to 2×. The XeSS 3× / 4× / 6× path requires the exact `libxess_fg.dll 1.3.1.78` runtime; the launcher and in-game menu keep FSR 4 at 2× and disable 3×/4×/6× when FSR 4 is selected. 6× is experimental and optional.

**XeSS 3× / 4× / 6× logs the multiplier but motion feels like 1×?** That was the burst problem addressed in 0.4.0 by XeFGPacing. Check `logs/launcher.log` for `XeFG pacing:` lines after launching a game with 3× / 4× / 6× enabled.

**Why does changing frame generation technique restart the game?** FSR 4 and XeSS create different swap-chain paths. Rate changes (2× / 3× / 4× / 6× / off) are live once XeSS is active; switching between FSR 4 and XeSS takes effect on next launch.

**Do I need Neural Rendering?** No. It is optional and experimental. With NR off in the launcher, the game launches with no AMD-NR hooks, no NR prompts, and F11 does nothing.

**Why is the Neural Rendering switch greyed out?** The AMD Neural Rendering dependencies are missing or incomplete. Install or repair **AMD Neural Rendering dependencies (AMD-NR / Mochizuki)** in the launcher's Runtimes page, or import `VDL-FSR-NR-deps.zip` via **Import file…**. The same warning appears in F10 → Neural Rendering.

**Why is the native F12 AMD-NR / OptiScaler menu gone?** It is hidden by design (`[Menu] ShortcutKey = 0`), along with the native splash, native running notice and native F11 toast. Use **F10 → Neural Rendering** or the launcher instead.

**How do I reduce long-session VRAM growth or shader compiler crashes?** On RX 9000, keep **Memory tuning (RX 9000)** enabled in **Settings → Advanced**. For shader compilation stability, lower **Shader compile process limit** to 8 or 12; avoid 16 if `amdxc64` is unstable. An explicit `LARP_PIPELINE_WORKERS` environment variable still overrides the launcher option.

**Why English by default?** Launcher default language is English. Switch to 简体中文 / 繁體中文 or any of the 13 languages in Settings → Language.

**Where are logs?** `logs\launcher.log` beside the launcher installation, plus crash logs in the game data folder.

---

## Credits and license

Licensed under **GPL-3.0-or-later** — see [LICENSE](LICENSE).

This is a downstream iteration by **hajiyang**. Special thanks to **VODKA** and **vodka-rdna** for the compatibility-layer foundation, AMD workarounds and upstream iteration. Built on the work of:

- https://github.com/skuza-oss/vodka by skuza-oss and contributors — base runner
- https://github.com/VGLALALA/vodka-rdna by VGLALALA and contributors — AMD compatibility fixes and upstream iteration
- larp / larp AMD contributors — shader and AMD workaround heritage
- **AMD-NR (AMD-NR---OptiScaler)** by **3zwr1** — https://github.com/3zwr1/AMD-NR---OptiScaler
- **OptiScaler** and contributors (GPL-3.0) — https://github.com/optiscaler/OptiScaler
- **Mochizuki / Mochi** by **mochizuki0323**, and **OpenNR-OptiScaler** by **MatheusFerreiraS** and contributors
- Additional AMD-NR credits: **Daniel Blanco (danielblnc)**, **Kien (lmxxf)**, **mauri870**, **phantoslayer21**, TheAutomatic integration lineage, **RenoDX / Carlos Lopez Jr.** and contributors
- OptiScaler / AMD-NR contributors and **Coldwood1026** — XeFG unlock research and XeFGPacing approach
- AMD FidelityFX and Intel XeSS SDKs and their respective authors

Upstream components retain their original authors, versions and licences. Trademarks and SDKs belong to their respective owners. This project is not affiliated with or endorsed by the game's developer/publisher, AMD, Intel or NVIDIA.

---

PortWatch repository verification: `portwatch-verify-ajtr5ooxrfsw`
