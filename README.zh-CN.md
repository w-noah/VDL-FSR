# VDL-FSR

[English](README.md) · **简体中文**

[![Platform: Windows x64](https://img.shields.io/badge/platform-Windows%20x64-blue)](#requirements) [![GPU: AMD Radeon](https://img.shields.io/badge/GPU-AMD%20Radeon-red)](#requirements) [![License: GPL-3.0-or-later](https://img.shields.io/badge/license-GPL--3.0--or--later-green)](LICENSE) [![Release: v0.5.0p4](https://img.shields.io/badge/release-v0.5.0-p4-orange)](../../releases)

> VDL-FSR 是 VODKA / LARP 兼容层的 AMD 下游迭代版本，也是 VDK 系列迭代分支之一，同时是首个原生内置 XeSS 多帧生成的分支——相关实现已联合提交至 VDK-RDNA 分支作者，在兼容层内直接解锁 2× / 3× / 4× / 6× 帧生成，而非通过 OptiScaler 或外部 DLL 注入。
>
> 多帧路径针对 `libxess_fg.dll 1.3.1.78` 在内存中实现（`xeunlock.rs`），配合内置 **XeFGPacing** 调度器（`xepacing.rs`）让生成帧均匀输出而不是突发；同时在 F10 中支持 **关闭 / 2× / 3× / 4× / 6×** 实时切换（`xefg.rs`），并带有墙钟节拍回退以保证稳定性。相关实现保持模块化，便于将这部分功能向上游贡献至 VODKA / larp 系谱。

> **内置亮点：** **AMD 神经渲染（NR · 望月 Mochizuki，实验性）**，支持启动器开关、游戏内 **F10 → 神经渲染** 页面与 **F11** 实时切换 · **Intel XeSS 2× / 3× / 4× / 6×（实验性）帧生成**，配合 **XeFGPacing** 并支持在 F10 中实时切换 **2× / 3× / 4× / 6× / 关闭**。

面向 **AMD Radeon 显卡** 的兼容层与启动器，用于在 Windows PC 上运行 **Xbox Series 版本游戏** —— 集成 **FSR 4 超分**、**XeSS 2× / 3× / 4× / 6×（实验性）帧生成**、实时 **XeFGPacing** 调度器、**内置 AMD 神经渲染（NR · 望月 Mochizuki，实验性）**、游戏内性能覆盖层与毛玻璃（glassmorphism）启动器。

> **需要自备游戏副本。** 本仓库只包含源码、工具与文档，不包含游戏本体、游戏资源、存档、缓存、专有 SDK 二进制或反作弊绕过。本项目与游戏开发商/发行商及 AMD / Intel / NVIDIA 无隶属关系。

---

## 为什么选择 VDL-FSR

- **AMD 单链路，简化配置。** 超分自动选型：RX 9000 使用 FSR 4 FP8；RX 7000 / 6000 在驱动支持时使用 FSR 4 INT8，否则使用 FSR 3.1.6。
- **内置 AMD 神经渲染（实验性）。** 望月神经渲染在 VDL-FSR 内于 FSR 超分之前运行（运行依赖可从启动器「运行库」页安装或修复），提供启动器开关、F10 神经渲染页面、F11 实时切换与 F9 状态显示。关闭时不挂载任何 AMD-NR 钩子。
- **Intel XeSS 2× / 3× / 4× / 6× 帧生成（6× 为实验性）。** 官方 XeSS 帧生成最高 2×；VDL-FSR 针对 `libxess_fg.dll 1.3.1.78` 在内存中解锁最高 6×（每真实帧最多 5 个生成帧），并加入节拍引擎让生成帧均匀调度而非突发。6× 为实验性且对显卡压力显著更高 —— 如遇到节奏问题或画面异常，请使用 4× 或 2×。
- **F10 实时切换。** XeSS 帧生成运行时，可在游戏内切换 **2× / 3× / 4× / 6× / 关闭** 而无需重启。帧生成*技术*（FSR 4 与 XeSS）切换仍需重启。
- **RX 7000 及更早系列智能处理。** RX 9000 可选 FSR 4 或 XeSS。RX 7000 及更早强制使用 XeSS，FSR 4 帧生成选项置灰并在启动器中给出说明。
- **着色器编译进程上限。** 在 **设置 → 高级** 中限制并发管线编译进程数（`Auto` / `8` / `12` / `16`），避免 AMD `amdxc64` 不稳定并让着色器准备时间可预期。
- **RX 9000 显存调优。** 在 RX 9000（RDNA 4）上，分批纹理清理与未再见精细贴图提前释放可降低长时间游戏的显存增长，同时配合更严格的增长统计与空闲缓冲裁剪。
- **RX 7000 及更早显存调优。** 可选 **显存调优（RX 7000）** 行（默认开启）为 RX 7000 及更早 Radeon 卡应用相同的分批纹理清理与未再见精细贴图提前释放。
- **键鼠与载具手感优化。** 自适应鼠标/右摇杆预测、鼠标按键逻辑交换（`SM_SWAPBUTTON`）、菜单边缘键盘焦点恢复、钻机/训练触发上下文、mips 分片完成掩码，以及鼠标空闲后原版载具镜头自动回正。
- **真正的稳定性修复。** 包含 F10 关闭帧生成时的 GPU use-after-free、启动时光追 `ExecuteIndirect` 崩溃、可破坏玻璃闪烁、雨滴缺失、夜间灯光/玻璃条纹与显存分页保护。
- **现代覆盖层与启动器。** 毛玻璃（glassmorphism）UI 风格、F9 性能座舱、F10 主机风格设置菜单、GPU/CPU/显存遥测、13 种启动器语言，以及游戏内英文 / 中文覆盖层。

---

## 快速开始

1. 从 [最新 Release](../../releases/latest) 下载 **`VDL-FSR-0.5.0p4-win64.zip`**，解压到游戏目录之外的独立文件夹。
2. 运行 **`vdl-fsr-launcher.exe`**。
3. 选择游戏目录（包含 `MicrosoftGame.config` 的文件夹）以及需要的 VDL-FSR 核心。
4. 打开启动器 **运行库** 页，安装或导入所需运行库：
   - Microsoft Direct3D 12 Agility SDK
   - AMD FidelityFX（FSR 4 / FSR 3）
   - Intel XeSS 3.0.2（`libxess.dll`、`libxess_fg.dll`、`libxell.dll`）
   - SDL3
5. 如需 **神经渲染**（可选，实验性），在运行库页安装 **AMD 神经渲染依赖（AMD-NR / 望月）**，或导入 `VDL-FSR-NR-deps.zip`。
6. 选择画面设置并点击 **Play**。

运行库 DLL **不随 win64 包附带**。请在启动器「运行库」页联网安装，或导入离线运行库包。

### 帧生成矩阵

| 显卡 | 超分 | 帧生成 | 最高倍率 |
| --- | --- | --- | --- |
| RX 9000（RDNA 4） | FSR 4 FP8 | FSR 4 帧生成（默认）或 XeSS | FSR 4：2× · XeSS：6×（实验性；提供 2×/3×/4×） |
| RX 7000 / 6000 | 驱动支持时 FSR 4 INT8，否则 FSR 3.1.6 | 仅 XeSS | 6×（实验性；提供 2×/3×/4×） |
| 更早的 Radeon | 支持时 FSR 3.1.6 | 仅 XeSS | 6×（实验性；提供 2×/3×/4×） |

> **XeSS 3× / 4× / 6× 要求：** `xess\libxess_fg.dll` 必须为 **1.3.1.78**（Intel XeSS SDK 3.0.2）。其他版本校验不通过会自动回退 2×。XeSS 需在启动时选择以创建 XeSS 交换链；启动后可在 F10 中实时切换 关闭 / 2× / 3× / 4× / 6×。6× 为实验性；3× / 4× / 6× 仅在 XeSS 帧生成下可用（FSR 4 最高 2×）。

### 模式对比

| 模式 | 每真实帧输出画面 | 多帧解锁 | 节拍控制 | F10 运行中切换 |
| --- | --- | --- | --- | --- |
| 原生 / 关闭 | 1 | 否 | — | — |
| XeSS 2× | 2 | 否 | Provider 原生 2× | 是 |
| XeSS 3× | 3 | 是 | XeFGPacing | 是 |
| XeSS 4× | 4 | 是（最多 3 个生成帧） | XeFGPacing | 是 |
| XeSS 6×（实验性） | 6 | 是（最多 5 个生成帧） | XeFGPacing | 是 |
| FSR 4 帧生成 | 最高 2× | — | — | — |

### 为什么不用 FSR 3 帧生成

- FSR 3 帧生成在当前 AMD 管线中存在已知兼容性问题（画面或稳定性问题），因此不推荐使用。
- RX 9000：优先使用 FSR 4 帧生成（最高 2×），或切换到 XeSS 获得 2×/3×/4×/6×。
- RX 7000 及更早：FSR 4 帧生成不可用，FSR 3 帧生成也被避开；请改用 XeSS 2×/3×/4×/6×。
- FSR 4 帧生成本身最高只到 2×；多帧 3×/4×/6× 由 XeSS 路径配合 XeFGPacing 提供。
- 因此 RX 9000 优先 FSR 4 帧生成，而 RX 7000 及更早因 FSR 4 补帧不可用而改用 XeSS 帧生成。

### AMD 超分与帧生成组合搭配

超分与帧生成独立选择 —— 不需要来自同一厂商：

| 显卡 | 超分 | 帧生成 | 最高补帧 | 说明 |
| --- | --- | --- | --- | --- |
| RX 9000 | FSR 4 FP8 | FSR 4 帧生成 | 2× | 原生 FSR 4 搭配；画质与稳定性优先 |
| RX 9000 | FSR 4 FP8 | XeSS | 6×（实验性） | 需要多帧 2×/3×/4×/6× 时使用，超分仍是 FSR 4 |
| RX 7000 / 6000 | 驱动支持时 FSR 4 INT8，否则 FSR 3.1.6 | XeSS | 6×（实验性） | 避开 FSR 3 帧生成；FSR 4 超分可配 XeSS 补帧 |
| 更早的 Radeon | FSR 3.1.6 | XeSS | 6×（实验性） | 仅 XeSS 帧生成 |

- **FSR 4 超分 + XeSS 帧生成** 是推荐的 AMD 组合，尤其在 RX 7000 / 6000 上可同时获得 FSR 4 超分与 XeSS 多帧生成（最高 6×，实验性）。
- RX 9000 上 FSR 4 帧生成最高 2×；要解锁 3×/4×/6×，请将帧生成技术选择为 XeSS。
- 切换帧生成技术（FSR 4 ↔ XeSS）需要重启；XeSS 活跃时，关闭 / 2× / 3× / 4× / 6× 可在 F10 中实时切换。
- RX 7000 及更早：FSR 4 帧生成不可用且 FSR 3 帧生成存在兼容问题，因此启动器将 FSR 4 补帧置灰并给出黄色说明，引导使用 XeSS。

---

## 内置神经渲染（实验性）

AMD 神经渲染（NR · 望月 Mochizuki）是**内置、可选的实验性**功能，在 FSR 超分之前运行，完全由 VDL-FSR 控制（AMD-NR / 望月运行依赖可从启动器「运行库」页安装）。测试前请备份存档与配置。

- **启动器开关** —— 在 **Play → 画质** 与 **设置 → 超分与帧生成** 中开启或关闭 NR。
- **F10 → 神经渲染** —— 提供 NR 模型、渲染比例、通道数、强度、风格、时域稳定性及其余望月参数，NR 运行时支持热应用。
- **F11 实时切换** —— 在游戏内开启或关闭 NR，并使用 VDL-FSR 风格提示。
- **F9 性能面板** —— 显示神经渲染是否已启动。
- **干净关闭状态** —— 启动器关闭 NR 时，`winmm.dll` 以 `winmm.dll.nr` 停放；游戏启动时不挂载 AMD-NR 钩子、不弹 NR 提示，F11 无效。F10 神经渲染页在运行库已安装时仍可编辑并写入 `OptiScaler.ini`，使启动器开关保持同步；NR 未挂载时改动在下次启动生效。
- **隐藏原生 AMD-NR 界面** —— F12 原生 AMD-NR / OptiScaler 菜单已禁用（`[Menu] ShortcutKey = 0`）；原生欢迎页、运行提示与原生 F11 提示均被抑制。所有横幅、状态栏与切换提示统一使用 VDL-FSR 自身风格，默认 `OptiScaler.ini` 为新用户隐藏原生菜单。
- **依赖包** —— 可在运行库页安装或修复 **AMD 神经渲染依赖（AMD-NR / 望月）**，或通过 **导入文件…** 导入 `VDL-FSR-NR-deps.zip`。整合包包含已修补的 AMD-NR 代理、望月运行时、图像流 DLL、模型权重/着色器、OptiScaler 模块、默认 `OptiScaler.ini` 与应用本地 VC++ 运行库 DLL。
- **依赖缺失或不完整时**，NR 开关置灰并显示黄色警告；游戏内 F10 → 神经渲染 同样置灰并提示“运行时未安装”。

如无法自动安装，请从 Release 下载 `VDL-FSR-NR-deps.zip`，在运行库页使用 **导入文件…**。

---

### 实测性能（RX 9070，XeSS 4×）

> 测试平台：**AMD Ryzen 7 9700X · Radeon RX 9070 16GB · 32GB DDR5 · 2560×1440 原生分辨率**。日志样本来自本机运行，**不是受控基准**。场景、画质、驱动与后台负载未统一控制；数值仅用于在较高且平稳的日志窗口中展示实时倍率与节拍计数。

| 指标 | 读数（较高平稳日志窗口） |
| --- | --- |
| 真实帧间隔 | 24.1 ms（约 41.5 fps） |
| 单生成帧目标间隔 | 6.03 ms/帧 |
| 输出展示 | 41.9 presents/s；167.7 pictures/s（约 4×） |
| 节拍间隙 | 平均 12.0 ms / 最小 4.9 ms / 最大 56.3 ms |
| 调度器 | 0 次拒绝；内部平均 8.96 ms |
| 最长 Present 间隔（5 秒窗口） | 34.0 ms；该窗口内 0 次超过 50 ms |

**跨倍率日志样本**（同一测试平台：Ryzen 7 9700X / Radeon RX 9070 16GB / 32GB / 2560×1440 原生；取不同运行中较高的平稳窗口，不是受控的同场景 FPS 对比）。关闭行使用 51.0 fps 作为 2K 原生参考估算值（未单独基准测试；此前的 60 fps 读数来自 60 fps 限制窗口）。建议用 F9/日志实测关闭状态后替换精确数值。

| 模式 | 真实帧 presents/s | 输出 pictures/s | 输出倍率 | 节拍控制 |
| --- | --- | --- | --- | --- |
| 关闭帧生成（基准估算） | 51.0 | 51.0 | 1.0× | 2K 原生关闭参考估算；未单独基准测试 |
| XeSS 2× | 43.2 | 86.4 | 2.0× | Provider 原生 |
| XeSS 3× | 39.0 | 117.1 | 3.0× | XeFGPacing |
| XeSS 4× | 41.9 | 167.7 | 4.0× | XeFGPacing |

**XeSS 6× 说明：** 6× 为实验性；上表覆盖已验证的 2× / 3× / 4× 路径。目前没有受控的 6× 基准测试；可开启测试，但需预期更高的显卡负载与帧节拍压力。

### 游戏内按键

- **F9** —— 切换性能覆盖层（关闭 → 精简 → 完整）
- **F10** —— 打开设置菜单（画面、高级、操控，以及可用时的 **神经渲染**）
- **F11** —— 实时切换神经渲染（运行库已安装并挂载时）

---

## 启动器

- **Play**：显卡 / 显存检测、游戏目录、运行库与着色器状态、主机预设、分辨率、超分、帧生成、帧率上限、**神经渲染**开关、**准备着色器** 与 **开始游戏**。
- **运行库**：一键安装或离线导入 Direct3D 12 Agility SDK、AMD FidelityFX、Intel XeSS 3.0.2、SDL3，以及可选的 **AMD 神经渲染依赖（AMD-NR / 望月）**，带 SHA-256 校验与修复/导入。
- **存档**：当前存档、手动备份、更新/导入前自动备份、恢复备份与从其他安装目录导入。
- **模组**：额外 Mods 文件夹，支持 `.dll` / `.asi` 模组。
- **日志**：应用内查看启动器与运行时日志。
- **设置**：默认英文，支持 13 种语言，记忆窗口状态、界面缩放、桌面快捷方式、F9/F10 字体大小、PlayStation 输入 / DualSense 自适应扳机 / 灯条选项，以及 **设置 → 高级** 中的 **着色器编译进程上限** 与 **显存调优（RX 9000）**。

### 高级性能设置

- **着色器编译进程上限** —— `Auto` / `8` / `12` / `16`。限制同时运行的管线编译进程数。`Auto` 使用 8，或在 16 线程以上且 32 GB 以上内存的 CPU 上使用 12。`16` 更快，但 AMD 的 `amdxc64` 在并发过高时可能不稳定。显式设置的 `LARP_PIPELINE_WORKERS` 环境变量仍然优先。
- **显存调优（RX 9000）** —— 在 RX 9000（RDNA 4）上默认开启。分批清理保留的纹理并最后处理小纹理，提前约一秒释放未再见精细贴图（`LARP_SMART_TRIM`、`LARP_VIEW_RESIDENCY`），并配合空闲 list-buffer 裁剪与增长统计修复，减少长时间游戏的显存增长。
- **显存调优（RX 7000）** —— 为 RX 7000 及更早 Radeon 卡默认开启（不作用于拥有独立行的 RX 9000）。采用相同的分批清理与未再见精细贴图提前释放（`LARP_SMART_TRIM`、`LARP_VIEW_RESIDENCY`）。

---

## 运行需求

- Windows 10 / 11 x64，支持 Direct3D 12 的显卡
- 支持 Direct3D 12、Shader Model 6.6 与硬件光线追踪的 AMD Radeon 显卡
- 支持 AVX2 的 x86-64-v3 CPU
- 你自备的 Xbox Series 版本游戏副本
- Direct3D 12 Agility SDK、AMD FidelityFX、Intel XeSS 3.0.2 与 SDL3（可通过启动器安装/导入）
- **神经渲染**：可选，在启动器运行库页安装 **AMD 神经渲染依赖（AMD-NR / 望月）**。这是实验性功能且需要 AMD 显卡
- RX 7000 / 6000 FSR 4 INT8 需要较新的 Adrenalin 驱动（26.6.2+ / 26.10.1+）；否则 VDL-FSR 回退 FSR 3.1.6
- NVIDIA 显卡请使用 https://github.com/skuza-oss/vodka

---

## 从源码构建

前置：Rust 工具链（见 `rust-toolchain.toml`）、Node.js + npm、Windows 构建工具。

```bash
# 1) 主程序
cargo build --release -p larp
# 输出：target/release/vodka.exe（发布时命名为 vdl-fsr.exe）

# 2) 启动器前端 + Tauri 可执行文件
cd launcher
npm ci
npm run build
cargo build --release --manifest-path src-tauri/Cargo.toml
# 输出：launcher/src-tauri/target/release/larp-launcher.exe
#       （发布时命名为 vdl-fsr-launcher.exe）
```

关键源码文件：

- `crates/larp-gpu/src/xeunlock.rs` —— 针对 `libxess_fg.dll 1.3.1.78` 的已验证内存多帧解锁，最高 6×
- `crates/larp-gpu/src/xepacing.rs` —— XeFGPacing 调度器 / 墙钟节拍回退
- `crates/larp-gpu/src/xefg.rs` —— XeSS 帧生成与运行中 2× / 3× / 4× / 6× / 关闭切换
- `crates/larp-gpu/src/cardmem.rs`、`host.rs`、`heaps.rs`、`perf_flags.rs` —— RX 9000 显存调优与纹理清理
- `crates/larp-gpu/src/pipeline/make.rs` —— AMD 管线编译进程上限与 `LARP_PIPELINE_WORKERS` 处理
- `crates/larp-hle/src/settings/nr.rs`、`notices.rs` —— 游戏内神经渲染设置与提示
- `launcher/src/` —— Tauri 启动器 UI 与本地化
- `launcher/src/nr.ts`、`launcher/src-tauri/src/nr_manifest.tsv` —— 神经渲染启动器控件与依赖清单
- `scripts/verify-xess-rx7000.ps1` —— 从日志校验 RX 7000 及更早系列的 XeSS 交换链使用情况
- `scripts/test-xess-rx7000-sim.ps1` —— 校验脚本的自测

---

## 常见问题

**这个免费吗？** 免费。可自由使用、分享与再分发，绝不出售，也未授权任何人收费。

**为什么 XeSS 有 3× / 4× / 6×，而 FSR 4 没有？** 此管线中的 FSR 4 帧生成最高 2×。XeSS 3× / 4× / 6× 路径需要精确匹配的 `libxess_fg.dll 1.3.1.78` 运行时；启动器与游戏内菜单在选中 FSR 4 时将倍率保持在 2× 并禁用 3×/4×/6×。6× 为实验性且可选。

**XeSS 3× / 4× / 6× 日志显示了倍率，但动起来像 1×？** 这是 0.4.0 中由 XeFGPacing 解决的突发问题。以 3× / 4× / 6× 启动游戏后，查看 `logs/launcher.log` 中的 `XeFG pacing:` 行。

**为什么切换帧生成技术需要重启游戏？** FSR 4 与 XeSS 使用不同的交换链路径。XeSS 活跃后，倍率切换（2× / 3× / 4× / 6× / 关闭）是实时的；FSR 4 与 XeSS 之间切换在下次启动生效。

**我需要神经渲染吗？** 不需要。它是可选且实验性的。启动器关闭 NR 时，游戏启动不挂载 AMD-NR 钩子、不弹 NR 提示，F11 无效。

**为什么神经渲染开关置灰？** AMD 神经渲染依赖缺失或不完整。请在启动器运行库页安装或修复 **AMD 神经渲染依赖（AMD-NR / 望月）**，或通过 **导入文件…** 导入 `VDL-FSR-NR-deps.zip`。同样的警告也会出现在 F10 → 神经渲染。

**原生 F12 AMD-NR / OptiScaler 菜单去哪了？** 它按设计被隐藏（`[Menu] ShortcutKey = 0`），同时隐藏的还有原生欢迎页、运行提示与原生 F11 提示。请改用 **F10 → 神经渲染** 或启动器。

**如何减少长时间游戏的显存增长或着色器编译崩溃？** RX 9000 请在 **设置 → 高级** 中保持 **显存调优（RX 9000）** 开启。为提升着色器编译稳定性，可将 **着色器编译进程上限** 调低到 8 或 12；若 `amdxc64` 不稳定则避免 16。显式设置的 `LARP_PIPELINE_WORKERS` 环境变量仍会覆盖启动器选项。

**为什么默认英文？** 启动器默认语言为英文。可在 设置 → 语言 中切换简体中文 / 繁體中文 或其余 13 种语言。

**日志在哪里？** 启动器安装目录下的 `logs\launcher.log`，以及游戏数据目录中的崩溃日志。

---

## 致谢与许可

使用 **GPL-3.0-or-later** 许可 —— 见 [LICENSE](LICENSE)。

本项目是 **hajiyang** 的下游迭代。特别感谢 **VODKA** 与 **vodka-rdna** 提供的兼容层基础、AMD 兼容修复与上游迭代。基于以下工作构建：

- https://github.com/skuza-oss/vodka by skuza-oss 及贡献者 —— 基础运行器
- https://github.com/VGLALALA/vodka-rdna by VGLALALA 及贡献者 —— AMD 兼容修复与上游迭代
- larp / larp AMD 贡献者 —— 着色器与 AMD 兼容方案积累
- **AMD-NR (AMD-NR---OptiScaler)** by **3zwr1** —— https://github.com/3zwr1/AMD-NR---OptiScaler
- **OptiScaler** 及贡献者（GPL-3.0）—— https://github.com/optiscaler/OptiScaler
- **Mochizuki / Mochi** by **mochizuki0323**，以及 **OpenNR-OptiScaler** by **MatheusFerreiraS** 及贡献者
- AMD-NR 额外致谢：**Daniel Blanco (danielblnc)**、**Kien (lmxxf)**、**mauri870**、**phantoslayer21**、TheAutomatic 集成系谱、**RenoDX / Carlos Lopez Jr.** 及贡献者
- OptiScaler / AMD-NR 贡献者与 **Coldwood1026** —— XeFG 解锁研究与 XeFGPacing 思路
- AMD FidelityFX 与 Intel XeSS SDK 及其各自作者

上游组件保留其原作者、版本与许可。商标与 SDK 归其各自所有者。本项目与游戏开发商/发行商、AMD、Intel 或 NVIDIA 无隶属关系，也未获其背书。

---

PortWatch repository verification: `portwatch-verify-ajtr5ooxrfsw`
