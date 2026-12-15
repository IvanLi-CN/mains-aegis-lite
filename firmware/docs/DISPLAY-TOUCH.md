# 屏模组：显示与触摸驱动

屏模组含两颗芯片，驱动来源与版本在此指定。型号与引脚见 `DEVICE-FACTS.md`；数据手册见 `../../docs/datasheets/`。

---

## 一、芯片与驱动

| 芯片 | 角色 | 驱动来源 | 版本 |
|---|---|---|---|
| `GC9307` | 显示控制器 | crate `gc9307-async`，`default-features = false` | `0.1.1`（`checksum d24356d377f936fa70378f3d0c98a0e700633f13a5be8fc1e204aa80ac40c76b`） |
| `CST816D` | 电容触摸 | crate `cst816d`，默认同步构建；`async`、`defmt` 为可选特性 | `0.1.2`（`checksum e550967104d00530b4ff11b3bb7b315a111843fcbfff184d3bc19e396672d732`，`MIT OR Apache-2.0`，MSRV 1.85；`0.1.0`/`0.1.1` 已 yank） |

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
- SPI 速率：上位项目提供 20MHz 与 40MHz 两档特性开关（`display-spi-20mhz`、`display-spi-40mhz`），默认不开启高速档。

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

触摸用已发布的 `cst816d` crate（仓库 `IvanLi-CN/cst816d-rs`，crates.io `cst816d`）。它只拥有寄存器访问、报文解码、IRQ 门控轮询状态机与原始坐标到面板坐标的映射，不拥有界面逻辑。

| 项 | 值 |
|---|---|
| 7 位地址 | `cst816d::ADDRESS` = `0x15`；`Config::new()` 即该值，`with_address` 可改 |
| SCL 范围 | `MIN_I2C_HZ` 10kHz 至 `MAX_I2C_HZ` 400kHz（手册 §7.6b） |
| 报文 | `read_touch()` 读 `0x01..=0x06` 六字节：手势、手指数、X/Y 高低字节 |
| 探测 | `probe()` 读手指数寄存器；NACK 表示器件不存在、仍在复位或总线卡死 |
| 中断门控 | `TouchState::poll(irq_active)` 取 `CTP_IRQ` 低电平；同一有效窗口只返回一次 `Poll::Read` |
| 抬手判定 | 报文 `finger_count == 0` 即抬手；`report()` 只给出 false→true 的接触边沿 |
| 坐标映射 | `logic::map_touch(raw_x, raw_y, orientation, ui_w, ui_h) -> Option<(u16, u16)>`，按 `Orientation` 的 `Portrait`/`Landscape`/`LandscapeSwapped`/`PortraitSwapped` 变换 |

IRQ 保持低电平期间重复轮询会被状态机吞掉，避免对总线反复读取。只按 IRQ 电平判“有触摸”会在该线卡低时产生幽灵按键，`TouchState` 用接触边沿规避。

### 3.3 约束

- `TP_RESET` 上电约 60µs 低电平毛刺，初始化在其后。
- 方向映射由 `logic::map_touch` 按面板 `Orientation` 完成；具体用哪个方向须实物标定。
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
4. 初始化 `I2C2`，探测 `CST816D` 地址 `0x15`。
5. 屏初始化成功即拉低 `GPIO13` 点亮背光。背光只跟着屏走：触摸是另一条独立链路，它缺失不能把屏一起留在黑屏里。

第 5 步放在最后，避免白屏或花屏被用户看到。找屏阶段整屏填白，屏是否点亮与数据是否到达因此一眼可分；产品化时再改回黑底。

---

## 五、未确认项

| 项 | 状态 |
|---|---|
| 屏模组的分辨率与像素格式 | 以 `gc9307-async` 与模组规格为准，实现时读取，不在此硬编码 |
| `CST816D` 的面板 `Orientation` 取值与镜像 | 需在实物上标定，结果记入 EEPROM 或固件常量 |
| `I2C2` 实际速率 | 器件允许 10k–400kHz；取 100kHz 还是 400kHz 随屏与走线实测决定 |
| 模组缺失时的运行时表现 | 已定：上电探针 NACK 即判缺失，主循环不访问 `I2C2`；不做热插拔重探 |
| `I2C2_SDA` 的上拉 | 2026-12-15 实测为空闲低电平，模组插与不插都一样；改用芯片内部 45kΩ 上拉能把它拉高，说明没有对地短。该线只有 MCU、16P 第 11 触点与那颗 8 脚 4.7kΩ 排阻的第 4–5 脚一只，因此是这只电阻没导通或这段走线未连。触摸因此无 ACK，需补焊后再验 |
