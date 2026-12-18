# 前面板器件事实与缺口

本文件只记录**前面板固件实现所依赖的器件事实**：型号、地址、格式、出处，以及缺口。硬件连接见 `../../hardware/netlist/DESIGN-panel.md`。

每条事实都必须能追溯到以下出处之一：**导入网表**、**`docs/datasheets/` 内的数据手册**、**固件源码**，或**器件厂商的官方技术手册/官方答复（附 URL）**。没有出处的条目一律列进缺口，不作为实现依据。

全文以**器件型号**与**网络名**作标识。

---

## 一、已确认事实

### 1.1 主控

| 项 | 值 | 出处 |
|---|---|---|
| 型号 | `ESP32-S3FH4R2` | `hardware/netlist/panel.enet` |
| 封装内存储 | 4MB Quad SPI flash + 2MB Quad SPI PSRAM | `docs/datasheets/esp32-s3-fh4r2/` |
| 方案 | 按缺省方案：不单独设计分区表，不烧额外 eFuse | 决策 |
| 32kHz 晶振 | 无；`XTAL_32K_P`/`XTAL_32K_N` 改作 `CS`/`TP_RESET` | `DESIGN-panel.md` §1.4 |
| VDD_SPI | 接 `3V3` | `DESIGN-panel.md` §1.1 |

### 1.2 屏

| 项 | 值 | 出处 |
|---|---|---|
| 驱动 IC | `GC9307` | `docs/datasheets/GC9307/`；模组选型沿用旧项目（规格书未入库，见 §三） |
| 接口 | SPI | `DESIGN-panel.md` §七 |
| 引脚 | `DC`=`GPIO10`、`MOSI`=`GPIO11`、`SCLK`=`GPIO12`、`CS`=`GPIO15`、`RES`=`GPIO14` | `DESIGN-panel.md` §1.7 |
| 背光 | `GPIO13` 低电平点亮 | `DESIGN-panel.md` §七 |
| 驱动 | `gc9307-async` 0.1.1 | `DISPLAY-TOUCH.md` §一 |

### 1.3 触摸

| 项 | 值 | 出处 |
|---|---|---|
| 型号 | `CST816D` | `docs/datasheets/CST816D/`；模组选型沿用旧项目（规格书未入库，见 §三） |
| 接口 | I²C2 | `DESIGN-panel.md` §七 |
| 7 位地址 | `0x15` | `docs/datasheets/CST816D/CST816D.md`（地址表） |
| 中断 | `CTP_IRQ`=`GPIO17`，4.7kΩ 上拉 | `DESIGN-panel.md` §七 |
| 复位 | `TP_RESET`=`GPIO16`，10kΩ 下拉 | `DESIGN-panel.md` §七 |
| 驱动 | crate `cst816d` `0.1.2`（仓库 `IvanLi-CN/cst816d-rs`，`MIT OR Apache-2.0`；`0.1.0`/`0.1.1` 已 yank，无 `panel` 模块） | `DISPLAY-TOUCH.md` §一；crates.io 元数据 |
| 读取协议 | 起始寄存器 `0x01`，读 6 字节；`probe()` 判在場 | `DISPLAY-TOUCH.md` §3.2 |

### 1.4 EEPROM

| 项 | 值 | 出处 |
|---|---|---|
| 型号 | `M24C64-FMC6TG` | `hardware/netlist/panel.enet` |
| 接口 | I²C1 | `DESIGN-panel.md` §十 |
| 7 位地址 | `0x50`（`E2`/`E1`/`E0` 接地 → `1010 000`） | `docs/datasheets/M24C64/M24C64-FMC6TG.md` §2.3 与 Table 5 |
| 容量 | 64kbit（8KB） | 同上，Features 页 |
| 页大小 | 32 字节 | 同上，Features 页 |
| 写周期 | 字节写与页写均在 5ms 内 | 同上，Features 页 |
| 写保护 | `WC` 接地，随时可写 | `DESIGN-panel.md` §十 |
| 引脚 | `SDA` = `GPIO48`（第 36 脚）、`SCL` = `GPIO47`（第 37 脚） | 数据手册引脚表；实机 `0x50` 仅在 `GPIO48` 作 `SDA` 时应答 |
| 上电应答 | 2026-12-15：`0x50` 应答，读出 `ff ff`（空片） | 实机 |

### 1.5 音频

| 项 | 值 | 出处 |
|---|---|---|
| 变体 | 只做变体甲（`MAX98357A` + 扬声器） | `AUDIO-VARIANT.md` |
| I²S 格式 | TDM Philips | `AUDIO-VARIANT.md` |
| 采样率 | 8000Hz | 自检提示音只需 1kHz 基频，见 §三 |
| 引脚 | `BCLK`=`GPIO4`、`LRCLK`=`GPIO5`、`DOUT`=`GPIO6`、`SD_MODE`=`GPIO7` | `DESIGN-panel.md` §1.7 |
| 增益 | `GAIN_SLOT` 接 `GND`，12dB | `DESIGN-panel.md` §5.1 |

### 1.6 风扇

| 项 | 值 | 出处 |
|---|---|---|
| 负载开关 | `SY6280AAC`，`EN`=`GPIO36`，10kΩ 上拉，上电即开 | `DESIGN-panel.md` §8.1 |
| 测速 | `FAN_TACH`=`GPIO35`，10kΩ 上拉 `3V3` | `DESIGN-panel.md` §8.3 |
| 控制策略 | 充放电使能；余下任一路 > 40°C 使能 | `PANEL-STANDALONE.md` §4.1 |

### 1.7 按键

| 项 | 值 | 出处 |
|---|---|---|
| 复位 | `CHIP_EN` 经 `TS-KG89U-AT25F` 到 `GND` | `DESIGN-panel.md` §六 |
| 启动 | `BOOT0` 经 `TS-KG89U-AT25F` 到 `GND`；按住上电进下载模式由 ROM 处理 | `DESIGN-panel.md` §六 |
| 五向开关 | 不贴：与扬声器二选一，本版选扬声器。`GPIO37`–`GPIO40`（封装第 42–45 脚，其中 `GPIO39`/`GPIO40` 为 `MTCK`/`MTDO`）属未使用引脚，保持复位缺省状态 | `DESIGN-panel.md` §六、`PANEL-STANDALONE.md` §七 |

### 1.8 电池保护板计量

| 项 | 值 | 出处 |
|---|---|---|
| 型号 | `BQ40Z50RSMR-R2` | `hardware/netlist/bms.enet` |
| 7 位从地址 | `0x0B`（手册 `Device SMBus Address` 默认 `0x16` 是含读写位的 8 位写法：`0x16` 写、`0x17` 读） | TI E2E 官方答复引用 TRM：<https://e2e.ti.com/support/power-management-group/power-management/f/power-management-forum/945296/bq40z50-smbus-address>；8 位/7 位换算见 <https://e2e.ti.com/support/power-management-group/power-management/f/power-management-forum/337963/i2c-smbus-commands-for-bq40z50/1254269> |
| 探测方式 | 从地址 ACK 判在場；地址 NACK 判“不在”；其余 I²C 错误只计总线故障，不改写状态 | `firmware/src/presence.rs` |

---

## 二、资料库

数据手册在 `docs/datasheets/`，每条含 PDF、提取 Markdown 与 `lock.json`（来源 URL、SHA256、生成器）：

| 器件 | 状态 | 来源 |
|---|---|---|
| `GC9307` | 已入库 | GalaxyCore，经 `datasheet4u` 镜像 |
| `CST816D` | 已入库 | Hynitron，经 Waveshare 分发 |
| `ESP32-S3` | 已入库（PDF + Markdown + 图片），Datasheet v2.2 | Espressif 官方 |
| `M24C64` | 已入库（PDF + 文本提取） | STMicroelectronics 官方 |

---

## 三、缺口

| 缺口 | 影响 | 处理 |
|---|---|---|
| 屏模组规格书（模组型号、驱动 IC、分辨率、背光参数） | 仓库内无厂商模组规格可溯源；当前沿用旧项目同款模组 | 待补入库；已确认的寄存器事实以 `docs/datasheets/GC9307/`、`docs/datasheets/CST816D/` 为准 |
| EEPROM 键集与格式 | 无法持久化“当前输出模式”等配置 | 未定；本阶段固件只读，写入随“整机配置”功能一并定义 |
| 8kHz 采样率 | 提示音只需 1kHz 基频，8kHz 采样足够，一段 1 秒的缓冲是 32KB；这是自检音的参数，不是产品音频指标 | 已定：`firmware/src/audio.rs` |
| 面板侧温度来源 | 本板无独立温度传感器，只有 `ESP32-S3` 片内传感器 | 已实现：`firmware/src/thermal.rs`；量的是结温，仅作风扇粗略判据 |
| 屏分辨率与像素格式 | 影响帧缓冲尺寸 | 由 `gc9307-async` 与模组规格读取 |
| `CST816D` 坐标方向 | 影响触摸命中 | 当前固件固定 `Orientation::Landscape`（`touch.rs` 的 `ORIENTATION`）；若实物标定不同再改常量并写入 EEPROM |

---

## 四、固件实现的确定性边界

| 层 | 是否可稳定实现 | 依据 |
|---|---|---|
| GPIO 分配与初始化顺序 | 是 | `DESIGN-panel.md` §1.7、本文件 |
| 屏点亮与静态画面 | 是 | 本文件 §1.2、`DISPLAY-TOUCH.md` |
| 触摸读取 | 是 | 本文件 §1.3、`DISPLAY-TOUCH.md` |
| EEPROM 读取 | 是;写入待键集定义 | 本文件 §1.4、§三 |
| 音频播放与空闲关断 | 是 | `AUDIO-VARIANT.md` |
| 风扇开关与测速 | 是 | 本文件 §1.6 |
| 结温 | 是(仅片内传感器) | `thermal.rs`、§三 |
| 按键扫描 | 否 | 五向开关不贴、无实物可测，不实现也不留接口，见本文件 §1.7 |
| 电源与电池读数 | 否 | 依赖其他板，见 `PANEL-STANDALONE.md` §三 |
