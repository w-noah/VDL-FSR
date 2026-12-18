# VDL-FSR

[English](README.md) · **简体中文**

面向 **AMD Radeon 显卡** 的 Xbox Series 兼容层与启动器：在 Windows PC 上运行你自备的 Xbox Series 版本游戏，集成 **FSR 4 超分**、**XeSS 2× / 3× 帧生成**、**XeFGPacing 多帧节拍控制**，以及 F9 性能面板与 F10 游戏内设置菜单。

> **需要自备游戏副本。** 本仓库只包含源码、工具与文档，不包含游戏本体、游戏素材、存档、缓存、专有 SDK 二进制或反作弊绕过。本项目与游戏开发商/发行商及 AMD / Intel / NVIDIA 无隶属关系。

---

## 本 fork 的手柄改动

在上游 0.5.0p1 的基础上，按 larp-amd、vodka-rdna 同一套基座补入完整的 **DualSense / PS5 手柄栈**：

- **自适应扳机**：按武器下发扳机效果，力度可调（`LARP_DS_TRIGGER_STRENGTH`），赛车场景带 R2 notch。
- **灯条**颜色与亮度，**PS5 触觉反馈**（`LARP_DS_HAPTICS`）含车辆引擎曲线。
- **手柄扬声器**按系统端点音量出声，含引擎触觉与 PS5 震动曲线。
- **自适应限速**（`LARP_DS_SPEED_LIMITER`）、DualSense 总开关（`LARP_DUALSENSE`），`LARP_DS_LOG` 打开日志。
- **SDL 独占触摸板手势**（本 fork 独有）：平移、捏合、滑动分别映射为鼠标拖动 / 缩放 / 十字键，不依赖 Steam Input。用 `LARP_DS_TOUCHPAD` 配置（`off`、`gestures`、`cursor`）。

## 为什么选择 VDL-FSR

- **AMD 单链路简化配置**：超分自动选型。RX 9000 使用 FSR 4 FP8；RX 7000 / 6000 在驱动达标时使用 FSR 4 INT8，否则自动回退 FSR 3.1.6。
- **XeSS 3× 帧生成**：对 `libxess_fg.dll 1.3.1.78` 做内存多帧解锁，并加入 XeFGPacing 节拍调度，避免生成帧突发导致“数值 3×、体感 1×”。
- **F10 运行中热切换**：XeSS 帧生成运行中可在 **2× / 3× / 关闭** 之间即时切换，无需重启；帧生成技术（FSR 4 / XeSS）切换仍需重启生效。
- **RX 7000 及更早系列强制 XeSS**：启动器中 FSR 4 补帧选项置灰并显示黄色说明；RX 9000 可选 FSR 4 或 XeSS。
- **稳定性与画质修复**：F10 关闭帧生成崩溃（0x887A0006）、启动光追 `ExecuteIndirect` 崩溃、车玻璃闪烁、雨滴缺失、夜间灯光/玻璃条纹、显存分页保护等。
- **界面与体验**：F9 性能座舱、F10 主机控制台、GPU/CPU/显存遥测、13 种启动器语言（默认英文）、游戏内中英文覆盖层。

---

## 快速开始

1. 从 [Releases](../../releases/latest) 下载 **`VDL-FSR-0.5.0p1-ds.1-win64.zip`**，解压到游戏目录之外的独立文件夹。
2. 运行 **`vdl-fsr-launcher.exe`**。
3. 选择游戏目录（包含 `MicrosoftGame.config` 的文件夹）。
4. 打开启动器 **运行库** 页，安装或导入必需运行库：
   - Microsoft Direct3D 12 Agility SDK
   - AMD FidelityFX（FSR 4 / FSR 3）
   - Intel XeSS 3.0.2（`libxess.dll`、`libxess_fg.dll`、`libxell.dll`）
   - SDL3
5. 调整画面设置，点击 **Play**。

运行库 DLL **不随 win64 包附带**，可在启动器运行库页联网安装，或手动导入离线运行库整合包。

### 帧生成选择表

| 显卡 | 超分 | 帧生成 | 最高倍率 |
| --- | --- | --- | --- |
| RX 9000（RDNA 4） | FSR 4 FP8 | FSR 4 帧生成（默认）或 XeSS | FSR 4：2× · XeSS：3× |
| RX 7000 / 6000 | 支持时 FSR 4 INT8，否则 FSR 3.1.6 | 仅 XeSS | 3× |
| 更早 Radeon | 支持时 FSR 3.1.6 | 仅 XeSS | 3× |

> **XeSS 3× 要求：** `xess\libxess_fg.dll` 必须为 **1.3.1.78**（Intel XeSS SDK 3.0.2）。其他版本校验不通过会自动回退 2×。XeSS 需在启动时开启以创建交换链；启动后可在 F10 中实时切换 关闭 / 2× / 3×。

### 游戏内按键

- **F9**：切换性能面板（关闭 → 精简 → 完整）
- **F10**：打开/关闭设置菜单（画面、高级、操控）

---

## 运行需求

- Windows 10 / 11 x64
- 支持 Direct3D 12、Shader Model 6.6 与硬件光线追踪的 AMD Radeon 显卡
- 支持 AVX2 的 x86-64-v3 处理器
- 自备合法的 Xbox Series 版本游戏副本
- Direct3D 12 Agility SDK、AMD FidelityFX、Intel XeSS 3.0.2、SDL3
- RX 7000 / 6000 使用 FSR 4 INT8 需要较新 Adrenalin 驱动（26.6.2+ / 26.10.1+），否则自动回退 FSR 3.1.6
- NVIDIA 显卡请使用 [VODKA](https://github.com/skuza-oss/vodka)

---

## 从源码构建

前置：Rust 工具链（见 `rust-toolchain.toml`）、Node.js + npm、Windows 构建工具。

```bash
# 1) 主程序
cargo build --release -p larp
# 产物：target/release/vodka.exe（发布时重命名为 vdl-fsr.exe）

# 2) 启动器前端 + Tauri 可执行文件
cd launcher
npm ci
npm run build
cargo build --release --manifest-path src-tauri/Cargo.toml
# 产物：launcher/src-tauri/target/release/larp-launcher.exe
#       （发布时重命名为 vdl-fsr-launcher.exe）
```

关键源码：

- `crates/larp-gpu/src/xeunlock.rs` — `libxess_fg.dll 1.3.1.78` 内存多帧解锁（含 PE/字节校验与失败回滚）
- `crates/larp-gpu/src/xepacing.rs` — XeFGPacing 调度与墙钟回退
- `crates/larp-gpu/src/xefg.rs` — XeSS 帧生成与 2× / 3× / 关闭热切换
- `launcher/src/` — 启动器界面与多语言
- `scripts/verify-xess-rx7000.ps1` — 从日志验证 RX 7000 及更早系列 XeSS 换链是否生效
- `scripts/test-xess-rx7000-sim.ps1` — 验证脚本自测

---

## 常见问题

**免费吗？** 永久免费使用、传播和转发，禁止任何形式的付费售卖、付费群或付费下载。

**为什么 FSR 4 没有 3×？** 当前 FSR 4 帧生成上限为 2×；3× 走 XeSS 路径，且要求 `libxess_fg.dll 1.3.1.78`。选择 FSR 4 时启动器会自动禁用 3× 并回退 2×。

**XeSS 3× 日志显示 3× 但体感还是一倍？** 0.4.0 已加入 XeFGPacing 节拍控制。开启 3× 进游戏后查看 `logs\launcher.log` 中的 `XeFG pacing:` 统计。

**为什么切换帧生成技术需要重启？** FSR 4 和 XeSS 使用不同的交换链路径。XeSS 已开启时，2× / 3× / 关闭可以运行中热切换；FSR 4 与 XeSS 之间切换下次启动生效。

**为什么默认是英文？** 启动器默认语言为英文，可在 设置 → 语言 中切换为简体中文、繁體中文或其他语言。

**日志在哪里？** 启动器目录下 `logs\launcher.log`，以及游戏数据目录中的崩溃日志。

---

## 许可证与致谢

使用 **GPL-3.0-or-later** 许可证，详见 [LICENSE](LICENSE)。

本项目由 **hajiyang** 下游迭代，基于：

- [VODKA](https://github.com/skuza-oss/vodka)（skuza-oss 及贡献者）
- [vodka-rdna](https://github.com/VGLALALA/vodka-rdna)（VGLALALA 及贡献者）
- larp / larp AMD 贡献者
- OptiScaler / AMD-NR 贡献者与 **Coldwood1026**（XeFG 解锁与 XeFGPacing 思路）
- AMD FidelityFX、Intel XeSS SDK 及其各自作者

本项目与 Rockstar Games、Take-Two、AMD、Intel、NVIDIA 无隶属或授权关系。
