# VDL-FSR 0.5.0p4-ds.1

[English](README.md) · **简体中文**

面向 **AMD Radeon 显卡** 的 Xbox Series 兼容层与启动器：在 Windows PC 上运行你自备的 Xbox Series 版本游戏，集成 **FSR 4 超分**、**XeSS 2× / 3× / 4× 帧生成**、**XeFGPacing 多帧节拍控制**、**内置 AMD 神经渲染 NR（望月 Mochizuki，实验性）**，以及 F9 性能面板、F10 游戏内设置菜单与毛玻璃（glassmorphism）风格启动器。

> **需要自备游戏副本。** 本仓库只包含源码、工具与文档，不包含游戏本体、游戏资源、存档、缓存、专有 SDK 二进制或反作弊绕过。本项目与游戏开发商/发行商及 AMD / Intel / NVIDIA 无隶属关系。

---

## 本 fork 的手柄改动

在上游 0.5.0-p4 的基础上，按 larp-amd、vodka-rdna 同一套基座补入完整的 **DualSense / PS5 手柄栈**：

- **自适应扳机**：标题下发的各类效果（反馈、武器、振动、斜坡、多区）全部落到手柄，力度可调（`LARP_DS_TRIGGER_STRENGTH`），赛车场景带 R2 油门 notch。
- **灯条**颜色，**PS5 触觉反馈**（`LARP_DS_HAPTICS`）含车辆引擎曲线。
- **手柄扬声器**按系统端点音量出声，含引擎触觉与 PS5 震动曲线。
- **自适应限速**（`LARP_DS_SPEED_LIMITER`）、DualSense 总开关（`LARP_DUALSENSE`）、`LARP_DS_LOG` 日志、`LARP_DS_RECORD` 触觉录制。
- **SDL 独占触摸板手势**（本 fork 独有）：平移、捏合、滑动分别映射为鼠标拖动 / 缩放 / 十字键，不依赖 Steam Input。用 `LARP_DS_TOUCHPAD` 配置（`off`、`gestures`、`cursor`）。

## 现状

- **0.4.0 正式版**：已在 Radeon RX 9070（15.8 GiB）上实测 XeSS 3× / 4× 帧生成与 XeFGPacing。
- 官方 Intel XeSS 帧生成最高 2×；本 0.4.0 对 `libxess_fg.dll 1.3.1.78` 做内存多帧解锁，支持 **XeSS 2× / 3× / 4×**，并在 3× / 4× 下启用节拍调度。
- **内置 AMD 神经渲染（NR · 望月，实验性）**：启动器可开关，F10 提供神经渲染设置页，F11 实时热切换，F9 显示状态；关闭时不挂载任何 AMD-NR 钩子。
- **RX 9000**：超分 FSR 4 FP8；帧生成可选 FSR 4 或 XeSS。
- **RX 7000 / 6000**：超分在驱动支持时走 FSR 4 INT8，否则自动回退 FSR 3.1.6；帧生成强制 XeSS（FSR 4 补帧不可选，启动器有黄色说明）。
- **启动器默认英文**，支持 13 种语言，可切换简体中文；Play 页、F9 / F10 文案均已本地化。
- 帧生成技术的切换（FSR 4 / XeSS）需要重启；XeSS 已开启时，倍率 **Off / 2× / 3× / 4×** 可在 F10 中热切换。

---

## 核心亮点

- **AMD 内置 XeSS 4× 帧生成**：不依赖 OptiScaler 等外部代理注入，直接在主程序内对官方 `libxess_fg.dll 1.3.1.78` 做校验后内存解锁，失败自动回滚并回退 2×。
- **XeFGPacing 多帧节拍控制**：解决“数值 4× 但体感 1×”的生成帧突发问题，让 3× / 4× 生成帧按时间槽均匀输出。优先走 Provider 自有调度器，调度器不活跃时回退 QPC 墙钟节拍。
- **内置 AMD 神经渲染（NR · 望月，实验性）**：在 FSR 超分之前运行望月神经渲染，启动器开关、F10 神经渲染设置页、F11 实时开关与 F9 状态显示全部集成在 VDL-FSR 内；运行依赖可在启动器「运行库」页安装或修复，未安装时开关置灰并提示。关闭时 `winmm.dll` 保持停放状态，不注入任何 AMD-NR 钩子。
- **F10 实时热切换**：XeSS 活跃时无需重启即可在 Off / 2× / 3× / 4× 之间切换；只切换帧生成技术（FSR 4 / XeSS）需要重启。
- **FSR 4 自动选型**：RX 9000 默认 FSR 4 FP8；RX 7000 / 6000 在驱动支持时走 FSR 4 INT8，否则自动回退 FSR 3.1.6。
- **FSR 4 / XeSS 自动分流**：RX 9000 可选 FSR 4 或 XeSS；RX 7000 及更早强制 XeSS，并在启动器置灰 FSR 4 补帧并给出说明。
- **真实的稳定性修复**：F10 关闭帧生成崩溃（`0x887A0006`）、启动光追 `ExecuteIndirect` 崩溃、车玻璃闪烁、雨滴缺失、夜间灯光/玻璃条纹、显存分页保护等。
- **RX 7000 显存优化开关**：启动器新增「显存优化（RX 7000）」一行（默认开启），对 RX 7000 及更早 Radeon 卡启用与 RX 9000 相同的分批纹理清理和精细贴图提前释放。
- **键鼠与载具手感修复**：自适应鼠标/摇杆预测、鼠标主副键交换（`SM_SWAPBUTTON`）、菜单键盘边沿取回焦点、钻机/举重触发上下文、mips 分片完成掩码，以及鼠标空闲后恢复原版载具镜头自动回正。
- **一体化启动器**：现代毛玻璃（glassmorphism）视觉与深色红黑主题；Play 快速画质、运行库管理、存档备份与导入、着色器预热、Mods 管理、日志查看、13 种语言、F9/F10 覆盖层。

---

## 帧生成选择矩阵

| 显卡 | 超分 | 帧生成 | 最高倍率 |
| --- | --- | --- | --- |
| RX 9000（RDNA 4） | FSR 4 FP8 | FSR 4 帧生成（默认）或 XeSS | FSR 4：2× · XeSS：4× |
| RX 7000 / 6000 | 驱动支持时 FSR 4 INT8，否则 FSR 3.1.6 | 仅 XeSS | 4× |
| 更早的 Radeon | 支持时 FSR 3.1.6 | 仅 XeSS | 4× |

> **XeSS 3× / 4× 要求**：`xess\libxess_fg.dll` 必须为 **1.3.1.78**（Intel XeSS SDK 3.0.2）。其他版本校验失败会自动回退 2×。首次启动选择 XeSS 作为帧生成技术以创建 XeSS 交换链；启动后可在 F10 中热切换 Off / 2× / 3× / 4×。

### 模式对比

| 项目 | 关闭 / 原生 | XeSS 2× | XeSS 3× | XeSS 4× |
| --- | --- | --- | --- | --- |
| 每真实帧输出画面 | 1 | 2 | 3 | 4 |
| 多帧解锁 | 否 | 否 | 是 | 是（最高 3 个插值帧） |
| 节奏控制 | — | 原生 2× 节奏 | XeFGPacing | XeFGPacing |
| F10 运行中切换 | — | 支持 | 支持 | 支持 |
| FSR 4 帧生成 | — | 最高 2× | 不可用 | 不可用 |

---

### 为什么不用 FSR 3 帧生成

- FSR 3 帧生成在当前 AMD 兼容管线中存在兼容性问题，可能出现画面异常或稳定性问题，因此不再作为推荐路径。
- RX 9000：优先使用 FSR 4 帧生成（最高 2×）；需要 3×/4× 时切换到 XeSS。
- RX 7000 及更早：不支持 FSR 4 帧生成，FSR 3 帧生成也存在兼容问题，因此统一走 XeSS 2×/3×/4×。
- FSR 4 帧生成本身最高只有 2×；本分支把多帧能力放在 XeSS 路径上（2×/3×/4× + XeFGPacing）。
- 因此 RX 9000 优先走 FSR 4 帧生成，RX 7000 及更早因没有 FSR 4 补帧，改成 XeSS 补帧。

---

### AMD 超分与帧生成组合搭配

超分（Upscaler）和帧生成（Frame generator）是独立选择，不需要强行同一家：

| 显卡 | 推荐超分 | 推荐帧生成 | 最高补帧 | 说明 |
| --- | --- | --- | --- | --- |
| RX 9000 | FSR 4 FP8 | FSR 4 帧生成 | 2× | 原生 FSR 4 搭配，画质/稳定性优先 |
| RX 9000 | FSR 4 FP8 | XeSS | 4× | 需要 3×/4× 时使用，超分仍是 FSR 4 |
| RX 7000 / 6000 | 驱动支持时 FSR 4 INT8，否则 FSR 3.1.6 | XeSS | 4× | 不使用 FSR 3 帧生成；FSR 4 超分可以配 XeSS 补帧 |
| 更早 Radeon | FSR 3.1.6 | XeSS | 4× | 仅 XeSS 帧生成 |

- **FSR 4 超分 + XeSS 帧生成** 是 AMD 分支的推荐组合之一，尤其在 RX 7000 / 6000 上可获得 FSR 4 超分与最高 4× 补帧。
- RX 9000 如果选择 FSR 4 帧生成，最高只有 2×；要开 3×/4× 必须把 Frame generator 切换为 XeSS。
- 帧生成技术（FSR 4 ↔ XeSS）切换需重启游戏；XeSS 活跃时 Off / 2× / 3× / 4× 可在 F10 热切换。
- RX 7000 及更早：FSR 4 补帧不可用，FSR 3 补帧存在兼容问题，所以启动器置灰 FSR 4 并给出黄色提示，统一推荐 XeSS。

---

## 内置神经渲染（NR，实验性）

AMD 神经渲染（NR · 望月 Mochizuki）已内置集成到 VDL-FSR，作为**可选的实验性**功能在 FSR 超分之前运行；运行依赖可在启动器「运行库」页安装。测试前请备份存档和配置。

- **启动器开关**：在 **Play → 画质** 与 **设置 → 超分与帧生成** 中开启或关闭 NR；依赖缺失或不完整时开关置灰并给出黄色提示。
- **F10 → 神经渲染**：提供望月模型、渲染比例、通道数、强度、风格、时域稳定性等参数，NR 运行时支持热应用。
- **F11 实时开关**：游戏内一键开关 NR，并使用 VDL-FSR 风格提示。
- **F9 性能面板**：显示神经渲染是否已启动。
- **干净关闭**：启动器关闭 NR 时，`winmm.dll` 以 `winmm.dll.nr` 停放，游戏启动时不挂载 AMD-NR 钩子、不弹 NR 提示，F11 无效；F10 神经渲染页在运行库已安装时仍可编辑并写入 `OptiScaler.ini`，使启动器开关保持同步，下次启动生效。
- **隐藏原生 AMD-NR 界面**：关闭 F12 原生 AMD-NR / OptiScaler 菜单，原生欢迎页、运行提示和 F11 提示均被抑制，统一使用 VDL-FSR 的提示样式。
- **依赖包**：可在运行库页安装或修复 **AMD 神经渲染依赖（AMD-NR / 望月）**，或通过 **导入文件…** 导入 `VDL-FSR-NR-deps.zip`（内含已修补的 AMD-NR 代理、望月运行时、图像流 DLL、模型权重/着色器、OptiScaler 模块、默认 `OptiScaler.ini` 与 VC++ 运行库）。

---

## 快速开始

1. 从 [Releases](../../releases/latest) 下载 **`VDL-FSR-0.5.0p4-ds.1-win64.zip`**，解压到游戏目录之外的独立文件夹。
2. 运行 **`vdl-fsr-launcher.exe`**。
3. 选择游戏目录（包含 `MicrosoftGame.config` 的文件夹）。
4. 打开启动器 **运行库** 页，安装或导入必需运行库：
   - Microsoft Direct3D 12 Agility SDK
   - AMD FidelityFX（FSR 4 / FSR 3）
   - Intel XeSS 3.0.2（`libxess.dll`、`libxess_fg.dll`、`libxell.dll`）
   - SDL3
5. （可选，实验性）在 **运行库** 页安装 **AMD 神经渲染依赖（AMD-NR / 望月）**，或通过 **导入文件…** 导入 `VDL-FSR-NR-deps.zip`；随后在 Play / 设置中开启神经渲染。
6. 在 Play 页选择显卡预设、分辨率、超分与帧生成（想要 3×/4× 请将 Frame generator 设为 **XeSS**），点击 **Play**。

运行库 DLL **不随 win64 包附带**，可在启动器运行库页联网安装，或手动导入离线运行库整合包。

### 选项表

| 选项 | 可选值 | 说明 |
| --- | --- | --- |
| Console profile | Series S / Series X | Series S 占用更少显存，Series X 画面细节更多 |
| Resolution | 2560×1440、1920×1080 等 | 输出分辨率 |
| Upscaler | Auto / Native / Quality / Balanced / Performance | 超分模式，Auto 按显卡自动选型 |
| Frame generation | Off / 2× / 3× / 4× | 选择 XeSS 时支持 2×/3×/4× |
| Frame generator | FSR 4 / XeSS | 切换技术需重启；RX 7000 及更早仅 XeSS |
| FPS cap | Auto / 20 / 30 / 40 / 60 | 帧率上限 |
| 启动器语言 | 13 种，默认 English | 设置 → Game & Launcher → Launcher Language |
| 游戏内热键语言 | 跟随启动器 / 英文 / 中文 | 影响 F9 / F10 覆盖层语言 |

---

## 启动器功能

- **Play**：显示显卡与显存、游戏目录、运行库状态、着色器状态；快速调整分辨率、超分、帧生成、帧率上限；一键着色器预热与启动。
- **运行库**：统一管理 D3D12 Agility SDK、AMD FidelityFX、Intel XeSS 3.0.2、SDL3，支持联网安装与离线导入，带 SHA-256 校验，XeSS 已设为必需运行库。
- **存档（Saves）**：查看当前存档、手动备份、更新/导入前自动备份、恢复备份、从其他安装目录导入。
- **Mods**：管理额外 Mods 文件夹，识别 `.dll` / `.asi` 模组。
- **日志（Logs）**：应用内查看启动日志、运行器输出与错误状态，便于反馈。
- **设置（Settings）**：默认英文、窗口大小与最大化状态记忆、界面缩放、桌面快捷方式、F9/F10 字体大小、PlayStation 输入与 DualSense 自适应扳机 / 灯条选项等。
- **着色器预热**：提前翻译并缓存管线，减少首次进入游戏时的编译卡顿。

---

## 首次启动

- 第一次启动会编译着色器与渲染管线，耗时取决于 CPU 与缓存状态；启动器顶部会显示“正在编译渲染管线”进度。
- 已经编译的内容会被缓存，后续启动更快；建议非首次启动前先点一次 **Prepare shaders**。
- 如果首次启动过程中游戏关闭，直接重新启动即可，已完成的缓存会保留。
- F9：切换性能覆盖层（Off → 精简 → 完整）；F10：打开游戏内设置菜单（画面 / 高级 / 操控）。
- 在 F10 → Picture 中可以看到 `Frame generation = 4x`、`Frame generator = xess`，并标注 `at once` / `next start`。

---

## AMD 上的性能

> 以下为本机日志实测样本，**不是受控基准**：场景、画质、驱动与后台负载未统一控制，只用于说明 4× 倍率与 XeFGPacing 的实际计数/节奏表现。

### RX 9070 · XeSS 4× 日志实测

测试平台：**AMD Ryzen 7 9700X · Radeon RX 9070 16GB · 32GB DDR5 · 2560×1440 原生分辨率**；渲染器：VDL-FSR 0.4.0；帧生成：XeSS 4×；日志时间 2026-12-17。

| 指标 | 读数（日志中较高平稳窗口） |
| --- | --- |
| 真实帧间隔（real frame） | 24.1 ms（约 41.5 fps） |
| 单生成帧目标间隔 | 6.03 ms/frame |
| 输出展示帧 | 41.9 presents/s；167.7 pictures/s（约 4×） |
| Pacing gap | 平均 12.0 ms / 最小 4.9 ms / 最大 56.3 ms |
| Scheduler 调用 | 0 refused；平均调度内耗时 8.96 ms |
| 5 秒窗口最长 Present 间隔 | 34.0 ms，0 次超过 50 ms |

日志中的关键行示例：

```text
XeSS frame generation: 41.9 presents a second, 167.7 pictures shown; ...
XeFG pacing: 4X, real frame 24.11 ms (41.5 fps), target 6.03 ms/frame;
gap 11.99 avg / 4.89 min / 56.29 max ms over 418 frames;
scheduler 23147 calls, 0 refused, 8.96 ms avg inside;
deadlines 34717 calls, 11573 rebased, 11543 clamped
```

### 不同倍率日志样本

| 模式 | 真实帧 presents/s | 输出 pictures/s | 输出倍率 | 节奏控制 |
| --- | --- | --- | --- | --- |
| 关闭 / 基础帧（参考） | 51.0 | 51.0 | 1.0× | 2K 原生无补帧参考值；未单独受控基准 |
| XeSS 2× | 43.2 | 86.4 | 2.0× | Provider 原生 2× 节奏 |
| XeSS 3× | 39.0 | 117.1 | 3.0× | XeFGPacing |
| XeSS 4× | 41.9 | 167.7 | 4.0× | XeFGPacing |

> 测试平台同上：Ryzen 7 9700X / Radeon RX 9070 16GB / 32GB / 2560×1440 原生。2×/3×/4× 取各倍率日志中较高的平稳窗口读数（不同时间/场景）；关闭/基础帧以 51.0 fps 作为 2K 原生无补帧参考值（非受控基准；原日志中 60 fps 读数来自 60 fps 限制窗口）。建议用 F9/日志实测 Off 后替换精确值。

---

## 对比表格

### VDL-FSR 0.5.0p4-ds.1 与上游 VODKA-rdna 的差异

| 能力 | VODKA-rdna | VDL-FSR 0.4.0 |
| --- | --- | --- |
| AMD 超分 | FSR 3.1.6 | RX 9000：FSR 4 FP8；RX 7000 / 6000：驱动支持时 FSR 4 INT8，否则 FSR 3.1.6 |
| AMD 帧生成 | FSR 帧生成 2× | FSR 4 帧生成 2×；XeSS 2× / 3× / 4× |
| XeSS 多帧解锁 | 官方上限 2× | 对 `libxess_fg.dll 1.3.1.78` 做校验后内存解锁，最高 4× |
| 多帧节拍控制 | — | XeFGPacing（3× / 4×） |
| 运行中切换倍率 | — | XeSS 活跃时 F10 切换 Off / 2× / 3× / 4× |
| 启动器 | vodka-launcher | 默认英文、13 种语言、运行库管理、存档备份、Mods、日志、着色器预热 |
| 帧生成选择逻辑 | — | RX 9000 可选 FSR 4 / XeSS；RX 7000 及更早强制 XeSS 并说明原因 |

> 表中上游能力仅按 VODKA-rdna 公开说明概括；不同分支版本可能存在差异。帧率、稳定性与画质表现取决于显卡、驱动、游戏版本与场景。

### 推荐选择

| 场景 | 推荐设置 |
| --- | --- |
| RX 9000 追求最高补帧倍率 | Frame generator = **XeSS**，Frame generation = **4×** |
| RX 9000 想用 FSR 4 补帧 | Frame generator = **FSR 4**，Frame generation = **2×** |
| RX 7000 / 6000 超分 | Upscaler = Auto（驱动支持时 FSR 4 INT8，否则 FSR 3.1.6） |
| RX 7000 及更早补帧 | Frame generator = **XeSS**，2× / 3× / 4× 任选 |
| 想要更稳的真实帧节奏 | 先看 F9 的 1% low / 最长帧，再尝试 3× 或 2× |

---

## 稳定性修复

本分支已包含：

- 修复 F10 关闭帧生成时的 GPU use-after-free 崩溃（`0x887A0006`）。
- 修复启动光追 `ExecuteIndirect` 崩溃。
- 修复可破坏玻璃闪烁。
- 修复雨滴缺失。
- 修复夜间灯光 / 玻璃条纹。
- 显存分页保护，减少显存压力导致的异常。
- XeSS 热切换后清理历史，减少残影 / 延迟状态干扰。

---

## 日志与故障排查

- 日志位置：启动器目录下 `logs\launcher.log`。
- XeSS 相关日志关键词：
  - `XeSS frame generation: its swap chain presents`：启动时实际倍率与解锁状态
  - `XeSS frame generation: ... presents a second, ... pictures shown`：每 5 秒真实帧与输出帧计数
  - `XeFG pacing:`：4× 节拍、gap、scheduler refused、deadline 统计
  - `XeSS frame generation: multiplier switched at once`：F10 运行中切换成功
- 常用开关：
  - `LARP_XESS_FG=2|3|4`：启动时强制 XeSS 倍率（必要时）
  - `LARP_XESS_FG_PACING=0`：关闭 XeFGPacing，仅用于排查
  - `LARP_XESS_FG=0`：启动时关闭 XeSS 帧生成
- 如果 XeSS 3× / 4× 没有生效，先检查：
  1. `xess\libxess_fg.dll` 是否为 `1.3.1.78`
  2. 日志是否出现 `unlocked=4` 或校验失败回退
  3. 启动时 Frame generator 是否选择了 XeSS
  4. 是否被 FSR 4 的 2× 上限限制

---

## 要求

- Windows 10 / 11 x64
- 支持 Direct3D 12、Shader Model 6.6 与硬件光线追踪的 AMD Radeon 显卡
- 支持 AVX2 的 x86-64-v3 CPU
- 你自备的 Xbox Series 版本游戏副本
- Direct3D 12 Agility SDK、AMD FidelityFX、Intel XeSS 3.0.2、SDL3（可通过启动器安装或导入）
- RX 7000 / 6000 FSR 4 INT8 需要较新的 Adrenalin 驱动；否则回退 FSR 3.1.6
- NVIDIA 显卡请使用 [VODKA](https://github.com/skuza-oss/vodka)

---

## 从源码构建

前置：Rust toolchain（见 `rust-toolchain.toml`）、Node.js + npm、Windows 构建工具。

```bash
# 主程序
cargo build --release -p larp
# 输出：target/release/vodka.exe（发布时命名为 vdl-fsr.exe）

# 启动器前端 + Tauri 可执行文件
cd launcher
npm ci
npm run build
cargo build --release --manifest-path src-tauri/Cargo.toml
# 输出：launcher/src-tauri/target/release/larp-launcher.exe
#       （发布时命名为 vdl-fsr-launcher.exe）
```

关键源码：

- `crates/larp-gpu/src/xeunlock.rs`：`libxess_fg.dll 1.3.1.78` 校验后内存解锁
- `crates/larp-gpu/src/xepacing.rs`：XeFGPacing 调度器与 QPC 墙钟回退
- `crates/larp-gpu/src/xefg.rs`：XeSS 帧生成与运行中 2×/3×/4×/关闭切换
- `launcher/src/`：Tauri 启动器界面与 13 种语言
- `scripts/verify-xess-rx7000.ps1`：从日志校验 RX 7000 及更早系列的 XeSS 换链
- `scripts/test-xess-rx7000-sim.ps1`：验证脚本的模拟自测

---

## 协议与署名

本项目使用 **GPL-3.0-or-later**，详见 [LICENSE](LICENSE)。

这是 **hajiyang** 的下游迭代，特别感谢 **VODKA** 与 **vodka-rdna** 提供的兼容层基础、AMD 变通与上游迭代，并基于以下工作：

- [VODKA](https://github.com/skuza-oss/vodka) by skuza-oss 及其贡献者 —— 基础运行器
- [vodka-rdna](https://github.com/VGLALALA/vodka-rdna) by VGLALALA 及其贡献者 —— AMD 兼容性修复
- larp / larp AMD 贡献者 —— 着色器与 AMD 变通方案
- OptiScaler / AMD-NR 贡献者与 **Coldwood1026** —— XeFG 解锁研究与 XeFGPacing 思路
- AMD FidelityFX 与 Intel XeSS SDK 及其作者

本项目永久免费，禁止付费售卖；与游戏开发商/发行商及 AMD、Intel、NVIDIA 无隶属或背书关系。所有商标与 SDK 归其各自所有者。

---

## 反馈

- 提交问题：请带上显卡型号、驱动版本、启动器设置与 `logs\launcher.log` 相关片段。
- 下载与更新：见 [最新 Release](../../releases/latest) 与 `SHA256SUMS.txt` 校验文件。
