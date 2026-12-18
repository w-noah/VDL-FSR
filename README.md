# VDL-FSR

**English** · [简体中文](README.zh-CN.md)

[![Platform](https://img.shields.io/badge/platform-Windows%20x64-blue)](#requirements)
[![GPU](https://img.shields.io/badge/GPU-AMD%20Radeon-red)](#requirements)
[![License](https://img.shields.io/badge/license-GPL--3.0--or--later-green)](LICENSE)
[![Release](https://img.shields.io/badge/release-v0.5.0p1--ds.1-orange)](../../releases)

AMD-focused compatibility layer and launcher for running the **Xbox Series version of the game** on Windows PC — with **FSR 4 upscaling**, **XeSS 2× / 3× frame generation**, a real-time **XeFGPacing** scheduler, and in-game performance overlays.

> **Bring your own game copy.** This repository contains only source code, tools and documentation. It does **not** include game files, game assets, saves, caches, proprietary SDK binaries or anti-cheat bypasses. The project is independent of the game's developer/publisher and of AMD / Intel / Rockstar Games / Take-Two.

---

## DualSense support in this fork

This build adds a full **DualSense / PS5 pad parity stack** on top of upstream 0.5.0p1, on the same basis as the larp-amd and vodka-rdna ports:

- **Adaptive triggers**: per-weapon trigger effects with strength control (`LARP_DS_TRIGGER_STRENGTH`), plus an R2 notch for racing.
- **Light bar** colour and brightness, and **PS5 haptics** (`LARP_DS_HAPTICS`) with the vehicle-engine curve.
- **Pad speaker** with endpoint volume, engine haptics, and the PS5 rumble curve.
- **Adaptive speed limiter** (`LARP_DS_SPEED_LIMITER`), DualSense master switch (`LARP_DUALSENSE`), and logs behind `LARP_DS_LOG`.
- **Touchpad gestures over SDL** (exclusive to this fork): pan, pinch and swipe act as mouse drag / zoom / D-pad, so the touchpad works without Steam Input. Configure with `LARP_DS_TOUCHPAD` (`off`, `gestures`, `cursor`).

## Why VDL-FSR

- **AMD-only pipeline, simplified.** Upscaling is automatic: RX 9000 uses FSR 4 FP8; RX 7000 / 6000 use FSR 4 INT8 when the driver supports it, otherwise FSR 3.1.6.
- **Intel XeSS 3× frame generation.** Officially XeSS frame generation tops out at 2×; VDL-FSR unlocks 3× for `libxess_fg.dll 1.3.1.78` in memory and adds a pacing engine so generated frames are scheduled evenly instead of bursting.
- **Live F10 switching.** While XeSS frame generation is active, switch **2× / 3× / Off** in-game without restarting. Frame generation *technology* (FSR 4 vs XeSS) still requires a restart.
- **Smart RX 7000 and older handling.** RX 9000 can choose FSR 4 or XeSS. RX 7000 and older are forced to XeSS, with FSR 4 frame generation greyed out and explained in the launcher.
- **Real stability fixes.** GPU use-after-free on F10 frame-generation off, startup RT `ExecuteIndirect` crash, breakable-glass flicker, missing rain, night-light/glass stripes, and VRAM paging guards are all included.
- **Modern overlays and launcher.** F9 performance cockpit, F10 console-style settings menu, GPU/CPU/VRAM telemetry, 13 launcher languages, and in-game English / Chinese overlays.

---

## Quick start

1. Download **`VDL-FSR-0.5.0p1-ds.1-win64.zip`** from the [latest release](../../releases/latest) and extract it outside your game folder.
2. Run **`vdl-fsr-launcher.exe`**.
3. Select your game folder (the folder containing `MicrosoftGame.config`) and your VDL-FSR core if needed.
4. Open **Runtimes** in the launcher and install or import the required runtimes:
   - Microsoft Direct3D 12 Agility SDK
   - AMD FidelityFX (FSR 4 / FSR 3)
   - Intel XeSS 3.0.2 (`libxess.dll`, `libxess_fg.dll`, `libxell.dll`)
   - SDL3
5. Pick graphics settings and press **Play**.

Runtime DLLs are **not** bundled with the win64 archive. Install them online from the launcher's Runtimes page, or import the offline runtime packages.

### Frame generation matrix

| GPU | Upscaling | Frame generation | Max rate |
| --- | --- | --- | --- |
| RX 9000 (RDNA 4) | FSR 4 FP8 | FSR 4 FG (default) or XeSS | FSR 4: 2× · XeSS: 3× |
| RX 7000 / 6000 | FSR 4 INT8 if supported, else FSR 3.1.6 | XeSS only | 3× |
| Older Radeon | FSR 3.1.6 where supported | XeSS only | 3× |

> **XeSS 3× requirement:** `xess\libxess_fg.dll` version **1.3.1.78** (Intel XeSS SDK 3.0.2). Other builds fail the compatibility check and automatically fall back to 2×. XeSS must be selected at startup to create the XeSS swap chain; after startup you can switch between Off / 2× / 3× live in F10.

### In-game keys

- **F9** — cycle performance overlay (Off → simple → full)
- **F10** — open settings menu (graphics, advanced, controls)

---

## Requirements

- Windows 10 / 11 x64
- AMD Radeon GPU with Direct3D 12, Shader Model 6.6 and hardware ray tracing
- x86-64-v3 CPU with AVX2
- Your own copy of the Xbox Series version of the game
- Direct3D 12 Agility SDK, AMD FidelityFX, Intel XeSS 3.0.2 and SDL3 (installable/importable from the launcher)
- RX 7000 / 6000 FSR 4 INT8 requires a recent Adrenalin driver (26.6.2+ / 26.10.1+); otherwise VDL-FSR falls back to FSR 3.1.6
- For NVIDIA cards, use [VODKA](https://github.com/skuza-oss/vodka) instead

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

- `crates/larp-gpu/src/xeunlock.rs` — validated in-memory multi-frame unlock for `libxess_fg.dll 1.3.1.78`
- `crates/larp-gpu/src/xepacing.rs` — XeFGPacing scheduler / wall-clock fallback
- `crates/larp-gpu/src/xefg.rs` — XeSS frame generation and live 2× / 3× / off switching
- `launcher/src/` — Tauri launcher UI and localization
- `scripts/verify-xess-rx7000.ps1` — validates XeSS swap-chain usage on RX 7000 and older from logs
- `scripts/test-xess-rx7000-sim.ps1` — self-test for the verification script

---

## FAQ

**Is this free?** Yes. Free to use, share and redistribute. It is never sold, and nobody is authorized to charge for it.

**Why is 3× available on XeSS but not FSR 4?** FSR 4 frame generation in this pipeline is limited to 2×. The XeSS 3× path requires the exact `libxess_fg.dll 1.3.1.78` runtime; the launcher and in-game menu keep FSR 4 at 2× and disable 3× when FSR 4 is selected.

**XeSS 3× logs 3× numbers but motion feels like 1×?** That was the burst problem addressed in 0.4.0 by XeFGPacing. Check `logs/launcher.log` for `XeFG pacing:` lines after launching a game with 3× enabled.

**Why does changing frame generation technique restart the game?** FSR 4 and XeSS create different swap-chain paths. Rate changes (2× / 3× / off) are live once XeSS is active; switching between FSR 4 and XeSS takes effect on next launch.

**Why English by default?** Launcher default language is English. Switch to 简体中文 / 繁體中文 or any of the 13 languages in Settings → Language.

**Where are logs?** `logs\launcher.log` beside the launcher installation, plus crash logs in the game data folder.

---

## Credits and license

Licensed under **GPL-3.0-or-later** — see [LICENSE](LICENSE).

This is a downstream iteration by **hajiyang** built on the work of:

- [VODKA](https://github.com/skuza-oss/vodka) by skuza-oss and contributors — base runner
- [vodka-rdna](https://github.com/VGLALALA/vodka-rdna) by VGLALALA and contributors — AMD compatibility fixes and upstream iteration
- larp / larp AMD contributors — shader and AMD workaround heritage
- OptiScaler / AMD-NR contributors and **Coldwood1026** — XeFG unlock research and XeFGPacing approach
- AMD FidelityFX and Intel XeSS SDKs and their respective authors

Trademarks and SDKs belong to their respective owners. This project is not affiliated with or endorsed by Rockstar Games, Take-Two, AMD, Intel or NVIDIA.

---

# 简体中文说明

[English](#vdl-fsr) · [完整中文文档](README.zh-CN.md)

**VDL-FSR** 是面向 AMD 显卡的 Xbox Series 兼容层与启动器，支持 **FSR 4 超分**、**XeSS 2× / 3× 帧生成**、**XeFGPacing 多帧节拍控制**，以及 F9 性能面板 / F10 游戏内设置菜单。

> 本仓库只包含源码、工具和文档，**不包含游戏本体、游戏素材、存档、缓存或闭源运行库**；需要你自备合法的 Xbox Series 版本游戏副本。本项目与游戏开发商、发行商及 AMD / Intel / NVIDIA 无隶属关系。

## 主要特性

- **AMD 单链路自动选型**：RX 9000 自动使用 FSR 4 FP8；RX 7000 / 6000 驱动达标时使用 FSR 4 INT8，否则自动回退 FSR 3.1.6。
- **XeSS 3× 帧生成**：对 `libxess_fg.dll 1.3.1.78` 做内存多帧解锁，并加入 XeFGPacing 节拍调度，避免生成帧突发造成“数值 3× 但体感 1×”。
- **F10 运行中切换**：XeSS 帧生成运行中可在 2× / 3× / 关闭之间即时切换；帧生成技术（FSR 4 / XeSS）切换仍需重启生效。
- **RX 7000 及更早系列强制 XeSS**：启动器中 FSR 4 补帧置灰并显示黄色兼容提示，避免 FSR 3 补帧兼容问题；RX 9000 可选 FSR 4 或 XeSS。
- **稳定性与画质修复**：F10 关闭帧生成崩溃（0x887A0006）、启动光追崩溃、车玻璃闪烁、雨滴缺失、夜间灯光/玻璃条纹、显存分页保护等。
- **启动器与覆盖层**：F9 性能座舱、F10 主机控制台、13 种启动器语言（默认英文）、游戏内中英文覆盖层。

## 快速开始

1. 从 Releases 下载 `VDL-FSR-0.4.0-win64.zip`，解压到游戏目录之外。
2. 运行 `vdl-fsr-launcher.exe`，选择游戏目录（包含 `MicrosoftGame.config` 的目录）。
3. 打开启动器 **运行库** 页，安装或离线导入：D3D12 Agility SDK、AMD FidelityFX、Intel XeSS 3.0.2、SDL3。
4. 设置画面选项后按 **Play**。

运行库不随 win64 包附带，需要联网安装或导入离线运行库包。

### 帧生成矩阵

| 显卡 | 超分 | 帧生成 | 最高倍率 |
| --- | --- | --- | --- |
| RX 9000 | FSR 4 FP8 | FSR 4 帧生成（默认）或 XeSS | FSR 4：2× · XeSS：3× |
| RX 7000 / 6000 | 支持时 FSR 4 INT8，否则 FSR 3.1.6 | 仅 XeSS | 3× |

**XeSS 3× 要求：** `xess\libxess_fg.dll` 必须为 **1.3.1.78**（Intel XeSS 3.0.2）；其他版本校验失败会自动回退 2×。XeSS 需在启动时开启以创建交换链；启动后可在 F10 中实时切换 关闭 / 2× / 3×。

## 运行需求

- Windows 10 / 11 x64
- 支持 Direct3D 12、Shader Model 6.6 与硬件光追的 AMD Radeon 显卡
- 支持 AVX2 的 x86-64-v3 处理器
- 自备 Xbox Series 版本游戏副本
- D3D12 Agility SDK、AMD FidelityFX、Intel XeSS 3.0.2、SDL3
- NVIDIA 显卡请使用 [VODKA](https://github.com/skuza-oss/vodka)

## 构建

```bash
cargo build --release -p larp
# 产物 target/release/vodka.exe，发布时重命名为 vdl-fsr.exe

cd launcher
npm ci
npm run build
cargo build --release --manifest-path src-tauri/Cargo.toml
# 产物 launcher/src-tauri/target/release/larp-launcher.exe，发布时重命名为 vdl-fsr-launcher.exe
```

## 常见问题

- **免费吗？** 永久免费使用与传播，禁止任何付费售卖。
- **为什么 FSR 4 没有 3×？** 当前 FSR 4 帧生成上限为 2×；3× 走 XeSS 路径，且要求 `libxess_fg.dll 1.3.1.78`。
- **XeSS 3× 日志是 3× 但体感不对？** 0.4.0 已加入 XeFGPacing，查看 `logs\launcher.log` 中的 `XeFG pacing:` 统计。
- **默认语言是英文？** 可在启动器设置 → 语言中切换 简体中文 / 繁體中文 或其他语言。
- **日志在哪？** 启动器目录下 `logs\launcher.log`，以及游戏数据目录中的崩溃日志。

## 许可证与致谢

**GPL-3.0-or-later**，详见 [LICENSE](LICENSE)。

本项目由 **hajiyang** 下游迭代，基于：

- [VODKA](https://github.com/skuza-oss/vodka)（skuza-oss 及贡献者）
- [vodka-rdna](https://github.com/VGLALALA/vodka-rdna)（VGLALALA 及贡献者）
- larp / larp AMD 贡献者
- OptiScaler / AMD-NR 贡献者与 **Coldwood1026**（XeFG 解锁与 XeFGPacing 思路）
- AMD FidelityFX、Intel XeSS SDK 及其各自作者

本项目与 Rockstar Games、Take-Two、AMD、Intel、NVIDIA 无隶属或授权关系。
