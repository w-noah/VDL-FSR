# DualSense 手柄接入说明（本 fork 的做法）

> 面向人和 AI：读完这篇就知道本 fork 改了什么、为什么改、怎么验证、合并上游时别踩什么坑。
> English one-liner: this fork does **not** use the repo's built-in PS5 HID hooks — it swaps in the full `dualsense-ps5-parity` 1.3 stack (9 files) and lets SDL hand the DualSense to it; the built-in hooks stay in the tree but are never installed.

---

## 1. 一句话

- **谁来管 DualSense**：`crates/larp-hle/src/modules/gameinput/dualsense/`（9 个文件，搬自 `Chris346logo/dualsense-ps5-parity` 1.3）。
- **谁来发现手柄**：SDL。`sdl.rs` 只对 `SDL_GetRealGamepadType == SDL_PS5` 的手柄取出 HID 路径，交给 `dualsense::opened()`。
- **上游原有 PS5 实现**：代码还在（`playstation.rs` / `ps5_trigger.rs` / `vehicle_notch.rs` / `vehicle_limiter` / `haptics.rs`），但入口 `install_dualsense_triggers()` 是空函数，**不安装、不生效**。

## 2. 为什么不用自带的实现

自带的 HID 钩子那套在实机上效果不理想：触觉乱震、扳机段落感不跟手、灯条与实际状态不同步。parity 是按 PS5 原版行为逐项复刻（扳机曲线/档位、灯条、马达档位、触觉频段与增益、R2 notch、车辆触觉、限速器、手柄扬声器），实机手感与 PS5 一致，所以整体替换，而不是继续在自带实现上打补丁。

## 3. 改了哪几处（一共 4 处）

| 文件 | 改动 | 作用 |
|---|---|---|
| `gameinput.rs` | `install_dualsense_triggers()` 改成空壳，注释说明“手柄工作已移到 `dualsense`”；新增 `install_dualsense_audio()` → `dualsense::install()`；`shutdown()` 里加 `dualsense::release()` | 切断老实现，接上 parity |
| `gameinput/dualsense/*.rs` | 新增 9 个文件：`mod / haptics / trigger / rumble / notch / vehicle / limiter / speaker / watch` | parity 的全部功能 |
| `gameinput/sdl.rs` | SDL 成为唯一手柄来源；对 PS5 类型的手柄把 HID 路径交给 `dualsense`；增加 `SDL_EVENT_GAMEPAD_TOUCHPAD_DOWN/MOTION/UP` 事件泵 | 让 parity 能读写手柄、并拿到触摸板事件 |
| `gameinput/menumouse.rs`、`gameinput/touchpad.rs` | 触摸板拖动/滚轮/缩放接到地图与菜单；`frame_from_sdl()` / `packets_of()` 把 SDL 触摸点打包成 parity 要的帧 | 触摸板手势（PS5 独占触摸板当鼠标用） |

没有改：`mnk.rs`、`ps5_trigger.rs`、`vehicle_notch.rs`、`playstation.rs`、`haptics.rs`、启动器代码结构、存档/缓存/着色器链路。

> 严格说表里第 4 行是三处小改，但同属“触摸板手势”一件事，合并上游时按一组看。

## 4. 行为开关

| 环境变量 | 取值 | 效果 |
|---|---|---|
| `LARP_DUALSENSE` | `auto`（默认）/ `1` / `0` | `0`：完全不接 parity，DualSense 当普通 SDL 手柄用；`auto`：只有真检测到 DualSense 才接管 |
| `LARP_DS_TRIGGERS` | `1` / `0` | 自适应扳机开关 |
| `LARP_DS_TRIGGER_STRENGTH` | `off / weak / medium / strong` | 扳机力度 |
| `LARP_DS_LIGHTBAR` | `dynamic` / 固定 RGB / `off` | 灯条 |
| `LARP_DS_HAPTICS` | `1` / `0` | 音频转触觉 |

启动器设置页对应 `dsInput / dsTriggers / dsTriggerStrength / dsLightbar / dsHaptics`，用户不用碰环境变量。

## 5. 对其他手柄有没有影响

没有。接管的判定只有一条：SDL 报的真实类型是 PS5（`SDL_PS5`）。Xbox / 通用手柄继续走原来的 XInput + SDL 路径；键盘鼠标、提示图标不受影响；DualSense 与 Xbox 手柄同时插也能各走各的（SDL 认出的 PS5 手柄会阻止 HID 二次读取，避免同一手柄被读两遍）。

## 6. 合并上游时注意（最重要的两条）

1. **`install_dualsense_triggers()` 必须保持空壳**。上游如果改了这个函数的实现或签名，合进来时保留空体、把调用指向 `install_dualsense_audio()`。否则老实现会和 parity 同时写扳机/灯条，出现“乱震、扳机不跟手”的旧毛病。
2. **`sdl.rs` 是双方的交叉点**（本 fork 与上游约差 234 行）。上游若新增设备类型、改手柄枚举或热插拔逻辑，需要把那段搬进本 fork 的 `sdl.rs`，否则可能出现某类新手柄插上不识别。

权威文件清单（改动全集）：

```
crates/larp-hle/src/modules/gameinput.rs
crates/larp-hle/src/modules/gameinput/dualsense/{mod,haptics,trigger,rumble,notch,vehicle,limiter,speaker,watch}.rs
crates/larp-hle/src/modules/gameinput/sdl.rs
crates/larp-hle/src/modules/gameinput/menumouse.rs
crates/larp-hle/src/modules/gameinput/touchpad.rs
```

## 7. 怎么验证生效

- 日志：启动后应有 `DualSense: ...` 开头的行；`LARP_DUALSENSE=0` 时是 `DualSense: off (LARP_DUALSENSE=0)`。
- 实机四项：① 枪械扳机有分段段落感、力度随设置变化；② 灯条跟随游戏状态（或固定色）；③ 手柄扬声器有声（parity 专属，自带实现是静音的）；④ 触摸板能拖动地图/缩放。
- 无 DualSense 时：Xbox 手柄照常可用，即回归“其他手柄不受影响”。

## 8. 来源与许可

parity 源码来自 `Chris346logo/dualsense-ps5-parity`（1.3），GPL-3.0-or-later，与本仓库一致；本 fork 只是把它接到 SDL 独占手柄的路径上，并为触摸板补了 SDL 事件桥。
