# 屏模组：显示与触摸驱动

屏模组含两颗芯片，驱动来源与版本在此指定。型号与引脚见 `DEVICE-FACTS.md`；数据手册见 `../../docs/datasheets/`。

---

## 一、芯片与驱动

| 芯片 | 角色 | 驱动来源 | 版本 |
|---|---|---|---|
| `GC9307` | 显示控制器 | crate `gc9307-async`，`default-features = false` | `0.1.1`（`checksum d24356d377f936fa70378f3d0c98a0e700633f13a5be8fc1e204aa80ac40c76b`） |
| `CST816D` | 电容触摸 | crate `cst816d`，启用 `async` 特性，驱动为 `I2c<'_, Async>` | `0.1.2`（`checksum e550967104d00530b4ff11b3bb7b315a111843fcbfff184d3bc19e396672d732`，`MIT OR Apache-2.0`，MSRV 1.85；`0.1.0`/`0.1.1` 已 yank） |

两者都基于 `esp-hal` 1.3.0（配 `esp-bootloader-esp-idf` 0.7.0、`esp-println` 0.19.0、`esp-backtrace` 0.21.0）与 `embedded-graphics-core` 0.4.1；工具链 `esp` channel，目标 `xtensa-esp32s3-none-elf`。

`cst816d` 面向 `embedded-hal` 1.0 的 `I2c` trait，`esp_hal::i2c::master::I2c` 在 Blocking 模式实现了该 trait，可直接传入。`async` 特性要求 `embedded-hal-async` 的 `I2c`，即 `esp-hal` 的 Async 驱动模式；该特性由 `#[cfg(feature = "async")]` 选择实现块，会翻转整张依赖图，不能与同步构建混用。

---

## 二、显示 `GC9307`

### 2.1 接口

| 信号 | GPIO | 说明 |
|---|---|---|
| `SCLK` | 12 | SPI 时钟 |
| `MOSI` | 11 | SPI 数据 |
| `DC` | 10 | 数据/命令 |
| `CS` | 15 | 片选，10kΩ 排阻上拉 |
| `RES` | 14 | 复位，10kΩ 排阻下拉 |
| 背光正 | 16P 第 2 触点 | 由 `BSS84AKW` 开关控制 |

### 2.2 约束

- `CS` 与 `RES` 在上电各有约 60µs 低电平毛刺，初始化必须在其后。
- `RES` 排阻为下拉，复位期间保持低，属正常复位状态。
- SPI 速率：固定 20MHz（`firmware/src/display.rs` 的 `SPI_FREQUENCY_MHZ`）；40MHz 未启用。

### 2.3 驱动使用

`gc9307-async` 只做控制器初始化与写帧，不做界面。像素格式、分辨率与初始化序列由该 crate 与屏模组规格决定，不在本仓库复制。

---

## 三、触摸 `CST816D`

### 3.1 接口

| 信号 | GPIO | 说明 |
|---|---|---|
| `I2C2_SDA` | 8 | 4.7kΩ 上拉 |
| `I2C2_SCL` | 9 | 4.7kΩ 上拉 |
| `CTP_IRQ` | 17 | 4.7kΩ 上拉 |
| `TP_RESET` | 16 | 10kΩ 排阻下拉 |

### 3.2 驱动与协议

触摸用已发布的 `cst816d` crate（仓库 `IvanLi-CN/cst816d-rs`，crates.io `cst816d`，启用 `async` 特性）。它拥有寄存器访问、报文解码、接触边沿状态机与原始坐标到面板坐标的映射，不拥有界面逻辑，也**不做器件初始化**。

初始化由固件在探测成功后写四个模式寄存器，取值与厂商库 `max22-/cst816d` 的 `begin()` 一致：`0xFE=0x01`（禁止自动睡眠）、`0xFA=0x41`（点触模式）、`0xED=0x01`（中断低脉冲宽度 1ms）、`0xEE=0x01`（正常扫描周期）。芯片复位值是 `0xFA=0x70`、`0xEE=0x00`，不能直接沿用；`0xFA=0x70` 是 ESPHome 面向 CST816S 的取值，不适用于本型号。

| 项 | 值 |
|---|---|
| 7 位地址 | `cst816d::ADDRESS` = `0x15`；`Config::new()` 即该值，`with_address` 可改 |
| SCL 范围 | `MIN_I2C_HZ` 10kHz 至 `MAX_I2C_HZ` 400kHz（手册 §7.6 b) I2C Speed） |
| 报文 | `read_touch()` 读 `0x01..=0x06` 六字节：手势、手指数、X/Y 高低字节 |
| 探测 | `probe()` 读手指数寄存器；NACK 表示器件不存在、仍在复位或总线卡死 |
| 读取时机 | 独立 `touch_irq_task` 等在 `GPIO17` 下降沿，经 `Signal` 交给 `touch_task` 后才 `read_touch().await`；`TouchState::poll(true)` 保证同一窗口只读一次 |
| 抬手判定 | 报文 `finger_count == 0` 即抬手；`report()` 只给出 false→true 的接触边沿 |
| 坐标映射 | `logic::map_touch(raw_x, raw_y, orientation, ui_w, ui_h) -> Option<(u16, u16)>`，按 `Orientation` 的 `Portrait`/`Landscape`/`LandscapeSwapped`/`PortraitSwapped` 变换 |

事件必须由独立任务持续监听而不是在触摸任务里边读边等：中断低脉冲只有 1ms（`0xED=0x01`），1ms 节奏的轮询只能抓到约一半事件，表现就是「要按几次才灵」。`wait_for_*` 的完成条件由 GPIO 中断处理程序写入原子位；独立监听任务发出边沿信号后立刻回到下一次等待，读取报文与换色由触摸任务处理，读取窗口不再关闭监听。读取失败按 1ms 间隔重试最多 3 次。

整屏换色（`display.fill`，约 55ms）不在触摸任务里做：填充期间独立 IRQ 监听仍然开着，抬手边沿不会因为慢动作丢失；任务只登记要换的颜色，由 `display_task` 执行填充。只按 IRQ 电平判“有触摸”会在该线卡低时产生幽灵按键，`TouchState` 用接触边沿规避。

### 3.3 约束

- `TP_RESET` 上电约 60µs 低电平毛刺，初始化在其后。
- `touch_task` 跑在 `esp-rtos` + `embassy-executor` 上：`wait_for_falling_edge()` 挂起独立 `touch_irq_task`，边沿经 `Signal` 交给 `touch_task`，事件到达后再异步读；`display_task`、`audio_task` 等各自独立调度。
- 方向映射由 `logic::map_touch` 按面板 `Orientation` 完成；当前固件使用 `firmware/src/touch.rs` 的 `ORIENTATION` 常量（`Orientation::Landscape`），实物标定若不同则修改该常量并记录到 EEPROM。
- 排阻为下拉，复位期间 `TP_RESET` 保持低。
- `map_touch` 返回 `None` 表示该点不落在任何一个允许的坐标次序内，覆盖噪声、越界坐标与总线上遗留的抬手报文；调用方按无效输入丢弃，不要自行夹取。
- 控制器不在場时，上电探针的地址 NACK 即判缺失，本次启动不再访问 `I2C2`，也不把缺失当成“一直没有触摸”；模组要接上必须重新上电。当前样机在模组未插时实测 `I2C2_SDA` 空闲为低、`I2C2_SCL` 为高，所以判定缺失只能用地址 NACK，不能靠总线电平或 `CTP_IRQ` 电平。
- 两条 I²C 总线都配了按字节的软件超时（1ms/字节）。器件缺失时 NACK 立刻返回，但 FFC 半插或总线被外部拉死时，ESP32-S3 的硬件总线超时默认关闭，没有这一层访问会一直自旋。

crate 不拥有任何引脚，也不含复位时序。`0.1.2` 已删除按 `TCA6408A` 扩展器写的 `panel` 模块（`0.1.0`/`0.1.1` 因此被 yank），本板的 `TP_RESET`=`GPIO16`、`RES`=`GPIO14`、`CS`=`GPIO15` 都是 `ESP32-S3` 直连 GPIO，时序由固件按 §四 负责。

---

## 四、初始化顺序

1. 背光保持关断（`GPIO13` 输出高）。
2. 等过 `CS`/`RES`/`TP_RESET` 的上电毛刺窗口。
3. 释放 `RES`，初始化 `GC9307`。
4. `TP_RESET` 上电复位一次后固定高电平：低电平 30ms（手册 `Trst` 只要求 ≥0.1ms），释放后等 `Tron` 100ms（取 150ms），此后**运行期不再拉低、不做周期复位**。然后初始化 `I2C2` 探测 `CST816D` 地址 `0x15`；单次 NACK 不等于器件不在，按 100ms 间隔最多重试 4 次。该线接在芯片 `RST` 上已实测：拉低时芯片掉出总线（NACK），释放后恢复应答（ID `0xb6`）。上电这一次复位是必要的——手册 §7.2 进入 Sleep Mode 后只有复位脚能把芯片切回 Dynamic Mode。
5. 屏初始化成功即拉低 `GPIO13` 点亮背光。背光只跟着屏走：触摸是另一条独立链路，它缺失不能把屏一起留在黑屏里。

第 5 步放在最后，避免白屏或花屏被用户看到。找屏阶段整屏填白，屏是否点亮与数据是否到达因此一眼可分；产品化时再改回黑底。

固件能观测到的只到封装内部：焊盘的输入缓冲可以回读，封装之外那条网络它看不到。所以「引脚到底有没有被拉低」不能由固件自证，只能由电气关系判定，见 §五。

背光只由 `display_ready` 门控：屏初始化成功才拉低 `GPIO13` 并保持常亮，初始化失败保持关断。

---

## 五、未确认项

| 项 | 状态 |
|---|---|
| 屏模组的分辨率与像素格式 | 以 `gc9307-async` 与模组规格为准，实现时读取，不在此硬编码 |
| `CST816D` 的面板 `Orientation` 取值与镜像 | 已定：当前固件使用 `touch.rs` 的 `ORIENTATION` 常量 `Orientation::Landscape`；若实物标定不同则修改常量并写入 EEPROM |
| `I2C2` 实际速率 | 已定：`main` 的 `i2c_config()` 固定 100kHz |
| 模组缺失时的运行时表现 | 已定：上电探针 NACK 即判缺失，固件不访问 `I2C2`；不做热插拔重探。模式寄存器写入失败时不启用触摸任务 |
| 无源上下拉的通断 | 2026-12-16 用自检固件（`docs/solutions/bring-up/gpio-net-selfcheck.md`）逐条实测。两颗 4.7kΩ 排阻 8/8 通，`FAN_EN`/`FAN_TACH`/`BLK` 那只 10kΩ 排阻 3/3 通；`USB2_PG`、`CS`、`RES`、`TP_RESET` 那只 3/4，其中 `USB2_PG` 被 `HUSB305` 的 `STAT` 开漏按低，不算无源故障。`BTN_UP`/`BTN_LEFT`/`BTN_RIGHT`/`BTN_DOWN` 那只 0/4，整颗未通。此版五向开关不贴，该排阻不影响现有功能 |
| 触摸 ACK | 2026-12-17 实测：`0x15` 应答，芯片 ID `0xb6`，FW 版本 `0xA9=0x01`，主固件第 1 次探测即通过（`touch: CST816D answered on attempt 1`，`panel: display=true touch=true eeprom=true`）。`TP_RESET`=`GPIO16` 已用「拉低掉总线、释放恢复」验证；`CTP_IRQ`=`GPIO17` 拉低无此效果。两线间 9–10kΩ 是两条 4.7kΩ 上拉串联，不是短路。`RST` 低有效，工作期间必须**推挽保持高** |
| 触摸报点 | 2026-12-17 实测：连续 46 次按下得到 46 次上报，颜色严格按 `PALETTE` 顺序循环，无重复触发、无漏检，`touch: read error` 为 0。此前「芯片不报点」的结论作废：两个真实缺陷都在固件——① 用 `CTP_IRQ` 电平轮询而非中断锁存，1ms 脉冲被 1ms 轮询漏掉约一半；② 按下/抬起用实时手指数叠加释放超时判定，长按时会重复触发。改成下降沿中断 + `TouchState` 接触边沿后消失 |
| 背光不亮（已排除第 18 脚） | 2026-12-15 实测：把 `GPIO13` 放开成输入并给内部下拉，读回**高**。网络上的 10kΩ 上拉把焊盘抬到约 2.7V，高于 `VIH` 的 `0.75 × VDD` ≈ 2.48V，说明第 18 脚确实焊在 `BLK` 网络上，焊点与输出级都正常，背光随 5 秒低/1 秒高的循环亮灭。此前“第 18 脚脱网”的判读来自另一块未接外设的同型板，不适用于本板 |
| `BLK` 与引脚的对应 | 三处一致：网表 `BLK` 网络只挂 MCU 第 18 脚（名 `GPIO13`）、`BSS84AKW` 栅极与排阻一端；数据手册引脚表第 18 行是 `GPIO13`；旧项目 `mains-aegis` 的分配表同样写 `GPIO13`=`BLK`。QFN-56 第 13 脚是 `GPIO8`（`I2C2_SDA`，空闲低），第 14 脚是 `GPIO9`（`I2C2_SCL`，4.7kΩ 上拉，恒高） |
