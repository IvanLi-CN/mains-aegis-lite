# 电源板设计信息

`BQ25730RSNR` 充电管理 + `INA226AIDGSR` 输出监测。板内事务、芯片寄存器初始化写在本文件；跨板信号见 `DESIGN.md`。审查见 `REVIEW.md`。
全文以**器件型号**与**网络名**作标识。

---

## 一、上电架构

本板只有**两个模式**，固件只激活其中一个。**每个模式都只允许一个输入、一个输出**：输入永远只有一枚适配器，输出只有一个座。

| 模式 | 输入（恰好 1 个） | 输出（恰好 1 个） | 该模式下不用的座 |
| --- | --- | --- | --- |
| 模式 1 | `VIN` 座**或** `VBUS` 座，二选一 | `VOUT` 座 | 未被选中的那个输入座 |
| 模式 2 | `VIN` 座（唯一可选） | `VBUS` 座 | `VOUT` 座 |

**「二选一」是硬约束，不是提示**：模式 1 下 `VIN` 座与 `VBUS` 座不得同时接适配器。原因是两座的反向能力不对称——`VIN` 座有 `MX5050L` + 背靠背 `NCEP3065QU`，反向自动关断；`VBUS` 座只挂 `SMBJ22A`（TVS），不阻反向。若两座同插且 `VIN` 座电压更高，`VBUS` 由 `VIN` 座终结，`VBUS` 座上的适配器输出端就被直接反灌。`VIN` 座是两座中唯一能自保的，`VBUS` 座不能。

座的网络与阻断能力固定不变：

| 座 | 网络 | 内部反向阻断 |
| --- | --- | --- |
| `VIN` 座 | `VIN` | 有（`MX5050L` + 背靠背 `NCEP3065QU`） |
| `VBUS` 座 | `VBUS` | **无**（只有 `SMBJ22A` TVS） |
| `VOUT` 座 | `VOUT` | **无** |

模式在出厂时锁定（装配与寄存器成套），运行期不变。**`VBUS` 座的角色随模式翻转**（模式 1 输入、模式 2 输出），同一个座必须两种角色共用，所以无法用连接器机械防错；防错靠「固件只激活一个模式」加「外壳标识各座在该模式下的角色」。详见 §「接口防错」与 §2.9a。

```
VIN 座 ──[SMBJ22A]──┬──[MX5050L + 背靠背 NCEP3065QU]──> VBUS ──[5mΩ 输入采样]──[SW1 半桥]──[4.7µH]──[SW2 半桥]──> VSYS
                     │                                                                                              │
                     └──[130k/15k 分压]── CMPIN                                                    [BATFET]── PACK+
VBUS 座 ──[SMBJ22A]──┴── 直接进 VBUS                                                       [5mΩ 充电采样]── PACK+
VOUT 座 ──[SMBJ22A]── 挂在 5mΩ 输出采样之后 ──> VOUT = VSYS 经 5mΩ 采样
```

`MX5050L`：`IN`=`VIN`、`OUT`=`VBUS`、`VS` 经 `100Ω` 自 `VIN` 取电并由 `100nF` 滤波、`GATE`=`$1N207` 驱动 `NCEP3065QU` 对管、`OFF` 悬空（引脚表明确允许）。

### 接口防错：靠模式锁定，不靠连接器

三枚座在网表里是**同一颗料**：`DC112-2.0-T`、封装 `DC-IN-TH_DC112-2.0-T`、LCSC `C42416236`。这一点不能改：`VBUS` 座在模式 1 是输入、在模式 2 是输出，**同一个座必须能接受同一种插头**，所以连接器不能按「输入/输出」分族。

防错只能落在模式上：固件只激活一个模式，外壳标识写明各座在该模式下的角色。必须防住的是三类接法，每类都落到具体的座：

| 违规接法 | 出现的模式 | 为什么危险 |
| --- | --- | --- |
| 输入接两个：`VIN` 座 + `VBUS` 座同时插适配器 | 模式 1 | `VBUS` 座无反向阻断，`VIN` 座电压更高时直接反灌 `VBUS` 座上的适配器 |
| 适配器插输出座：`VOUT` 座 | 两模式 | `VOUT` 座经 `5mΩ` 输出采样电阻直抵 `VSYS`，**绕过充电器**把适配器电压加到系统母线 |
| 适配器插输出座：`VBUS` 座 | 模式 2 | `VBUS` 座只挂 `SMBJ22A`，适配器输出端被并到 `VBUS`，由 `VIN` 座侧反灌 |

三类都属违规使用，硬件无隔离，损坏落在设备侧。连接器是同一颗料，插头不区分角色，所以外壳必须逐个座标注「输入」或「输出」，且标注随模式变化。

`CMPIN` 的盲区在两模式下都存在，因为分压只取自 `VIN`（只看 `VIN` 座）：

- 模式 1 只插 `VBUS` 座（合法接法）：`CMPIN = 0` → `CMPOUT` 恒高 → 第 5 脚从上电就是高，而 `VBUS` 上有适配器电压。出厂复位值是 `OTGVoltage` **5.0V**（`0x09C4` 的 `[13:2]` × 8mV）、`EN_FRS`/`EN_OTG` 均 `0b`、`OTG_VAP_MODE` `1b`，组合惰性，上电无害。危险在写完寄存器之后，两条使能路径后果不同：
  - `EN_OTG = 1b`：启动还要求 `VBUS < VVBUS_CONVENZ`（3.2V，§8.3.9）。插着适配器时不满足、转换器不动；**拔除后** `VBUS` 跌过 3.2V 即启动，把外露的输入座升到 `OTGVoltage`。
  - `EN_FRS = 1b`：手册只保证「正向运行中拉高该脚」触发，并要求每次切换前先拉低再拉高。模式 1 下该脚从电起就是高，没有新边沿；置位后是否按电平武装，手册未写。若武装成功且 `OTGVoltage` 高于适配器，就会在适配器仍接着时把 `VBUS` 顶高并倒灌适配器。

  两条都不确定或有害，所以两个位都写 `0b`；`OTGVoltage` 保持 5V 复位值，把任何误触发的后果封在 5V。
- 模式 2 `VIN` 座在位时 `VBUS` 座无适配器，这一设计正好；但若把 `OTGVoltage` 留在复位值 5V 而不按 `ADCVBUS` 重算，反向输出只有 5V，20V 适配器拔除时的跌落会从 0 变成 15V。

模式 2 要求固件写 `OTGVoltage` 前先读 `ADCVBUS`；模式 1 则相反：把 `EN_FRS`、`EN_OTG` 写 `0b` 且**不写 `OTGVoltage`**（理由见 `REVIEW.md` P-2）。第 5 脚在模式 1 是常高，而 `EN_OTG` 是电平使能：一旦 `OTGVoltage` 被抬到适配器电压，配上 `EN_OTG = 1b` 就会把转换器打开并向适配器倒灌；配上 `EN_FRS = 1b` 是同样的风险（手册只写「正向运行中拉高」，常高引脚无上升沿，但未明确禁止）。

---

## 二、`BQ25730RSNR` 外围

### 2.1 采样电阻

| 用途 | 当前器件 | 位置 | 手册要求 |
| --- | --- | --- | --- |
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
| --- | --- | --- |
| `PB25V820M8X15` | 2 | 820µF 电解，提供阻尼 |
| `CGA0805X5R226M350MT` | 3 | 22µF 陶瓷 |
| `GRM155R61H105KE05D` | 1 | 1µF |

合计约 1.71mF。§9.2.2.1 推荐 2.2mF 高 ESR 电解。

### 2.5 `VSYS` 与 `PACK+` 储能

- `VSYS`：`CGA0805X5R226M350MT` 22µF 三只。
- `PACK+`：`CGA0805X5R226M350MT` 22µF 一只、`1µF` 一只。

### 2.6 引脚设置

| 引脚 | 网络 | 器件 | 设定 |
| --- | --- | --- | --- |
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
| --- | --- | --- |
| 5mΩ | **6.25A** | 当前硬件 |
| 10mΩ | 3.13A | 已弃用（旧版 10-26 网表） |

`VDDA` 的 ±5% 容差直接放大为限流点的约 ±9%：`V` 在 6.3V 时得 6.81A、5.7V 时得 5.69A（均按 5mΩ）。

**该分压器是按 5mΩ 设计的**：只有 5mΩ 才能得到接近 6.3A 的限流。旧版 10mΩ 会被 `ILIM_HIZ` 压到 3.13A，达不到额定；且 `Table 8-1` 与 §8.6.23 显示 10mΩ 时 `IIN_HOST` 上限本身就被钳在 6.35A。两项共同构成改成 5mΩ 的理由。

### 2.9 比较器：`VIN` 座适配器欠压

`CMPIN` 分压取自 `VIN`，即 `VIN` 座经 `SMBJ22A` 后的节点。**检测对象是 `VIN` 座适配器自身电压，不是 `VSYS`、也不是 `VBUS`**：`VBUS` 座直连 `VBUS`、不经过这里，电池供电时 `VIN` 亦无电，两者都不是本比较器的目标。

分压比 $15/(130+15) = 0.10345$。

阈值由 `CMP_REF`（REG0x30 第 7 位）选择：

| `CMP_REF` | 内部参考 | 触发 `VIN` | 用途 |
| --- | --- | --- | --- |
| `0b`（**复位值**） | 2.3V | 22.23V | 超压预警，非本设计意图 |
| `1b` | 1.2V | **11.60V** | 适配器欠压，本设计采用 |

**`CMP_REF = 1b` 必须由固件显式写入**，见 §5.1。不写则停留在 22.23V，20V 级适配器正常工作时永不触发。

#### 极性由 `0Ω` 选择跳线配置决定

`CMP_POL`（REG0x30 第 6 位）复位 `0b`，含义是「`CMPIN` 高于阈值时 `CMPOUT` 拉低」。两种配置对它的要求相反，不能统一：

| 状态 | `CMPIN` | `CMP_POL=0b`（配置甲） | `CMP_POL=1b`（配置乙） |
| --- | --- | --- | --- |
| `VIN` 座正常 20V | 2.07V | `CMPOUT` LOW → 第 5 脚低，不请求 | `CMPOUT` HIGH → 不触发 |
| `VIN` 座欠压 11V | 1.14V | `CMPOUT` HIGH → 第 5 脚高，请求 | `CMPOUT` LOW → **告警** |
| `VIN` 座拔出 | 0V | `CMPOUT` HIGH → 第 5 脚高，请求 | `CMPOUT` LOW → 告警持续 |

配置甲用复位值，配置乙写 `1b`。两者都要求 `CMP_REF = 1b`。若配置甲误写 `1b`，第 5 脚变成「适配器在场才高」，反向供电永不启动；若配置乙误留 `0b`，告警在正常电压下常态有效、欠压反而不报。

`CMP_DEG` 只作用于 `CMPOUT` 的下降沿。配置乙下该沿即进入欠压，复位 `00b`（5µs）过短，建议 `01b`（2ms）。配置甲下该沿是插入适配器，与请求无关，保持复位值即可。

#### 精度

- `VINDEP_CMP` 为 1.17/1.2/1.23V（±2.5%），叠加两只 1% 电阻，判决点落在 **11.11–12.11V**。
- `VINDEP_CMP_HYS` 手册给 100mV（条件 `CMPIN` falling），折合 `VIN` 约 0.97V。该内部回差仅适用于 `CMP_POL = 0b`；引脚说明明确写 `CMP_POL = 1b` 时需在 `CMPIN`–`CMPOUT` 间外接电阻设定回差。现有网表没有这只电阻，配置乙因此无回差，若采用配置乙必须补加。

#### 与 `MX5050L` 的关系

`MX5050L` 没有输入欠压关断：`VIN` 工作范围 1–40V，它只在 `VIN − VOUT` 反向超过 `VSD(REV)`（−10mV 典型）时拉低 `GATE`，正向由 `VSD(REG)` 20mV 调节。适配器跌到 11.6V 时 `MX5050L` 仍处于导通态，比较器是这一工况下唯一的告警源。

#### `CMPOUT` 与第 5 脚：`0Ω` 跳线是功能选择器

`CMPOUT`（第 15 脚，开漏）经 `0Ω` 跳线接网络 `VAP`，该网络就是芯片第 5 脚 `OTG/VAP/FRS`。`10kΩ` 上拉到 `CHRG_VDDA` 是 `CMPOUT` 的上拉；跳线装上时第 5 脚借用它。`NX7002BKWX` 漏极接同一节点、源极接 `GND`、栅极经 16P 第 5 触点接面板 `GPIO2`。

> 网络名叫 `VAP`，但按 §2.9a 的结论，`OTG_VAP_MODE = 1b`（复位值）时这个脚控的是 `OTG`/`FRS`，与 `VAP` 无关。下文保留 `VAP` 作为网络名，功能一律按第 5 脚表述。

`0Ω` 跳线选择第 5 脚由谁控制，两种配置互斥：

|  | 配置甲（比较器驱动） | 配置乙（MCU 驱动） |
| --- | --- | --- |
| `0Ω` 跳线 | 装 | 不装 |
| `NX7002BKWX` | 不装 | 装 |
| `VAP` 上拉 | 10kΩ → `CHRG_VDDA`，经 `0Ω` 跳线 | 另加 10kΩ → `3V3` |
| 请求条件 | `VIN` 座消失、`CMPOUT` 释放 | `GPIO2` 低、`NX7002BKWX` 截止 |
| `CMP_POL` | **`0b`**（复位值） | **`1b`** |
| `PP_COMP` | **`0b`**（复位值） | **`1b`** |
| `EN_CMP_LATCH` | `0b` | 按需 |
| 回差 | 内部 100mV | 需外接 `CMPIN`–`CMPOUT` 电阻 |

配置甲的极性是关键：`CMP_POL = 0b` 时 `CMPIN` 高于阈值 → `CMPOUT` 低 → 第 5 脚低。「`VIN` 座在场就不请求」正好对应这一极性。若改成 `1b`，第 5 脚会变成「适配器在场为高、拔出即低」，而普通 `OTG` 只在 `VBUS < 3.2V` 时启动，结果反向供电永不启动。

配置甲下 `PP_COMP` 必须保持 `0b`。`PROCHOT` 固定由 `CMPOUT` 的 `HIGH → LOW` 沿触发，而 `CMP_POL = 0b` 时该沿就是上电或插入适配器，置 `1b` 会让每次插适配器都发一次误告警。

配置甲下引脚由 `CMPOUT` 驱动，不是寄存器控制。引脚说明的 FRS 触发条件正是「**在正向运行中**将该脚拉高」，而 `VIN` 座拔出时 `VBUS` 仍被 1707µF 维持、充电器仍处于正向运行，所以这个上升沿刚好落在 `FRS` 的合法窗口内。这是配置甲对 `FRS` 有利的一面。

代价是配置甲**无法区分 `VBUS` 座上是什么**：`CMPIN` 的分压只取自 `VIN`。拔掉 `VIN` 座时，`VBUS` 座上空载、带负载、还是插着适配器，`CMPOUT` 都给出同一个上升沿。

这在**模式 2** 下无影响：`VBUS` 座只接负载，`VIN` 座拔掉就该反向供电。在**模式 1** 下有真实后果，且不属违规：模式 1 允许只插 `VBUS` 座（“`VIN` 或 `VBUS` 输入”）。此时 `CMPIN = 0`、`CMPOUT` 恒高，第 5 脚从上电起就是高，而 `VBUS` 有适配器电压。出厂状态（`OTGVoltage` 5.0V、两个使能位 `0b`）无害；风险在写完寄存器之后，`OTG` 与 `FRS` 两条路径的触发条件与后果不同，见上文两条与 `REVIEW.md` P-2。

因此**模式 1 的固件必须把 `EN_FRS`、`EN_OTG` 写死为 `0b`**，并且**不写 `OTGVoltage`**：模式 1 的输出是 `VOUT`（`VSYS` 经 5mΩ），拔掉 `VIN` 座后由 `BATFET` 供 `VSYS`，不需要反向供电。两个使能位是模式常量，不是运行期状态：模式 1 写 `0b/0b`，模式 2 写 `1b/1b`。`OTGVoltage` 不写是第二道防线：5V 复位值远低于任何适配器，即使 `EN_OTG` 被误置 `1b`，顶多把外露输入座带到 5V，而不是适配器电压。

两种配置的装配与寄存器必须成套锁定。

`EN_PROCHOT_LPWR`（REG0x31 第 6 位）**保持复位值 `0b`**。该位用于电池单独供电时的低功耗 `PROCHOT`，阈值固定 1.2V 且监测对象是系统电压；本设计监测 `VIN`，电池供电时 `VIN = 0`、`CMPIN` 恒低于阈值，若置 `1b` 会使 `PROCHOT` 常态拉低。

#### 告警的传递形式

`PROCHOT` 不是电平告警。触发后只输出一个最小宽度由 `PROCHOT_WIDTH` 决定的低脉冲，事件仍在则持续延长（§8.3.20）。适配器欠压被 `MX5050L` 或下游电源吸收后 `CMPIN` 会回升，脉冲随之结束。所以前面板必须能捕获短脉冲：

- `PROCHOT_WIDTH`（REG0x22 第 5:4 位）复位 `11b` = 10ms，已是最长档，无需改。
- `PROCHOT` 经 `INT` 到 `GPIO33`。面板已在 `4.7kΩ` 排阻上拉到 `3V3`，可作边沿触发中断。10ms 脉冲对 GPIO 中断足够。
- 若需要固件事后判定，`EN_CMP_LATCH`（REG0x00 第 7 位）置 `1b` 可把 `CMPOUT` 锁在低态，引脚保持低直到主机翻转该位。该位复位 `0b`。`STAT_COMP`（REG0x22 第 6 位）本身在触发后即锁存到主机读取为止，与 `EN_CMP_LATCH` 无关，两个机制不要混淆。**配置甲下不得使用该位**：`CMPOUT` 同时是第 5 脚（`OTG`/`FRS` 使能）的唯一驱动源，锁低即永久禁止反向供电。
- 另一条路是 `EN_PROCHOT_EXT`（REG0x22 第 6 位）置 `1b`，让 `PROCHOT` 一直保持低直到主机写 `PROCHOT_CLEAR`（第 3 位）清零。这条路不需要 `EN_CMP_LATCH`。

`CMPIN` 节点无对地电容，分压源阻抗 $130k \parallel 15k \approx 13.5\,k\Omega$。`ADCCMPIN`（REG0x2A，LSB 12mV，折合 `VIN` 116mV/LSB，满量程 29.6V）读数会带开关噪声，但不影响比较器判定。

### 2.9a 掉电不跌落：`FRS` 是机制，1707µF 是缓冲

目标是「`VIN` 座掉电时，`VBUS` 座上的负载看不到跌落」。要做成这件事，充电器必须在 `VBUS` 电容的电压跌到负载下限之前，从正向（sink）翻成反向（source）。这颗芯片上干这件事的**只有 `FRS`**：§8.3.3 原文即「quickly swaps from power sink role to power source role … without dropping VBUS voltage」。

但 `FRS` 本身**不保证零跌落**，零跌落得靠配套条件：`VBUS` 必须已有足够的储能撑过切换，且目标电压不低于切换前电压。后者是本板最容易漏掉的一环，见 §「不跌落的三条」。

本板第一个条件天然满足：1707µF 在 2A 负载下每毫秒跌 1.17V，切换窗口是百微秒级（§「时间预算」）。

`OTG` 是**变换器工作模式**（电池 → `VBUS`），不是 USB 协议层：输出由 `OTGVoltage`（3–24V，8mV 步进）与 `OTGCurrent`（100mA 步进）设定（§8.3.9），不需要 CC/PD/身份识别，`DC112-2.0-T` 这种 DC 座一样能用。`FRS` 切换完成后的稳态就是 `OTG` 模式，两者不冲突：用 `FRS` 触发，用 `OTG` 的电压/限流设定稳态输出。

`OTG/VAP/FRS` 是同一个引脚，由 `OTG_VAP_MODE`（REG0x34 第 5 位）决定它控制谁：

| `OTG_VAP_MODE` | 引脚为高 + 哪个位 | 行为 |
| --- | --- | --- |
| `1b`（复位） | `EN_OTG`（REG0x35 第 4 位） | 普通 `OTG`：等 `VBUS < VVBUS_CONVENZ` 再软启动 |
| `1b` | `EN_FRS`（REG0x3E 第 0 位），且须在正向运行时已为高 | `FRS`：从正向直接切到 `OTG`，`VBUS` 不掉 |
| `0b` | 无附加位，引脚直接 EN/DIS | `VAP`：`VBUS` 电容储能，`VSYS` 塌陷时放回 `VSYS`。`EN_VBUS_VAP`（REG0x34 第 6 位）只用于未公开的模式 2/3，不是本行的前提 |

三者不是并列的三个功能，是**一个引脚 + 两个寄存器位**的组合。前两行都是能量从电池流向 `VBUS`（对外供电）：`FRS` 只是换了一个更快的触发入口。只有第三行方向相反。

本板要的是**第一/第二行**（`OTG_VAP_MODE = 1b`，`FRS` 触发、`OTG` 稳态），不是第三行。理由见 §「为什么 `VAP` 不是这条路径」。

**`VAP` 与 `OTG`/`FRS` 不能同时由引脚使能**：`OTG_VAP_MODE` 只有一位，`0b` 时该脚控 `VAP`，`1b` 时控 `OTG`/`FRS`，非此即彼。如果两者都要，只能指望未公开的「VAP operation mode 2&3」（`EN_VBUS_VAP = 1b`），其寄存器语义手册未给。

**`EN_LWPWR` 前提**：低功耗模式（复位 `1b`）下 `REGN` 关闭，功率级无栅驱动，`OTG`/`FRS` 都不工作；`REGN` 同时是配置甲第 5 脚上拉的电源。任何反向供电前必须先写 `EN_LWPWR = 0b`（性能模式，`REGN` 开启）。代价是仅电池静态电流从低功耗的 22µA（典型，`EN_PROCHOT_LPWR = 0b`）跳到 **880µA**（典型，性能模式、`REGN` 开、`PSYS` 禁用；`Table 7.5`）。若希望「永远保持反向供电可用」，这 880µA 就是常驻开销：约 21mAh/天，占 4Ah 电池的 0.5%/天（按 880µA 算术得出）。

**`EN_OTG_BIGCAP` 前提**：1707µF 是 `EN_OTG_BIGCAP`（REG0x35 第 0 位）判据「33µF」的 52 倍。该位只声明「补偿大于 33µF 的 `VBUS` 有效电容」，复位 `0b` 按小电容整定。只要走 `OTG`（含 `FRS` 的稳态）就必须置 `1b`，且 52 倍本身无手册数据，只能实测（`REVIEW.md` P-1）。

#### 不跌落的三条：`FRS`、预偏置、1707µF

要保证「不明显跌落」靠三件事：选 `FRS`（不是 `VAP`）、把设定值预偏置到适配器电压之上、用 1707µF 撑过切换。缺任一条都不成立，下面逐条给数。

TI 在 E2E 上把这个机理讲得很清楚（答主 `Angelo Zhang87`，原帖是 12V 非 USB 应用，工况与本板同类）：

> for FRS, VBUS is initially present, and the converter is already switching. The adapter is then unplugged from VBUS, so FRS activates and quickly swaps the converter from forward mode to OTG mode. **If VBUS > VOTG at the beginning, then the converter shuts down and waits for VBUS to drop down to VOTG.** Once this happens, the converter resumes switching in order to maintain VBUS at VOTG. This happens very quickly (typically in the hundreds of us, although the exact time depends on how long VBUS takes to drop down to VOTG).

即：`FRS` **不会把 `VBUS` 抬到目标值**，它只在 `VBUS` 跌到 `OTGVoltage` 时才接手。跌落因此是两项之和：

$$\Delta V = \max\left(0,\; V_{BUS} - V_{OTG,act}\right) + \frac{I_{load}\, t_{handover}}{C}$$

第一项是电平差（等待分支），第二项是切换期间的放电。两项都可算，只有 `t_handover` 不可算——手册不给。

`V_{OTG,act}` 不等于写入值。`VOTG_REG_ACC`（§7.5）只给了三个标定点：`0x2CEC`=23.00V 与 `0x1770`=12.00V 均 **±2%**，`0x09C4`=5.00V 给 **−4%/+3.5%**。20V 在 12V 与 23V 之间，按 ±2% 计是合理外推，但手册没有 20V 这一行。取 ±2% 时 20V 是 ±0.4V，比 `ADCVBUS` 的 96mV 量化大四倍，是误差预算的主项。适配器公差不必计入——重算依据是 `ADCVBUS` 实测节点，适配器公差已被吸收。

于是设定值有两种取法，取舍只在「允许往下掉 2%」还是「允许往上抬 4%」：

| `OTGVoltage` 设定（20V 适配器） | 接管后的实际值 | 跌落 | 上抬 |
| --- | --- | --- | --- |
| `= ADCVBUS` | 19.50–20.51V | 0–0.50V，且最坏要先等 `VBUS` 跌满 0.50V（$0.50\text{V}\cdot C/I$） | ≤0.51V |
| `= 1.02 × ADCVBUS + 96mV` | 19.98–20.91V | ≤20mV（残余量化） | ≤0.91V |

两个取法的输入都是 `ADCVBUS` 的实测读数（LSB 96mV、手册未给绝对精度），不是适配器的标称值。

要「保证不跌落」就取第二行：先用 +2% 抵掉 `VOTG` 的负偏，再用 96mV 盖住 `ADCVBUS` 的量化。手册未规定 `ADCVBUS` 的舍入方向，按最坏的截断（向下取整）算：设真实 `VBUS = V`，读数 `R ≥ V − 96mV`，写入值再截断到 8mV 网格（损 ≤8mV），最低实际值是 $0.98\,(1.02(V-96\text{mV}) + 96\text{mV} - 8\text{mV}) = 0.98\,(1.02V - 9.9\text{mV})$。20V 适配器代得 19.982V，即残余跌落 ≤**20mV**。最高点按读数与写入都向上取整、`VOTG` 也取正偏算：$1.02\,(1.02V + 104\text{mV})$，20V 适配器对应 20.91V（+4.6%）。这条规则把「可能先跌 0.5V 再等」换成「最多跌 20mV、上抬 4.6%」，方向单一，可验收。

`ADCVBUS` 是监控级 ADC，手册只给满量程与 LSB（0–24.48V，96mV），没给绝对精度；因此 +96mV 只抵住了量化，抵不住系统性偏置。实测若发现读数偏低，按实测差值加固定的 `OTGVoltage` 补偿——这是校准，不是余量。

**代价与边界**：上抬是持续值，不是瞬态，所以 `1.02 × V_set` 必须落在器件额定内。`SMBJ22A` 的 `VWM` 是 22V（`VBR` 24.4–26.9V，`V_CL` 35.5V@16.9A），`PB25V820M8X15` 是 25V。20V 适配器 → 20.91V；设定值钳在 21.0V 后，最坏稳态 21.42V，对 `VWM` 余 0.58V、对电解余 3.6V。钳位同时定义了不跌落包络：设定值不再跟随，适配器超过 20.49V 时 `V_set` 被钳住而低于 `1.02 × V_adapter`，跌落重新出现。因此本板的包络是**适配器 ≤20.49V、`OTGVoltage` 钳在 21.0V**（对应 OTG 稳态上限 21.42V）。`OTGVoltage` 寄存器的 24V 上限在本板不可用：24V 设定配 +2% 得 24.48V，高于 `VWM` 2.48V，且只剩 0.52V 到电解的 25V 额定。

它**不能**解决「往带电的 `VBUS` 座插一个更低电压的适配器」：`ADCVBUS` 读到的是插入前的 `VBUS`，插入后 `VOTG` 仍是旧值，压差就落在适配器上。这一限制见 §「`FRS` 在本板上的三个真实约束」后的工况表。

第二项只能实测。`C = 1707µF`：

| `I_load` | `t_handover = 100µs` | 300µs | 1ms |
| --- | --- | --- | --- |
| 0.5A | 29mV | 88mV | 0.29V |
| 1A | 59mV | 176mV | 0.59V |
| 2A | 117mV | 352mV | 1.17V |
| 3A | 176mV | 528mV | 1.76V |

手册没有 `t_handover` 的数值，§8.3.3 只写「quickly … without dropping VBUS voltage」并要求「contact factory」。唯一的 FRS 波形（图 9-21）工况是 `VBUS = 20V`、`VOTG = 5V`、负载在 `VSYS`（`ISYS = 5A`）——`VBUS` 上没有负载，电容不会放电，所以那张图只证明角色切换，不证明本节要的指标。**指标只能按上表实测。**

**固件顺序**（与 §5.1 的寄存器清单一致）：

1. 正向运行、`VIN` 座在位时先写 `EN_LWPWR = 0b`。低功耗下 ADC 不可用（`EN_LWPWR` 位说明「ADC is not available in Low Power Mode」），不先退出低功耗，下一步读到的是无效值。
2. 置 `EN_ADC_VBUS = 1b`，用 `ADC_START = 1b` 做单次转换（只开这一路约 25ms），读 `ADCVBUS`（REG0x27，LSB 96mV）。
3. `OTGVoltage = min(1.02 × ADCVBUS + 96mV, 21.0V)`，按 8mV LSB 向下取整，写入。
4. 写 `EN_OTG_BIGCAP = 1b`、`EN_FRS = 1b`、`OTG_VAP_MODE = 1b`（引脚此时为低，满足 TI 的「先低后高」时序）。
5. 适配器重新插入（`CHRG_OK` 上升沿或 `PP_ACOK`）后重跑 2–4。`1s` 的 `ADC_CONV` 连续模式只作兜底，不能代替插拔事件后的重算：换一个更高电压的适配器时，旧值会让 `VBUS` 先跌到旧值再接手。

**验收**：`VBUS` 座接 2A 电子负载，示波器 DC 耦合、20ms 窗口测 `VBUS` 座，先记拔除前的稳态（即适配器电压），拔 `VIN` 座，记录最低点、恢复时间与 `t_handover`。判据：跌落 ≤0.35V（预偏置已占 20mV，余给 `t_handover` 的是 330mV，2A 下等价于 **`t_handover` ≤282µs**），且接管后稳态 ≤21.42V。用差值而不是绝对值，是因为预偏置后稳态就在 19.98–20.91V，绝对值判据同时会把「适配器本身偏低」误判成失败。超标只能加 `VBUS` 电容、降 `OTGCurrent` 或降负载，`OTGVoltage` 已无余量。

#### 配置甲恰好就是 TI 要求的时序

手册没写清的两点，TI 在同一个 E2E 帖里答了（答主 `Angelo Zhang87`）：

> If EN_FRS = 1 and the adapter is removed, and then the OTG/VAP/FRS pin is pulled high, then the EN_OTG bit is set to 1 automatically, and the converter begins switching in OTG mode.
>
> For FRS, please follow this sequence of steps **every time** you switch roles from forward mode to OTG mode. In other words, please pull the OTG/VAP/FRS pin **low**, then set the OTG_VAP_MODE and EN_FRS bits appropriately, and finally pull the OTG/VAP/FRS pin **high** again when you wish to re-enable FRS next time.

这两句把悬而未决的问题全部结案：

| 问题 | TI 答复 | 对本板的意义 |
| --- | --- | --- |
| `EN_FRS = 1` 时还要不要 `EN_OTG` | **不要**，芯片自己置 `EN_OTG` | 清单里 `EN_OTG` 对 `FRS` 方案可写可不写 |
| 触发是边沿还是电平 | **每次都要先低后高** | 引脚必须能回到低电平才能重新武装 |
| `OTG_VAP_MODE`/`EN_FRS` 何时写 | 必须在引脚为**低**时写 | 固件在正向运行时写，那时引脚正好低 |
| 时序精度 | 百微秒级，取决于 `VBUS` 跌到 `VOTG` 的时长 | 预偏置下等待分支不出现，剩下的是变换器自身的模式切换，仍按 §「不跌落的三条」的 $I\,t/C$ 实测 |

配置甲（`CMPOUT` 经 `0Ω` 跳线直驱第 5 脚）**天然满足这套时序，不需要固件参与**：

| 事件 | 第 5 脚 | 是否满足 TI 要求 |
| --- | --- | --- |
| `VIN` 座插着、正向运行 | `CMPOUT` 低（`CMP_POL = 0b`） | 满足「先低」；固件此时写 `OTG_VAP_MODE`/`EN_FRS` |
| `VIN` 座被拔 | `CMPOUT` 释放 → 上升沿，`VBUS` 仍被 1707µF 维持 | 满足「再高」，且处于正向运行 |
| `VIN` 座插回 | `CMPOUT` 拉低 | 自动重新武装，下一次拔电又能触发 |

即：**配置甲的硬件穷举了「先低后高」的循环，比软件方案更可靠。** 这是本文之前误判为「语义未定」的那一条，实际上是设计上最巧的一处。

#### `FRS` 在本板上的三个真实约束

1. **时序数据仍不公开**。手册只给「百微秒级」这个量级（TI 原话「typically in the hundreds of us」），没给最大值、没给负载条件。拿它当产品指标前仍需实测。
2. **`FRS` 不能代替 `OTG` 起动转换器**。引脚说明的原话是「enable FRS mode **in forward operation**」——`FRS` 的起点必须是正向运行。设备从未接过 `VIN` 座（出厂后一直靠电池，或适配器一直插在 `VBUS` 座）时，没有正向运行可切，必须靠普通 `OTG`（§8.3.9）。两种工况共存，所以 `EN_OTG` 仍建议 `1b`（TI 说 FRS 会自动置位，但显式置位不影响正向行为）。
3. **`VBUS` 座无反向阻断、无在位检测**。`VIN` 座路径有 `MX5050L` + 背靠背 `NCEP3065QU`，反向自动关断；`VBUS` 座只有 `SMBJ22A`（TVS），直连 `VBUS`。而本板唯一的存在信号是 `CMPIN`，它取自 `VIN`、只看得见 `VIN` 座。所以第 5 脚为高只能表达「`VIN` 座不在」。

`VBUS` 座的功能由模式决定：模式 1 是输入、模式 2 是输出。两个输出方向都无反向阻断（`VBUS` 座只挂 `SMBJ22A`，`VOUT` 座经 `5mΩ` 输出采样电阻直抵 `VSYS`），只有 `VIN` 座有 `MX5050L` + 背靠背 `NCEP3065QU`。所以防错不能靠连接器（`VBUS` 座必须两种角色共用），只能靠模式锁定，见 §「接口防错」。

**模式 2**（`VIN` 输入、`VBUS` 输出）的实际行为。`FRS` 的全部判决落在「`VBUS` 相对 `VOTG`」上：

| `VIN` 座 | `VBUS` 座（负载） | 第 5 脚 | `VBUS` 与 `VOTG` | 实际发生的 |
| --- | --- | --- | --- | --- |
| 在 | 任意 | 低 | — | 正向充电/直通，`FRS` 不触发 |
| 不在 | 空载 | 高 | `VBUS = 0 < VOTG` | 没有正向运行可切，`FRS` 不成立；普通 `OTG` 15ms 后启动（§8.3.9） |
| 不在（刚拔） | 负载 | 高（上升沿） | 预偏置下 `VBUS < VOTG` | `FRS` 的正经用途：不经过等待分支，跌落只剩 $I\,t/C$ |

三行全部安全。

**模式 1**（`VIN` 或 `VBUS` 输入、`VOUT` 输出）要额外注意「只插 `VBUS` 座」这一行，它是合法接法且 `CMPOUT` 恒高。模式 1 的处置是把 `EN_FRS`/`EN_OTG` 写死为 `0b` 且不写 `OTGVoltage`（输出在 `VOUT`，不需要反向供电），见 §2.9 与 `REVIEW.md` P-2。

模式 2 下往 `VBUS` 座插适配器属违规使用（`VBUS` 座在该模式下是输出），硬件无隔离，后果落在设备侧。

但配置甲**不是「无固件」方案**。它省掉的只是「谁来拉这根线」，仍要求固件写 `EN_LWPWR = 0b`、`OTGVoltage`（预偏置）、`OTGCurrent`、`EN_FRS = 1b`、`EN_OTG_BIGCAP = 1b`。上电复位后 `EN_LWPWR = 1b` → `REGN` 关闭 → `10kΩ` 上拉的上拉源 `CHRG_VDDA` 不存在，第 5 脚即使被 `CMPOUT` 释放也抬不起来。所以出厂未写寄存器时，两个方案都不反向供电。

**网名遗留**：配置乙的控制网络在网表里叫 `VAP_CTL`，实际驱动的是 `OTG/VAP/FRS` 引脚。按本节结论，`VAP` 既不对外供电、也不能与 `FRS` 同时由引脚使能，所以 `VAP_CTL` 这个名字只在「用 `VAP` 做 `VSYS` 尖峰缓冲」的方案下才准确；走 `OTG`/`FRS` 时应理解为 `OTG_CTL`。改名要动三块板的网表与 `DESIGN.md` 的连接器表，暂不动，但在固件与测试文档里必须按实际功能称呼它。

#### 时间预算：1707µF 在这条路径上是资产

`FRS` 期间 `VBUS` 的压降速率就是 $dV/dt = I/C$。$C = 1707\,\mu F$，所以**每安培 0.586 V/ms**：

| `VBUS` 座负载电流 | 跌 1V | 20V → 12V | 20V → 5V |
| --- | --- | --- | --- |
| 0.5A | 3.4ms | 27ms | 51ms |
| 1A | 1.7ms | 13.7ms | 25.6ms |
| 2A | 0.85ms | 6.8ms | 12.8ms |
| 3A | 0.57ms | 4.6ms | 8.5ms |

USB-PD 给 `FRS` 规定的角色切换窗口是百微秒量级（具体值以 PD 规范为准，`BQ25730` 手册不给）。即使按 2A、要求 `VBUS` 不低于 12V，也有 6.8ms 预算；把 `t_handover` 按 1ms 算也还有 6.8 倍。**所以「不跌落」在能量上是成立的**，1707µF 在这条路径上是余量的来源，不是拖累。

这张表只回答「会不会跌到负载下限以下」。真正决定跌落深度的是 §「不跌落的三条」里的 $I\,t/C$，两者不要混用。

若负载不挂在 `VBUS` 座（例如正常 UPS 工况，负载在 `VSYS`/`VOUT` 座），`VBUS` 就没有放电通路，只剩漏电与芯片自身偏置，`FRS` 窗口实际上是无限的。

反过来说，**只有「`VBUS` 座空载时想主动让 `VBUS` 座出电」这个场景**才需要等电容放电，见 §「`OTG` 入口门槛」；它与「不跌落」是两件事，不要混。

#### `OTG` 入口门槛（仅普通 `OTG`，与 `FRS` 无关）

§8.3.9 的使能步骤第一条即「`VBUS` is below `VVBUS_CONVENZ`」（2.9/3.2/3.5V，下降沿）。`VBUS` 高于该值时转换器不启动，等它跌下去再升压。本板 `VBUS` 侧 1707µF，$C\,dV/dt$ 得：

| `VBUS` 座侧放电电流 | 20V → 3.2V 所需时间 |
| --- | --- |
| 1A | 29ms |
| 100mA | 287ms |
| 10mA | 2.9s |
| 0.33mA（电解漏电上限） | 87s |

空载那行只有量级意义：`0.01CV` 是上限值，实际漏电常低一个数量级，对应数分钟到十余分钟。

`FRS` 与 `VVBUS_CONVENZ` 的关系已由 TI 说清：`FRS` **不是**绕过这道门槛，而是在 `VBUS` 跌到 `VOTG` 时由正向直接接手（「shuts down and waits … Once this happens, the converter resumes switching」）。本质上两者共用同一个「`VBUS` 必须低于目标值」的前提，只是 `FRS` 不需等到 3.2V。**只有 `OTGVoltage` 不低于适配器电压时，`FRS` 才真无缝**；20V 输入配 5V 输出仍是「先掉到 5V 再说」。

因此普通 `OTG`（等 3.2V）和 `FRS`（等 `VOTG`）共用同一个判决条件：**`VBUS` 低于目标**。当 `VOTG` 预偏置到 `VBUS` 之上时，条件在拔除瞬间即已成立，`FRS` 不必等电容放电；若 `VOTG` 停在复位值 5.0V 而适配器是 20V，则 `VBUS > VOTG`，`FRS` 要等 `VBUS` 跌到 5V 才接手——对 12V 以上的负载已经是致命跌落。本板靠模式锁定保证输入只来自 `VIN` 座或 `VBUS` 座，所以这一情形只剩「固件没按 `ADCVBUS` 重算」一种成因。

**不要用常接泄放电阻「加速」**：配置甲看不到 `VBUS` 座是否在位，泄放会在适配器供电、`VBUS` 座正常带载时持续白耗电。而且它只在「`VBUS` 座空载且想让输出出错」时才有意义，而那个场景本来就应该靠 `OTG` 直接软启动，不需要把电容放干。

**手册文字矛盾**：`IN_VAP`（REG0x21 第 5 位）的说明写「`0x32[5] = 0` 启用 `VAP`、`0x32[5] = 1` 禁用」。但 `0x32` 第 5 位是 `Q2_OCP`（`SW2` 上管的过流阈值），与 `VAP` 无关；`0x34` 第 5 位才是 `OTG_VAP_MODE`。按上下文，该句指的应是 `OTG_VAP_MODE`，写作 `0x32` 是笔误。启用 `OTG` 模式时 `OTG_VAP_MODE = 1b`，与「禁用 `VAP`」的表述一致。

#### 为什么 `VAP` 不是这条路径

`VAP` 的全名是 **Vmin Active Protection**，Intel 的 `VSYS` 最低电压保护特性，不是「掉电保持」特性。`BQ25720`（`BQ25730` 删掉了这段正文，但引脚与寄存器沿用）§9.3.2 把前提写得很死：

> **When only a battery powers the system and no external load is connected to the USB OTG port**, the BQ25720 provides the Vmin Active Protection (VAP) feature. In VAP operation, the BQ25720 first charges up the voltage of the input decoupling capacitors at VBUS to store a certain amount of energy. During the system peak power spike … The energy stored in the input capacitors will supplement the system, to prevent the system voltage from dropping below the minimum system voltage … highly recommended by Intel for the platforms with a **1S~2S** battery.

这段定义里有三个前提在 4S 本板上都不成立（无外部负载、`VSYS` 尖峰、1S~2S），所以 `VAP` 压根不是为这个场景设计的。但这不代表本板没有 `VSYS` 跌落风险：

| 风险 | 现象 | 对应机制 |
| --- | --- | --- |
| 适配器消失 | `VBUS` 掉，`VBUS` 座侧负载失电 | `FRS` + 预偏置 `OTGVoltage` |
| 电池内阻/走线压降 | `VSYS` 在尖峰负载下跌破 `VSYS_MIN` 12.3V，面板复位 | `VAP`（如果 4S 不在设计区间） |

第二个风险在本板是真实的：4S 电池、`VSYS_MIN` 12.3V，而 `PACK+` 在主电流路径上还串了保护板的 `NCEP3065QU` 对管和 1mΩ 采样电阻。重载时 `VSYS` 被拉低到 12.3V 并非不可能。

但 `VAP` 在 4S 下仍不能用：手册给的 `VSYS_TH1` 阈值范围是 3.2–9.5V（`Table 8-35`），最高 9.5V，够不到 12.3V。也就是说即使 `OTG_VAP_MODE = 0b` 开 `VAP`，触发点也永远低于 `VSYS_MIN`——系统早复位了。**这才是 `VAP` 在本板不可用的硬理由，不是能量方向。**

若产品真需要 `VSYS` 尖峰支撑，正确做法是在 `VSYS` 上加大电容或用更大电流的电池，而不是指望 `VAP`。

`VAP` 若能用，可释放的能量（仅作参考）：

| `VBUS` 充电电压 | 放到 3.2V 可释放能量 $\tfrac12 C(V_1^2-V_2^2)$ | 6W 尖峰可撑 | 24W 尖峰可撑 |
| --- | --- | --- | --- |
| 20V | 0.333J | 55ms | 14ms |
| 16.8V（4S 满充） | 0.232J | 39ms | 10ms |
| 12V | 0.114J | 19ms | 4.8ms |

这个量级对「`VSYS` 被 CPU 尖峰拉低」有用，对「`VBUS` 座要出电」无用——因为能量方向反了。而且它还要求固件把 `VBUS` 预充到某个电压，而这个**设定值在 `BQ25730` 手册里没有公布**：手册只给 `VSYS_TH1`（触发门槛）与 `VBUS_VAP_TH`（放电时的 `PROCHOT` 门槛），没有输出电压寄存器、没有限流寄存器；`BQ25720` 也只写「programmable voltage level」并注明「Please contact factory」。另有两个信号说明这只是振荡器级特性：`STAT_VAP_FAIL`（连续 7 次充 `VBUS` 失败即退出并锁存）、`STAT_EXIT_VAP`（退出时拉低 `PROCHOT`）。

**若你要的确实是「`VBUS` 不跌落、尽快切出」，那就是 `FRS` + `OTG`，不是 `VAP`。** 具体写法：

- `OTG_VAP_MODE = 1b`（复位值，即选 `OTG`/`FRS`，放弃 `VAP`）；
- `EN_FRS = 1b`（REG0x3E[0]），且引脚在正向运行时已为高；
- `OTGVoltage` = 目标电压（复位 `0x09C4` = **5.0V**，不是 20V）；
- `OTGCurrent`（REG0x09 第 6:0 位）设定限流，LSB 100mA。复位值 `0x3C` = **6.0A**；5mΩ 采样下该域上限 12.7A；
- `EN_OTG_BIGCAP = 1b`，`EN_LWPWR = 0b`。

若 `VBUS` 座空载、需要「主动出电」而不在乎切换时间，则用普通 `OTG`（`EN_OTG = 1b`，等 `VBUS` 跌到 `VVBUS_CONVENZ`）；这条路径的延时见上一节。

**二选一不可避免**：`OTG_VAP_MODE` 只一位。要「掉电不跌落」就 `1b`（放弃 `VAP` 尖峰缓冲）；要 `VAP` 就 `0b`（放弃 `FRS` 与对外供电）。本产品的目标是前者。

### 2.10 `REGN` 与 `VDDA`

`REGN`（第 28 脚）经 `10Ω` 到 `VDDA`（第 7 脚）。`REGN` 侧 `2.2µF`、`VDDA` 侧 `1µF`。

`VDDA` 同时供给：`CELL_BATPRESZ` 分压、`ILIM_HIZ` 分压、`CMPOUT` 上拉。

注意 `INA226AIDGSR` 的 `VS+`（第 6 脚）接的是前面板经 16P 送来的 `3V3`，不是 `VDDA`。也就是说 `BQ25730RSNR` 处于低功耗、`REGN` 关闭时，`INA226` 仍由 `3V3` 供电可读。

---

## 三、功率级

| 器件 | 数量 | 位置 |
| --- | --- | --- |
| `NCEP40T13GU` | 4 | 两枚为 `SW1` 半桥，两枚为 `SW2` 半桥 |
| `SRP1265A-4R7M` | 1 | `SW1` ↔ `SW2`，4.7µH |
| `CL05B473KB5VPNC` | 2 | `BTST1`–`SW1`、`BTST2`–`SW2` 自举 |

`SW1` 半桥的高端漏极接 `$1N16`（输入采样后），`SW2` 半桥的高端漏极接 `VSYS`；`BATFET` 为 `NCE30P50G`，源在 `VSYS`、漏在 `$1N30`，栅由 `BATDRV#` 驱动。

---

## 四、`INA226AIDGSR` 输出监测

| 引脚 | 网络 | 说明 |
| --- | --- | --- |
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
| --- | --- | --- | --- | --- |
| `ChargeOption1`（0x31） | `RSNS_RAC`[3] | `1b`（5mΩ） | `1b` | 输入采样电阻为 5mΩ，与复位值一致 |
| `ChargeOption1`（0x31） | `RSNS_RSR`[2] | `1b`（5mΩ） | `1b` | 充电采样电阻为 5mΩ，与复位值一致 |
| `IIN_HOST`（0x0F/0x0E） | [6:0] | 见下注 | 按额定写 | 5mΩ：6.3A = `0x3F` |
| `ChargeOption0`（0x01） | `PWM_FREQ`[1] | `1b`（400kHz） | `1b` | 与 4.7µH + `COMP` 网络匹配 |
| `ChargeOption0`（0x01） | `IADPT_GAIN`[4] | `0b`（20×） | 按需 | 6.3A × 5mΩ × 20 = 630mV，未越 `VIADPT_CLAMP` 3.1V |
| `ChargeOption2`（0x32） | `ACX_OCP`[4] | `1b`（100mV） | 按需 | 5mΩ 时 20A 跳闸 |
| `ChargeOption2`（0x32） | `EN_EXTILIM`[7] | `1b` | 按需 | 置 `0b` 可绕开 `ILIM_HIZ` 的 `VDDA` 精度 |
| `ChargeOption1`（0x30） | `CMP_REF`[7] | `0b`（2.3V） | **`1b`** | 比较器阈值改 1.2V，`CMPIN` 分压才对应 11.6V 适配器欠压点；不写则为 22.23V |
| `ChargeOption1`（0x30） | `CMP_POL`[6] | `0b` | 甲 `0b` / 乙 **`1b`** | 甲靠此极性把「`VIN` 座在场」映射为第 5 脚低；乙靠它把欠压映射为 `PROCHOT` 下降沿 |
| `ChargeOption1`（0x30） | `CMP_DEG`[5:4] | `00b`（5µs） | 甲 `00b` / 乙 `01b` | 乙的下降沿即进入欠压，需 2ms 去抖；甲的下降沿是插入适配器，与请求无关 |
| `ChargeOption3`（0x35） | `CMP_EN`[2] | `1b` | `1b` | 比较器使能，与复位值一致 |
| `ProchotOption1`（0x38） | `PP_COMP`[6] | `0b` | 甲 `0b` / 乙 **`1b`** | 乙需要 `CMPOUT` 进 `PROCHOT` 作为告警出口；甲不得置位，否则每次插适配器都发误告警 |
| `ChargeOption0`（0x00） | `EN_LWPWR`[7] | `1b` | 甲 **`0b`**（常驻）/ 乙按需 | 甲靠 `REGN` 拉高第 5 脚并驱动 `OTG` 功率级，且手册明言插着适配器时不宜进低功耗，故常驻性能模式，代价 880µA（约 21mAh/天）。乙可回到低功耗，但反向供电（`OTG` 或 `FRS`）前必须先退，且 ADC 只在性能模式下可用 |
| `ChargeOption1`（0x31） | `EN_PROCHOT_LPWR`[6] | `0b` | `0b` | **保持复位值**：该通路阈值固定 1.2V，而电池供电时 `VIN=0`，置 `1b` 会使 `PROCHOT` 常态拉低 |
| `ChargeOption3`（0x35） | `EN_OTG_BIGCAP`[0] | `0b`（<33µF） | **`1b`** | `VBUS` 侧 1707µF，远超 33µF；反向供电前必须置位 |
| `ChargeOption3`（0x35） | `EN_OTG`[4] | `0b` | 模式 2 **`1b`**；模式 1 **`0b`** | 模式 2：TI 确认 `EN_FRS = 1b` 触发 `FRS` 时芯片会自动置 `EN_OTG`，显式置位保证冷启动时普通 `OTG` 仍可用。模式 1：`VBUS` 座是输入座，第 5 脚常高，该位置 `1b` 会在空载时把外露的输入座升压 |
| `ChargeOption3`（0x34） | `OTG_VAP_MODE`[5] | `1b` | 模式 2 与模式 1 都 `1b`；只有 `VAP` 方案 `0b` | 一位两用，方案互斥；`0b` 时该脚只控 `VAP`，不再控 `OTG`/`FRS`。模式 1 的引脚常高（`CMPOUT` 恒高），保持 `1b` 且 `EN_FRS = EN_OTG = 0b` 时该脚惰性；写 `0b` 反而把常高引脚变成 `VAP` 常开 |
| `ChargeOption3`（0x34） | `EN_VBUS_VAP`[6] | `0b` | 保持 `0b` | 只对未公开的 VAP 模式 2/3 有效；手册未说明它能否与 `EN_FRS` 并存，不能假定它是「同时开 `VAP` 与 `FRS`」的合法资格 |
| `Vmin Active Protection`（0x3E） | `EN_FRS`[0] | `0b` | 模式 2 **`1b`**；模式 1 **`0b`** | 模式 2：不写就永远走不到 `FRS`。必须在第 5 脚为**低**时写（TI E2E 明确）；`OTG` 运行期间不得改写（0→1 关断功率级约 200µs）；`EN_HIZ = 1b` 时必须保持 `0b`。模式 1：输出在 `VOUT`，不需要反向供电，置 `1b` 反而给「`VBUS` 座作输入」留下倒灌路径 |
| `ProchotOption0`（0x36） | `VSYS_TH1`[7:2] | `100000b`=6.4V | 不用改 | 只服务 `VAP`。本板不用 `VAP`（`VSYS_TH1` 上限 9.5V < `VSYS_MIN` 12.3V，开了也永不触发） |
| `OTGVoltage`（0x07/0x06） | [13:2] | `0x09C4`=**5.0V** | **`min(1.02 × ADCVBUS + 96mV, 21.0V)`** | 复位 5V 低于任何适配器，不写这一项就不会出问题，但也不会正确反向供电。`VOTG_REG_ACC` 为 ±2%，写入值 = 实测适配器电压时最低侧跌 0.4V（20V）；预偏置 +2% + 96mV 后残余跌落 ≤20mV。上抬上限 4.6%（20V → 20.91V），钳位后稳态 ≤21.42V。数字钳位 3–24V，越界写入被忽略 |
| `OTGCurrent`（0x09/0x08） | [6:0] | `0x3C`=6.0A | **按目标改写** | LSB 100mA，5mΩ 下上限 12.7A。复位 6A 在 20V 对应 120W，远超 `DC112-2.0-T` 与 4.7µH 的额定，必须按实际负载下压 |

`RSNS_RAC` 与 `RSNS_RSR` 必须各自与实际电阻一致（§8.3.5 原文：`RSNS_RAC and RSNS_RSR bit status have to be consistent with practical resistors used in the system`）。

**`ADCVBUS` 通路必须打开**：`EN_ADC_VBUS = 1b`（REG0x3A 第 6 位，复位 `0b`），转换用 `ADC_START = 1b` 单次（REG0x3B 第 6 位，只使能 `VBUS` 时约 25ms）或 `ADC_CONV = 1b` 连续（每秒一组）。不打开则 `OTGVoltage` 无法预置与微调，`FRS` 会在错误的电压上接手。

**`VSYS_TH1` 在本板无法设为有效值**：手册给的编码范围是 3.2–9.5V（`Table 8-35`，100mV 步进），本板 `VSYS_MIN` 复位 12.3V（4S）。最高档 9.5V 也低于 12.3V，所以 `VAP` 的触发点永远落在系统已复位之后。这是 `VAP` 在 4S 上不可用的硬边界。

**地址说明**：手册把 16 位寄存器拆成两个 8 位 I²C 地址，低字节地址小 1。`ChargeOption1` 是 0x30/0x31 —— `CMP_REF`、`CMP_POL`、`CMP_DEG`、`EN_PROCHOT_LPWR` 在 **0x30**（低字节），`RSNS_RAC`、`RSNS_RSR` 在 **0x31**（高字节）。`ChargeOption3` 是 0x34/0x35 —— `OTG_VAP_MODE` 在 **0x34**，`EN_OTG`、`CMP_EN` 在 **0x35**。写入时必须两字节分开寻址，不能按单地址处理。

**`IIN_HOST` 复位值的文档矛盾**：`§8.6.23` 标题写 `[reset = 2000h]`，Figure 8-38 写 `[reset = 4100h]`，`Table 8-52` 逐位却显示 bit5=`1b`、其余=`0b`，即 `0x20`。三者不一致。按 `0x20` 则 5mΩ 下为 3.2A、10mΩ 下为 3.25A，与正文“默认 3.2A / 3.25A”吻合，应以正文与逐位表为准。固件不要依赖复位值，上电后显式写入。

`IIN_HOST` 为 7 位，LSB 与分辨率随 `RSNS_RAC` 变化：5mΩ 时 100mA/LSB（上限 10A）、10mΩ 时 50mA/LSB（上限 6.35A）。

### 5.2 `INA226AIDGSR`

| 项 | 值 | 依据 |
| --- | --- | --- |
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
| --- | --- | --- | --- |
| `FPC-05F-16PH20` | 17、18 | 1–16 | `GND` |
| `ZX-MX1.25-3PLT` | 4、5 | 1–3 | `GND` |
| `HX PZ1.27-2x6P TP` | 无 | 1–12 全为触点 | — |
| `DC112-2.0-T` | 无 | 1、2 | — |

### 6.2 厂商声明内部无连接

| 器件 | 脚 |
| --- | --- |
| `NCEP3065QU` 源极 | 1、2、3 并联；栅 4；漏 5–9 并联 |
| `NCEP40T13GU` 源极 | 1、2、3 并联；栅 4；漏 5–8 并联 |

### 6.3 未使用引脚

| 器件 | 脚 | 状态 |
| --- | --- | --- |
| `BQ25730RSNR` | `PSYS`（第 10 脚） | 悬空 |
| `MX5050L` | `OFF`（第 3 脚） | 悬空，引脚表允许 |
| `INA226AIDGSR` | — | 无未用脚 |

---

## 七、本板连接器

| 器件 | 触点 | 用途 |
| --- | --- | --- |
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
