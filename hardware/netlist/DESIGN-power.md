# 电源板设计信息

`BQ25730RSNR` 充电管理 + `INA226AIDGSR` 输出监测。板内事务、芯片寄存器初始化写在本文件；跨板信号见 `DESIGN.md`。审查见 `REVIEW.md`。
全文以**器件型号**与**网络名**作标识。

---

## 一、上电架构

两个 DC 输入座经 OR-ing 汇入 `VBUS`，再由 `BQ25730RSNR` 升降压到 `VSYS`。

```
DC2 (VIN) ──[SMBJ22A]──┬──[MX5050L + Q7‖Q8 背靠背]──> VBUS ──[R1 采样]──[Q1/Q4 半桥]──[L1]──[Q2/Q5 半桥]──> VSYS
                        │                                                                                    │
                        └──[R13/R18 分压]── CMPIN                                              [Q3 BATFET]── PACK+
DC3 (VBUS) ──[SMBJ22A]──┴── 直接进 VBUS                                                    [R2 采样]── PACK+
DC1 (VOUT) ──[SMBJ22A]── 挂在 R19 之后 ──> VOUT = VSYS 经 5mΩ 采样
```

| 输入座 | 网络 | 路径 |
|---|---|---|
| `DC112-2.0-T`（第一枚） | `VIN` | 经 `MX5050L` 与 `NCEP3065QU` 对管到 `VBUS` |
| `DC112-2.0-T`（第二枚） | `VBUS` | 直连 `BQ25730RSNR` 的 `VBUS` |
| `DC112-2.0-T`（第三枚） | `VOUT` | 经 5mΩ 采样电阻自 `VSYS` 引出，输出座 |

`MX5050L`：`IN`=`VIN`、`OUT`=`VBUS`、`VS` 经 `100Ω` 自 `VIN` 取电并由 `100nF` 滤波、`GATE`=`$1N207` 驱动 `NCEP3065QU` 对管、`OFF` 悬空（引脚表明确允许）。

---

## 二、`BQ25730RSNR` 外围

### 2.1 采样电阻

| 用途 | 当前器件 | 位置 | 手册要求 |
|---|---|---|---|
| 输入采样 | 5mΩ（`HoLLR1206-1W-5mR-1%`） | `VBUS` ↔ `$1N16` | `RSNS_RAC` 须与实际一致（§8.3.5） |
| 充电采样 | 5mΩ（`HoLLR1206-1W-5mR-1%`） | `$1N30` ↔ `PACK+` | `RSNS_RSR` 须与实际一致（§8.3.5） |
| 输出监测 | 5mΩ（`HoLLR1206-1W-5mR-1%`） | `VOUT` ↔ `VSYS` | 供 `INA226AIDGSR`，不经 `BQ25730RSNR` |

> 输入采样电阻为 5mΩ（网表 `power.enet`）。`RSNS_RAC` 保持复位值 `1b` 即与硬件一致。

### 2.2 输入电流采样网络

`VBUS` 经 `4.99Ω` 到 `ACP`（第 3 脚）；`$1N16` 经 `4.99Ω` 到 `ACN`（第 2 脚）。

- 两只 `4.99Ω` 之间跨 `10nF` 作 `CDIFF`。
- `ACP` 侧 `33nF` 到 `GND`。
- `ACN` 侧 `33nF` 到 `GND`，另有 `10nF` 与 `1nF` 到 `GND`。

`BQ25730` §9.2.2.4 明确 `Capacitance after RAC is limited to 10 nF + 1 nF`，`ACN` 侧的 `10nF + 1nF` 就是这一对。

### 2.3 充电电流采样网络

`$1N30` 经 `10Ω` 到 `SRP`（第 20 脚）；`PACK+` 经 `10Ω` 到 `SRN`（第 19 脚）；`100nF` 跨在两只 `10Ω` 的电阻侧（`$1N30`–`PACK+`），即 `Table 6-1` 的 `0.1-μF filter cap cross battery charging sensing resistor`。

`SRP`–`SRN` 在 5mΩ 上的定额感压：6.3A 时 31.5mV。

### 2.4 `VBUS` 储能

| 器件 | 数量 | 说明 |
|---|---|---|
| `PB25V820M8X15` | 2 | 820µF 电解，提供阻尼 |
| `CGA0805X5R226M350MT` | 3 | 22µF 陶瓷 |
| `GRM155R61H105KE05D` | 1 | 1µF |

合计约 1.71mF。§9.2.2.1 推荐 2.2mF 高 ESR 电解。

### 2.5 `VSYS` 与 `PACK+` 储能

- `VSYS`：`CGA0805X5R226M350MT` 22µF 三只。
- `PACK+`：`CGA0805X5R226M350MT` 22µF 一只、`1µF` 一只。

### 2.6 引脚设置

| 引脚 | 网络 | 器件 | 设定 |
|---|---|---|---|
| `CELL_BATPRESZ`（第 18 脚） | `CELL_BATPRESZ` | `100k` 到 `CHRG_VDDA`、`300k` 到 `GND` | 4.5V = `VDDA` 的 75% → **4S**（`Table 8-2`） |
| `ILIM_HIZ`（第 6 脚） | `$1N66` | `300k` 到 `CHRG_VDDA`、`180k` 到 `GND` | 2.250V → 见 §2.8 |
| `IADPT`（第 8 脚） | `IADPT` | `187k` 到 `GND` | **4.7µH / 400kHz**（`Table 8-4`） |
| `CMPIN`（第 14 脚） | `CMPIN` | `130k` 到 `VIN`、`15k` 到 `GND` | `CMP_REF=1b`，11.6V 触发，见 §2.9 |
| `CMPOUT`（第 15 脚） | `CMPOUT` | 经 `0Ω` 到 `VAP`；`10k` 上拉 `CHRG_VDDA` | 配置选择器，见 §2.9 |
| `OTG/VAP/FRS`（第 5 脚） | `VAP` | `NX7002BKWX` 漏极，栅来自面板 `VAP_CTL` | 配置选择器，见 §2.9 |
| `PSYS`（第 10 脚） | — | 空置 | `PSYS_CONFIG` 复位值 `11b` 已关闭该缓冲 |
| `IBAT`（第 9 脚） | `IBAT` | `100pF` 到 `GND`，无对地电阻 | `IBAT_GAIN` 复位 `1b`（16×） |

### 2.7 补偿网络

`COMP1`：`40.2k` 串 `4.7nF` 到 `GND`，`33pF` 到 `GND`。
`COMP2`：`15k` 串 `680pF` 到 `GND`，`15pF` 到 `GND`。

与 `Table 8-5` 的 **400kHz / 4.7µH** 行逐项一致（`40.2kΩ` / `4.7nF` / `33pF` / `15kΩ` / `680pF` / `15pF`）。`PWM_FREQ` 复位值 `1b` 即 400kHz，与该网络匹配。

### 2.8 输入限流：`ILIM_HIZ` 与 `IIN_HOST` 的关系

`EN_EXTILIM` 复位值 `1b`，芯片取 `IIN_HOST` 与 `ILIM_HIZ` 中**较低**者为实际限流（§8.3.6）。

`ILIM_HIZ` 由 `VDDA`（`REGN`，5.7/6.0/6.3V，§7.5）经 `300k`/`180k` 分压：
`V = 6.0 × 180/(300+180) = 2.250V`，按 `V = 1 + 40 × I × RAC`（§8.3.6）换算：

| `RAC` | 由 `ILIM_HIZ` 得出的限流 | 对应状态 |
|---|---|---|
| 5mΩ | **6.25A** | 当前硬件 |
| 10mΩ | 3.13A | 已弃用（旧版 10-26 网表） |

`VDDA` 的 ±5% 容差直接放大为限流点的约 ±9%：`V` 在 6.3V 时得 6.81A、5.7V 时得 5.69A（均按 5mΩ）。

**该分压器是按 5mΩ 设计的**：只有 5mΩ 才能得到接近 6.3A 的限流。旧版 10mΩ 会被 `ILIM_HIZ` 压到 3.13A，达不到额定；且 `Table 8-1` 与 §8.6.23 显示 10mΩ 时 `IIN_HOST` 上限本身就被钳在 6.35A。两项共同构成改成 5mΩ 的理由。

### 2.9 比较器：`DC2` 适配器欠压

`CMPIN` 分压取自 `VIN`，即第一个输入座 `DC2` 经 `SMBJ22A` 后的节点。**检测对象是 `DC2` 适配器自身电压，不是 `VSYS`、也不是 `VBUS`**：`DC3` 直连 `VBUS`、不经过这里，电池供电时 `VIN` 亦无电，两者都不是本比较器的目标。

分压比 $15/(130+15) = 0.10345$。

阈值由 `CMP_REF`（REG0x30 第 7 位）选择：

| `CMP_REF` | 内部参考 | 触发 `VIN` | 用途 |
|---|---|---|---|
| `0b`（**复位值**） | 2.3V | 22.23V | 超压预警，非本设计意图 |
| `1b` | 1.2V | **11.60V** | 适配器欠压，本设计采用 |

**`CMP_REF = 1b` 必须由固件显式写入**，见 §5.1。不写则停留在 22.23V，20V 级适配器正常工作时永不触发。

#### 极性由 `R11` 配置决定

`CMP_POL`（REG0x30 第 6 位）复位 `0b`，含义是「`CMPIN` 高于阈值时 `CMPOUT` 拉低」。两种配置对它的要求相反，不能统一：

| 状态 | `CMPIN` | `CMP_POL=0b`（配置甲） | `CMP_POL=1b`（配置乙） |
|---|---|---|---|
| `DC2` 正常 20V | 2.07V | `CMPOUT` LOW → 第 5 脚低，不请求 | `CMPOUT` HIGH → 不触发 |
| `DC2` 欠压 11V | 1.14V | `CMPOUT` HIGH → 第 5 脚高，请求 | `CMPOUT` LOW → **告警** |
| `DC2` 拔出 | 0V | `CMPOUT` HIGH → 第 5 脚高，请求 | `CMPOUT` LOW → 告警持续 |

配置甲用复位值，配置乙写 `1b`。两者都要求 `CMP_REF = 1b`。若配置甲误写 `1b`，第 5 脚变成「适配器在场才高」，反向供电永不启动；若配置乙误留 `0b`，告警在正常电压下常态有效、欠压反而不报。

`CMP_DEG` 只作用于 `CMPOUT` 的下降沿。配置乙下该沿即进入欠压，复位 `00b`（5µs）过短，建议 `01b`（2ms）。配置甲下该沿是插入适配器，与请求无关，保持复位值即可。

#### 精度

- `VINDEP_CMP` 为 1.17/1.2/1.23V（±2.5%），叠加两只 1% 电阻，判决点落在 **11.11–12.11V**。
- `VINDEP_CMP_HYS` 手册给 100mV（条件 `CMPIN` falling），折合 `VIN` 约 0.97V。该内部回差仅适用于 `CMP_POL = 0b`；引脚说明明确写 `CMP_POL = 1b` 时需在 `CMPIN`–`CMPOUT` 间外接电阻设定回差。现有网表没有这只电阻，配置乙因此无回差，若采用配置乙必须补加。

#### 与 `MX5050L` 的关系

`MX5050L` 没有输入欠压关断：`VIN` 工作范围 1–40V，它只在 `VIN − VOUT` 反向超过 `VSD(REV)`（−10mV 典型）时拉低 `GATE`，正向由 `VSD(REG)` 20mV 调节。适配器跌到 11.6V 时 `MX5050L` 仍处于导通态，比较器是这一工况下唯一的告警源。

#### `CMPOUT` 与第 5 脚：`R11` 是功能选择跳线

`CMPOUT`（第 15 脚，开漏）经 `R11`（0Ω）接网络 `VAP`，该网络就是芯片第 5 脚 `OTG/VAP/FRS`。`R10`（10kΩ 到 `CHRG_VDDA`）是 `CMPOUT` 的上拉；`R11` 装上时第 5 脚借用它。`Q6`（`NX7002BKWX`）漏极接同一节点、源极接 `GND`、栅极经 16P 第 5 触点接面板 `GPIO2`。

> 网络名叫 `VAP`，但按 §2.9a 的结论，`OTG_VAP_MODE = 1b`（复位值）时这个脚控的是 `OTG`/`FRS`，与 `VAP` 无关。下文保留 `VAP` 作为网络名，功能一律按第 5 脚表述。

`R11` 选择第 5 脚由谁控制，两种配置互斥：

| | 配置甲（比较器驱动） | 配置乙（MCU 驱动） |
|---|---|---|
| `R11` | 装 | 不装 |
| `Q6` | 不装 | 装 |
| `VAP` 上拉 | `R10` 10kΩ → `CHRG_VDDA`，经 `R11` | 另加 10kΩ → `3V3` |
| 请求条件 | `DC2` 消失、`CMPOUT` 释放 | `GPIO2` 低、`Q6` 截止 |
| `CMP_POL` | **`0b`**（复位值） | **`1b`** |
| `PP_COMP` | **`0b`**（复位值） | **`1b`** |
| `EN_CMP_LATCH` | `0b` | 按需 |
| 回差 | 内部 100mV | 需外接 `CMPIN`–`CMPOUT` 电阻 |

配置甲的极性是关键：`CMP_POL = 0b` 时 `CMPIN` 高于阈值 → `CMPOUT` 低 → 第 5 脚低。「`DC2` 在场就不请求」正好对应这一极性。若改成 `1b`，第 5 脚会变成「适配器在场为高、拔出即低」，而普通 `OTG` 只在 `VBUS < 3.2V` 时启动，结果反向供电永不启动。

配置甲下 `PP_COMP` 必须保持 `0b`。`PROCHOT` 固定由 `CMPOUT` 的 `HIGH → LOW` 沿触发，而 `CMP_POL = 0b` 时该沿就是上电或插入适配器，置 `1b` 会让每次插适配器都发一次误告警。

配置甲下引脚由 `CMPOUT` 驱动，不是寄存器控制。引脚说明的 FRS 触发条件正是「**在正向运行中**将该脚拉高」，而 `DC2` 拔出时 `VBUS` 仍被 1707µF 维持、充电器仍处于正向运行，所以这个上升沿刚好落在 `FRS` 的合法窗口内。这是配置甲对 `FRS` 有利的一面。

代价是配置甲**无法区分 `DC3` 是否还在供电**：同一个上升沿在「`DC3` 空」和「`DC3` 插着适配器」两种工况下都会发生。后者就是 §2.9a 表格第 4 行的倒灌风险。

两种配置的装配与寄存器必须成套锁定。

`EN_PROCHOT_LPWR`（REG0x31 第 6 位）**保持复位值 `0b`**。该位用于电池单独供电时的低功耗 `PROCHOT`，阈值固定 1.2V 且监测对象是系统电压；本设计监测 `VIN`，电池供电时 `VIN = 0`、`CMPIN` 恒低于阈值，若置 `1b` 会使 `PROCHOT` 常态拉低。

#### 告警的传递形式

`PROCHOT` 不是电平告警。触发后只输出一个最小宽度由 `PROCHOT_WIDTH` 决定的低脉冲，事件仍在则持续延长（§8.3.20）。适配器欠压被 `MX5050L` 或下游电源吸收后 `CMPIN` 会回升，脉冲随之结束。所以前面板必须能捕获短脉冲：

- `PROCHOT_WIDTH`（REG0x22 第 5:4 位）复位 `11b` = 10ms，已是最长档，无需改。
- `PROCHOT` 经 `INT` 到 `GPIO33`。面板已在 `RN6` 上拉到 `3V3`，可作边沿触发中断。10ms 脉冲对 GPIO 中断足够。
- 若需要固件事后判定，`EN_CMP_LATCH`（REG0x00 第 7 位）置 `1b` 可把 `CMPOUT` 锁在低态，引脚保持低直到主机翻转该位。该位复位 `0b`。`STAT_COMP`（REG0x22 第 6 位）本身在触发后即锁存到主机读取为止，与 `EN_CMP_LATCH` 无关，两个机制不要混淆。**配置甲下不得使用该位**：`CMPOUT` 同时是第 5 脚（`OTG`/`FRS` 使能）的唯一驱动源，锁低即永久禁止反向供电。
- 另一条路是 `EN_PROCHOT_EXT`（REG0x22 第 6 位）置 `1b`，让 `PROCHOT` 一直保持低直到主机写 `PROCHOT_CLEAR`（第 3 位）清零。这条路不需要 `EN_CMP_LATCH`。

`CMPIN` 节点无对地电容，分压源阻抗 $130k \parallel 15k \approx 13.5\,k\Omega$。`ADCCMPIN`（REG0x2A，LSB 12mV，折合 `VIN` 116mV/LSB，满量程 29.6V）读数会带开关噪声，但不影响比较器判定。

### 2.9a 反向供电与储能：`OTG`、`FRS`、`VAP` 的关系

本芯片的 `OTG` 是**变换器工作模式**，不是 USB OTG 协议：把电池侧的能量送到 `VBUS`，输出由 `OTGVoltage`（3–24V，8mV 步进）与 `OTGCurrent`（100mA 步进）设定（§8.3.9）。它不需要 CC 线、不需要 PD 协商，也不需要任何 USB 身份识别，`DC112-2.0-T` 这种 DC 座一样能用。产品「不使用 USB OTG 功能」若指不用 USB 协议那一层，与本文不冲突；只要还从电池往 `DC3` 送电，用的就是 `OTG` 模式。

`FRS` 不是 `OTG` 之外的另一条路，而是**进入 `OTG` 的触发方式**。§8.3.3 原文：

> Fast Role Swap (FRS) means charger quickly swaps from power sink role to power source role to provide an **OTG output voltage** to accessories when the original power source is disconnected. This feature is defined to transfer the charger **from forward mode to OTG mode** quickly without dropping VBUS voltage …

`OTG/VAP/FRS` 是同一个引脚，由 `OTG_VAP_MODE`（REG0x34 第 5 位）决定它控制谁：

| `OTG_VAP_MODE` | 引脚为高 + 哪个位 | 行为 |
|---|---|---|
| `1b`（复位） | `EN_OTG`（REG0x35 第 4 位） | 普通 `OTG`：等 `VBUS < VVBUS_CONVENZ` 再软启动 |
| `1b` | `EN_FRS`（REG0x3E 第 0 位），且须在正向运行时已为高 | `FRS`：从正向直接切到 `OTG`，`VBUS` 不掉 |
| `0b` | 无附加位，引脚直接 EN/DIS | `VAP`：`VBUS` 电容储能，`VSYS` 塌陷时放回 `VSYS`。`EN_VBUS_VAP`（REG0x34 第 6 位）只用于未公开的模式 2/3，不是本行的前提 |

三者不是并列的三个功能，是**一个引脚 + 两个寄存器位**的组合；`FRS` 的稳态就是 `OTG`。因此「用 `FRS`、不用 `OTG`」在芯片上没有对应配置——真要给 `DC3` 送电，`OTG` 模式必然在跑。产品侧的「不做 USB OTG」应理解为不做 USB 协议层（CC/PD/角色协商），而不是不用这个变换器模式。

同一张表也给出一个硬约束：**`VAP` 与 `FRS` 不能同时由引脚使能**。`OTG_VAP_MODE` 只有一位，`0b` 时该脚控 `VAP`，`1b` 时控 `OTG`/`FRS`，非此即彼。若两者都要，只能指望未公开的「VAP operation mode 2&3」（`EN_VBUS_VAP = 1b` 那条路），其寄存器语义手册未给。

**`EN_LWPWR` 前提**：低功耗模式（复位 `1b`）下 `REGN` 关闭，功率级无栅驱动，`OTG`/`FRS` 都不工作；`REGN` 同时是配置甲第 5 脚上拉的电源。任何反向供电前必须先写 `EN_LWPWR = 0b`（性能模式，`REGN` 开启）。代价是仅电池静态电流从低功耗的 22µA（典型，`EN_PROCHOT_LPWR = 0b`）跳到 **880µA**（典型，性能模式、`REGN` 开、`PSYS` 禁用；`Table 7.5`）。若希望「永远保持反向供电可用」，这 880µA 就是常驻开销：约 21mAh/天，占 4Ah 电池的 0.5%/天（按 880µA 算术得出）。

**`EN_OTG_BIGCAP` 前提**：1707µF 是 `EN_OTG_BIGCAP`（REG0x35 第 0 位）判据「33µF」的 52 倍。该位只声明「补偿大于 33µF 的 `VBUS` 有效电容」，复位 `0b` 按小电容整定。只要走 `OTG`（含 `FRS` 的稳态）就必须置 `1b`，且 52 倍本身无手册数据，只能实测（`REVIEW.md` P-1）。

#### `FRS` 在本板上的四个硬约束

1. **没有公开时序数据**。`BQ25730` 全文对 `FRS` 只有 §8.3.3 一段定性描述、引脚说明、`EN_FRS` 一位和一张 `Figure 9-21`；没有切换时间、没有 `VBUS` 跌落门限、没有负载条件，末尾直接写「Please contact factory for more detail information about FRS mode」。拿它当产品指标前必须找 TI 拿数据或实测。
2. **`EN_FRS` 与 `EN_OTG` 的关系未定义**。引脚说明只列「`OTG_VAP_MODE = 1b` 且 `EN_FRS = 1b` → `FRS`」，§8.3.9 只列「`OTG_VAP_MODE = 1b` 且 `EN_OTG = 1b` → `OTG`」。两位同时置 `1b` 时谁优先、`FRS` 切换后的稳态是否需要 `EN_OTG` 支撑，手册都没写。必须向 TI 确认，不能靠猜。
3. **`FRS` 不能代替 `OTG` 起动转换器**。引脚说明的原话是「enable FRS mode **in forward operation**」——`FRS` 的起点必须是正向运行，即 `DC2`/`DC3` 上本来就有源在供电。若设备一直靠电池运行、`DC3` 上从来没有适配器，就不存在「正向运行」这个起点，`FRS` 无法把转换器拉起来；这种工况手册只给了普通 `OTG` 起动路径（§8.3.9）。于是 `FRS` 方案大概率也要 `EN_OTG = 1b`，而两位共存的行为未定义——这正是第 2 条必须问 TI 的实际原因，不是学究式疑问。（[推断] 两位置位后的优先级无手册依据）
4. **`DC3` 双用途、无在位检测**。本板唯一的存在信号是 `CMPIN` 看 `DC2`；`DC3` 直连 `VBUS`，`DC112-2.0-T` 只有两个触点，没有插入检测脚。所以引脚为高只能表达「`DC2` 不在」，不能表达「`DC3` 上没有适配器」。

第 3、4 条合起来给出四种工况。但先要认清一个手册空白：**`FRS` 是「引脚上的跳变」还是「引脚为高的电平」，手册没说清**。引脚说明用「pulling high」，§8.3.3 用「original power source is disconnected」，两者指向不同实现。两种读法给的结论完全不同：

- 按**边沿**读：只有「`DC2` 被拔」会产生上升沿（`CMPOUT` 释放，`VBUS` 仍被 1707µF 维持），`FRS` 有合法窗口；「`DC3` 被拔」时第 5 脚早已为高、没有沿，退回普通 `OTG` 的 3.2V 门槛。
- 按**电平**读：只要 `DC2` 不在、第 5 脚为高，正处于正向运行的充电器就会切到 `OTG`。那么「先插 `DC3` 适配器、`DC2` 一直空」也会触发 `FRS`，而 `OTGVoltage` 高于该适配器电压时就是倒灌。

配置甲因此对 `DC3` 工况的语义是不确定的，不是「已验证可用」。下面的表按工况列事实，两种读法都标明。

| `DC2` | `DC3` | 引脚 | 实际发生的 |
|---|---|---|---|
| 在 | 适配器或负载 | 低 | 正向充电/直通，`OTG` 不启动 |
| 不在 | 空或负载，且此前无源 | 高 | 没有正向运行可切，`FRS` 不成立；`VBUS = 0 < VVBUS_CONVENZ`，普通 `OTG` 在条件满足 15ms 后启动（§8.3.9），`DC3` 站起来 |
| 不在 | 适配器刚被拔掉 | 高 | `FRS` 的正经用途：从正向直接切到 `OTG`，`VBUS` 不掉，符合设计意图 |
| 不在 | **适配器仍在位** | 高 | 仅在 `EN_FRS = 1b` 时有意义（复位 `0b` 时不走 `FRS`）。手册只说「original power source is disconnected」时切换，没有说引脚为高而源仍在位时会怎样。若以引脚电平就地切换，`OTGVoltage` 高于该适配器电压就会**向适配器倒灌**；若只在 `VBUS` 塌陷时切换，则退化为待机。两种读法都无公开依据 |

因此 `OTGVoltage` 的约束取决于 `FRS` 语义，而语义没有公开：按「电平即切换」读，它必须不高于 `DC3` 上可能出现的任何适配器电压；按「源消失才切换」读，这条约束消失，只剩「等于负载需要的电压」。两种读法都要求它不能停在复位值 20V——除非负载确实是 20V 设备。`DC3` 适配器电压范围又无任何约束（`SMBJ22A` 只把浪涌钳到 22V 级），要同时满足「拔了能给负载供电」与「插着不倒灌」，必须先有 `DC3` 在位或电压比较手段；现有网表没有。

配置甲的结构性限制在此显形：`CMPOUT` 只在 `DC2` 消失时拉高，它既不能分辨 `DC3` 上有无适配器，也不能在 `DC2` 在场时提前把引脚置为「已武装」。若改用配置乙，`GPIO2` 可由固件按 `ADCVBUS` 读数决定何时拉高，是唯一能规避倒灌的入口。

另一个常被误读的点：配置甲**不是「无固件」方案**。它只省掉控制引脚那一根线，仍要求固件写 `EN_LWPWR = 0b`、`OTGVoltage`、`OTGCurrent`、`EN_OTG_BIGCAP = 1b`，走普通 `OTG` 时还要 `EN_OTG = 1b`。上电复位后 `EN_LWPWR = 1b` → `REGN` 关闭 → `R10` 的上拉源 `CHRG_VDDA` 不存在，第 5 脚即使被 `CMPOUT` 释放也抬不起来；`EN_OTG` 又是 `0b`。所以出厂未写寄存器时，两个方案都不会反向供电，区别只在「谁来给引脚电平」。

**网名遗留**：配置乙的控制网络在网表里叫 `VAP_CTL`，实际驱动的是 `OTG/VAP/FRS` 引脚。按本节结论，`VAP` 既不对外供电、也不能与 `FRS` 同时由引脚使能，所以 `VAP_CTL` 这个名字只在「用 `VAP` 做 `VSYS` 尖峰缓冲」的方案下才准确；走 `OTG`/`FRS` 时应理解为 `OTG_CTL`。改名要动三块板的网表与 `DESIGN.md` 的连接器表，暂不动，但在固件与测试文档里必须按实际功能称呼它。

#### `OTG` 入口门槛（仅普通 `OTG`，`FRS` 不走这条）

§8.3.9 的使能步骤第一条即「`VBUS` is below `VVBUS_CONVENZ`」（2.9/3.2/3.5V，下降沿）。`VBUS` 高于该值时转换器不启动，等它跌下去再升压。本板 `VBUS` 侧 1707µF，$C\,dV/dt$ 得：

| `DC3` 侧放电电流 | 20V → 3.2V 所需时间 |
|---|---|
| 1A | 29ms |
| 100mA | 287ms |
| 10mA | 2.9s |
| 0.33mA（电解漏电上限） | 87s |

空载那行只有量级意义：`0.01CV` 是上限值，实际漏电常低一个数量级，对应数分钟到十余分钟。

`FRS` 绕过这条门槛，但代价相同：目标电压若低于当前 `VBUS`，转换器仍要等 `VBUS` 跌到 `OTGVoltage`（TI E2E 原话：「If VBUS > VOTG at the beginning, then the converter shuts down and waits for VBUS to drop down to VOTG」）。**只有 `OTGVoltage` ≈ 适配器电压时，`FRS` 才是真正的无缝接管**；20V 输入配 5V 输出仍是「先掉到 5V 再说」。复位值 `OTGVoltage = 0x09C4` 正好是 20.0V，与 20V 级适配器一致，这是本板唯一不用改就能用的巧合，但仍要显式写入，不要依赖复位。

这条门槛是**普通 `OTG`** 的硬保护：适配器把 `VBUS` 钳在 3.2V 以上时 `OTG` 根本不会启动，因此不可能向 `DC3` 侧适配器倒灌。`FRS` 不受此保护——它的定义就是「不等 `VBUS` 下跌」，所以「`DC3` 仍插着适配器」这个危险工况只存在于 `FRS`，不存在于普通 `OTG`。（[推断] `FRS` 绕过 `VVBUS_CONVENZ` 由 §8.3.3 的「without dropping VBUS voltage」推出，手册未逐条声明）

**门槛只管启动、不管运行中插入**：`VVBUS_CONVENZ` 是下降沿判据，只在转换器尚未工作时起作用。若 `OTG` 已在 `DC3` 上输出 20V，此时再插一个 12V/19V 适配器到 `DC3`，适配器输出端直接面对 20V，就会被倒灌。手册没有描述这种「输出中插入源」的检测或退让行为，`VACOV` 阈值又在 26V 以上，不会触发。（[推断] `VACOV` 与 `VVBUS_CONVENZ` 的取值来自 `Table 7.5`，插入源后的行为无手册描述）因此 `DC3` 的双用途必须靠产品使用约束或硬件检测解决，不能指望芯片自己挡住。

**不要用常接泄放电阻「加速」**：配置甲看不到 `DC3` 是否在位，泄放会在适配器供电时持续取电，也改变不了对打结果。

**手册文字矛盾**：`IN_VAP`（REG0x21 第 5 位）的说明写「`0x32[5] = 0` 启用 `VAP`、`0x32[5] = 1` 禁用」。但 `0x32` 第 5 位是 `Q2_OCP`（`Q2` 过流阈值），与 `VAP` 无关；`0x34` 第 5 位才是 `OTG_VAP_MODE`。按上下文，该句指的应是 `OTG_VAP_MODE`，写作 `0x32` 是笔误。启用 `OTG` 模式时 `OTG_VAP_MODE = 1b`，与「禁用 `VAP`」的表述一致。

#### `VAP` 的语义与手册空白

手册对 `VAP` 模式只给出两处定量定义，且都是**触发门槛**而非输出设定：

- `VSYS_TH1`（REG0x36[7:2]）：「`VSYS` 低于该阈值时触发向 `VBUS` 放电」。
- `VBUS_VAP_TH`（REG0x3F）：「`VAP` 模式下 `VBUS` 的 `PROCHOT` 告警门槛」。

能量方向由同族 `BQ25720`（SLUSDU3）§9.3.2 写明，`BQ25730` 只是删掉了这段正文：

> When operating in battery only mode, high system peak power can cause the VSYS to drop below the minimum system voltage … the charger can be configured to store energy in the input capacitors by charging them up to a programmable voltage level. During these high system power spikes, the energy stored in the input capacitors will supplement the system …

即 `VAP` = 先用电池把 `VBUS` 电容充到某个电压储存能量，`VSYS` 塌陷时再把这部分能量**放回 `VSYS`**。储能元件就是那 1707µF：

| `VBUS` 充电电压 | 放到 3.2V 可释放能量 $\tfrac12 C(V_1^2-V_2^2)$ |
|---|---|
| 20V | 0.333J |
| 16.8V（4S 满充） | 0.232J |
| 12V | 0.114J |

0.11–0.33J 对百毫秒级的系统尖峰是有意义的，且是白送的（电容本来就在）。但这要求固件把 `VBUS` 主动充到这个电压，而**这个设定值在 `BQ25730` 手册里没有公布**：手册只给出 `VSYS_TH1`（`VSYS` 低于该值才放电）与 `VBUS_VAP_TH`（放电时的 `PROCHOT` 门槛），没有输出电压寄存器、没有限流寄存器；`BQ25720` 也只写到「programmable voltage level」并注明「Please contact factory for more detail information about VAP mode」。`EN_VBUS_VAP` 的说明又只提到「VAP operation mode 2&3」，模式 1/2/3 的定义同样未公开。

结论：`VAP` **不是**对外供电模式，不能用来给 `DC3` 上的设备供电；它只能当「`VSYS` 尖峰缓冲」，且这条路径目前无公开寄存器定义，属未验证功能。若产品需要向 `DC3` 侧输出稳定电压，只能用 `OTG` 模式：

- `OTG_VAP_MODE = 1b` + `EN_OTG = 1b`，`OTG/VAP/FRS` 拉高；
- `OTGVoltage` 设定目标电压（复位 `0x09C4` = 20.0V，必须改写）；
- `OTGCurrent`（REG0x09 第 6:0 位）设定限流，LSB 100mA。复位值 `0x3C` = `111100b` = 3200+1600+800+400 = **6.0A**；按 5mΩ 输入采样，该域上限 12.7A。

这条路径的电压与限流都有明确寄存器，是唯一可定量设计的反向供电方式。

两条路径**不能同时启用**：`OTG_VAP_MODE` 一位二选一。产品若确实需要「`VSYS` 尖峰缓冲」，就要接受放弃对外供电；反之亦然。这不是可以通过多写几个寄存器绕过的限制。

### 2.10 `REGN` 与 `VDDA`

`REGN`（第 28 脚）经 `10Ω` 到 `VDDA`（第 7 脚）。`REGN` 侧 `2.2µF`、`VDDA` 侧 `1µF`。

`VDDA` 同时供给：`CELL_BATPRESZ` 分压、`ILIM_HIZ` 分压、`CMPOUT` 上拉。

注意 `INA226AIDGSR` 的 `VS+`（第 6 脚）接的是前面板经 16P 送来的 `3V3`，不是 `VDDA`。也就是说 `BQ25730RSNR` 处于低功耗、`REGN` 关闭时，`INA226` 仍由 `3V3` 供电可读。

---

## 三、功率级

| 器件 | 数量 | 位置 |
|---|---|---|
| `NCEP40T13GU` | 4 | `Q1`/`Q4` 为 `SW1` 半桥，`Q2`/`Q5` 为 `SW2` 半桥 |
| `SRP1265A-4R7M` | 1 | `SW1` ↔ `SW2`，4.7µH |
| `CL05B473KB5VPNC` | 2 | `BTST1`–`SW1`、`BTST2`–`SW2` 自举 |

`Q1` 漏极接 `$1N16`（输入采样后），`Q2` 漏极接 `VSYS`，`Q3` 为 `BATFET`（源在 `VSYS` `$1N30` 在漏极，栅由 `BATDRV#` 驱动）。

---

## 四、`INA226AIDGSR` 输出监测

| 引脚 | 网络 | 说明 |
|---|---|---|
| `VIN+`（第 10 脚） | `VOUT` | 采样电阻高端 |
| `VIN-`（第 9 脚） | `VSYS` | 采样电阻低端 |
| `VBUS`（第 8 脚） | `VOUT` | 总线电压 |
| `VS+`（第 6 脚） | `3V3` | 由前面板经 16P 供入 |
| `A0`/`A1`（第 2/1 脚） | `GND`/`GND` | 从地址 `0x40` |
| `Alert`（第 3 脚） | `INT` | 开漏，与 `PROCHOT#` 同网 |

采样电阻为 `VOUT`–`VSYS` 之间的 5mΩ。注意 `VOUT` 是输出座侧、`VSYS` 是系统侧，放电（对外供电）时电流方向为 `VSYS` → `VOUT`。

---

## 五、寄存器初始化清单

以下为**电源板上电后必须写入**的项。`BQ25730RSNR` 的复位值不足以保证设计意图，`INA226AIDGSR` 需配置校准。

### 5.1 `BQ25730RSNR`

| 寄存器 | 位 | 复位值 | 应写 | 原因 |
|---|---|---|---|---|
| `ChargeOption1`（0x31） | `RSNS_RAC`[3] | `1b`（5mΩ） | `1b` | 输入采样电阻为 5mΩ，与复位值一致 |
| `ChargeOption1`（0x31） | `RSNS_RSR`[2] | `1b`（5mΩ） | `1b` | 充电采样电阻为 5mΩ，与复位值一致 |
| `IIN_HOST`（0x0F/0x0E） | [6:0] | 见下注 | 按额定写 | 5mΩ：6.3A = `0x3F` |
| `ChargeOption0`（0x01） | `PWM_FREQ`[1] | `1b`（400kHz） | `1b` | 与 4.7µH + `COMP` 网络匹配 |
| `ChargeOption0`（0x01） | `IADPT_GAIN`[4] | `0b`（20×） | 按需 | 6.3A × 5mΩ × 20 = 630mV，未越 `VIADPT_CLAMP` 3.1V |
| `ChargeOption2`（0x32） | `ACX_OCP`[4] | `1b`（100mV） | 按需 | 5mΩ 时 20A 跳闸 |
| `ChargeOption2`（0x32） | `EN_EXTILIM`[7] | `1b` | 按需 | 置 `0b` 可绕开 `ILIM_HIZ` 的 `VDDA` 精度 |
| `ChargeOption1`（0x30） | `CMP_REF`[7] | `0b`（2.3V） | **`1b`** | 比较器阈值改 1.2V，`CMPIN` 分压才对应 11.6V 适配器欠压点；不写则为 22.23V |
| `ChargeOption1`（0x30） | `CMP_POL`[6] | `0b` | 甲 `0b` / 乙 **`1b`** | 甲靠此极性把「`DC2` 在场」映射为第 5 脚低；乙靠它把欠压映射为 `PROCHOT` 下降沿 |
| `ChargeOption1`（0x30） | `CMP_DEG`[5:4] | `00b`（5µs） | 甲 `00b` / 乙 `01b` | 乙的下降沿即进入欠压，需 2ms 去抖；甲的下降沿是插入适配器，与请求无关 |
| `ChargeOption3`（0x35） | `CMP_EN`[2] | `1b` | `1b` | 比较器使能，与复位值一致 |
| `ProchotOption1`（0x38） | `PP_COMP`[6] | `0b` | 甲 `0b` / 乙 **`1b`** | 乙需要 `CMPOUT` 进 `PROCHOT` 作为告警出口；甲不得置位，否则每次插适配器都发误告警 |
| `ChargeOption0`（0x00） | `EN_LWPWR`[7] | `1b` | 甲 **`0b`**（常驻）/ 乙按需 | 甲靠 `REGN` 拉高第 5 脚并驱动 `OTG` 功率级；低功耗下 `REGN` 关闭，故甲不能回低功耗，常驻 880µA（约 21mAh/天） |
| `ChargeOption1`（0x31） | `EN_PROCHOT_LPWR`[6] | `0b` | `0b` | **保持复位值**：该通路阈值固定 1.2V，而电池供电时 `VIN=0`，置 `1b` 会使 `PROCHOT` 常态拉低 |
| `ChargeOption3`（0x35） | `EN_OTG_BIGCAP`[0] | `0b`（<33µF） | **`1b`** | `VBUS` 侧 1707µF，远超 33µF；反向供电前必须置位 |
| `ChargeOption3`（0x35） | `EN_OTG`[4] | `0b` | `OTG` 方案置 `1b` | `FRS` 方案是否也需要置位，手册未定义，须向 TI 确认 |
| `ChargeOption3`（0x34） | `OTG_VAP_MODE`[5] | `1b` | `OTG`/`FRS` 方案 `1b`；`VAP` 方案 `0b` | 一位两用，两方案互斥；`0b` 时该脚只控 `VAP`，不再控 `OTG`/`FRS` |
| `ChargeOption3`（0x34） | `EN_VBUS_VAP`[6] | `0b` | 保持 `0b` | 只对未公开的 VAP 模式 2/3 有效；手册未说明它能否与 `EN_FRS` 并存，不能假定它是「同时开 `VAP` 与 `FRS`」的合法资格 |
| `Vmin Active Protection`（0x3E） | `EN_FRS`[0] | `0b` | `FRS` 方案 `1b` | 启用后引脚才能在正向运行中触发快速切相；`OTG` 运行期间不得改写（0→1 会关断功率级约 200µs）；`EN_HIZ = 1b` 时必须保持 `0b` |
| `ProchotOption0`（0x36） | `VSYS_TH1`[7:2] | `100000b`=6.4V | `VAP` 方案按 `VSYS_MIN` 下调 | 4S 下 6.4V 远低于 `VSYS_MIN` 12.3V，尖峰早已跌穿系统下限才触发，失去意义 |
| `OTGVoltage`（0x07/0x06） | [13:2] | `0x09C4`=20.0V | **按目标改写** | 复位值 20V 会灌到 `DC3` 侧负载；反向供电前必须设定 |
| `OTGCurrent`（0x09/0x08） | [6:0] | `0x3C`=6.0A | **按目标改写** | LSB 100mA，5mΩ 下上限 12.7A。复位 6A 在 20V 对应 120W，远超 `DC112-2.0-T` 与 4.7µH 的额定，必须按实际负载下压 |

`RSNS_RAC` 与 `RSNS_RSR` 必须各自与实际电阻一致（§8.3.5 原文：`RSNS_RAC and RSNS_RSR bit status have to be consistent with practical resistors used in the system`）。

**`VAP` 方案的 `VSYS_TH1` 必须改**：复位值随电池串数，4S 为 6.4V（`Table 8-35`）。本板 `VSYS_MIN` 复位 12.3V（4S，`Table 8-2`），系统在 12.3V 以下就算跌穿设计下限，而 `VAP` 要等到 6.4V 才动作。要让它真正接管，`VSYS_TH1` 应设在 `VSYS_MIN` 附近（如 12.0–12.3V），否则 `VSYS` 先被拉到 6V 级才放电，面板早已掉电复位。

**地址说明**：手册把 16 位寄存器拆成两个 8 位 I²C 地址，低字节地址小 1。`ChargeOption1` 是 0x30/0x31 —— `CMP_REF`、`CMP_POL`、`CMP_DEG`、`EN_PROCHOT_LPWR` 在 **0x30**（低字节），`RSNS_RAC`、`RSNS_RSR` 在 **0x31**（高字节）。`ChargeOption3` 是 0x34/0x35 —— `OTG_VAP_MODE` 在 **0x34**，`EN_OTG`、`CMP_EN` 在 **0x35**。写入时必须两字节分开寻址，不能按单地址处理。

**`IIN_HOST` 复位值的文档矛盾**：`§8.6.23` 标题写 `[reset = 2000h]`，Figure 8-38 写 `[reset = 4100h]`，`Table 8-52` 逐位却显示 bit5=`1b`、其余=`0b`，即 `0x20`。三者不一致。按 `0x20` 则 5mΩ 下为 3.2A、10mΩ 下为 3.25A，与正文“默认 3.2A / 3.25A”吻合，应以正文与逐位表为准。固件不要依赖复位值，上电后显式写入。

`IIN_HOST` 为 7 位，LSB 与分辨率随 `RSNS_RAC` 变化：5mΩ 时 100mA/LSB（上限 10A）、10mΩ 时 50mA/LSB（上限 6.35A）。

### 5.2 `INA226AIDGSR`

| 项 | 值 | 依据 |
|---|---|---|
| 从地址 | `0x40` | `A1`/`A0` 均接 `GND` |
| `Configuration` | 按量程选 | `VBUS` 上限 36V，本板 `VOUT` ≤ 23V |
| `Calibration` | 按 5mΩ 与满量程电流计算 | 手册 `Cal = 0.00512 / (Current_LSB × Rshunt)` |

`INA226` 的 `VBUS`/`VIN+` 都在 `VOUT`，量的是输出侧功率。

### 5.3 上电顺序注意

`BQ25730RSNR` 的 `EN_LWPWR`（`ChargeOption0`[7]）复位值 `1b`，即低功耗模式：`REGN` 关闭、ADC 不可用、`PSYS` 与 `IBAT` 缓冲关闭。该模式下 `REGN` 不输出，因此由 `VDDA` 供电的 `ILIM_HIZ` 分压与 `CELL_BATPRESZ` 分压都不成立。`INA226AIDGSR` 的 `VS+` 不受影响，它接前面板经 16P 送来的 `3V3`，低功耗下仍可读（§2.10）。要开始充电或读取 `BQ25730RSNR` 自身的监测值，必须先写 `EN_LWPWR = 0b` 进入性能模式；此时 `REGN` 才输出 6V。

低功耗模式下 `IBAT` 与 `PSYS` 缓冲始终关闭（`ChargeOption1`[7] 与 `[5:4]` 说明），与 `EN_IBAT`/`PSYS_CONFIG` 取值无关。

---

## 六、引脚归属

### 6.1 机械固定脚

| 器件 | 机械脚 | 信号触点 | 接法 |
|---|---|---|---|
| `FPC-05F-16PH20` | 17、18 | 1–16 | `GND` |
| `ZX-MX1.25-3PLT` | 4、5 | 1–3 | `GND` |
| `HX PZ1.27-2x6P TP` | 无 | 1–12 全为触点 | — |
| `DC112-2.0-T` | 无 | 1、2 | — |

### 6.2 厂商声明内部无连接

| 器件 | 脚 |
|---|---|
| `NCEP3065QU` 源极 | 1、2、3 并联；栅 4；漏 5–9 并联 |
| `NCEP40T13GU` 源极 | 1、2、3 并联；栅 4；漏 5–8 并联 |

### 6.3 未使用引脚

| 器件 | 脚 | 状态 |
|---|---|---|
| `BQ25730RSNR` | `PSYS`（第 10 脚） | 悬空 |
| `MX5050L` | `OFF`（第 3 脚） | 悬空，引脚表允许 |
| `INA226AIDGSR` | — | 无未用脚 |

---

## 七、本板连接器

| 器件 | 触点 | 用途 |
|---|---|---|
| `DC112-2.0-T`（第一枚） | 1=`VIN`、2=`GND` | 适配器输入，接 `SMBJ22A-E3/52`、`MX5050L` 的 `IN`、`NCEP3065QU` 对管 |
| `DC112-2.0-T`（第二枚） | 1=`VBUS`、2=`GND` | 第二输入，接 `BQ25730RSNR` 的 `VBUS` 与 820µF 组 |
| `DC112-2.0-T`（第三枚） | 1=`VOUT`、2=`GND` | 直流输出，接 `INA226AIDGSR` 的 `VBUS`/`VIN+` |
| `ZX-MX1.25-3PLT` | 1=`FAN_VCC`、2=`FAN_TACH`、3=`GND` | 风扇三线座，电源由前面板提供 |
| `FPC-05F-16PH20` | 16 触点 + 2 机械脚 | 到前面板，定义见 `DESIGN.md` |
| 两枚 `HX PZ1.27-2x6P TP` | 12 触点全并联 | 到电池保护板：一枚 `GND`、一枚 `PACK+` |

---

## 八、本板 I²C 角色

`BQ25730RSNR` 与 `INA226AIDGSR` 都挂在 I²C1 上，经 16P 第 7/8 触点连前面板。

- 本板**不设上拉**，上拉只在前面板（`4.7k` 到 `3V3`）。
- `PROCHOT#`（开漏）与 `INA226` 的 `Alert`（开漏）并在 `INT` 网络，经第 6 触点出板。
- 两者共线，主机只能读到合并电平，来源需靠读各自状态寄存器区分。
