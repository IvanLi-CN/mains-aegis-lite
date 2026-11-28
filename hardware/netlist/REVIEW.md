# 三块板网表审查

| 网表 | 器件 | 引脚 | 网络 |
| --- | --- | --- | --- |
| `bms.enet` | 82 | 268 | 57 |
| `power.enet` | 74 | 276 | 44 |
| `panel.enet` | 77 | 379 | 66 |

网络数即 `designRule.netRule` 条目数（含 `$1N*` 自动网络，三份各 35/11/17 个）；空网络名引脚 4/2/36 个不计入。三份均无单引脚网络。

只记未关闭的缺陷。装配变体与固件配置是既定设计，见 `DESIGN-panel.md` §五、`DESIGN-power.md` §2.9、`DESIGN-bms.md` §2.10；待实测项见第三节。手册代号：`BQ40Z50`=SLUSCS4C、`BQ25730`=SLUSE65A、`BQ2961/2`=SLUSBU5V、`TPS62933`=SLUSEA4D、`NX7002BKWX`=Nexperia、`ESP32-S3`=乐鑫 v1.9、`MAX98357A`=ADI Rev.6、`HUSB305`=Hynetek、`ECMF02-2AMX6`=ST DocID17815 Rev 3、`FUET-5020`=福声 2018-08-28、`MX5050L`=无锡明芯 Rev 1.x。

---

# 一、电源板

## P-1 掉电不跌落：`FRS` 机制正确，缺 `EN_FRS`

- 事实：`VBUS` 上两只 820µF 电解、三只 22µF、一只 1µF，合计约 1707µF；`OTG/VAP/FRS` 脚被 `CMPOUT`（配置甲）或面板 `GPIO2`（配置乙）拉高，`OTG_VAP_MODE` 复位 `1b` 即 `OTG` 模式。
- 目标：`VIN` 座掉电时 `VBUS` 座不跌落、尽快切到反向供电。该芯片上对应的机制是 `FRS`（§8.3.3：「without dropping VBUS voltage」），稳态是 `OTG` 模式。
- 能量预算足够：`C = 1707µF` 下压降速率 0.586V/ms·A；2A 负载从 20V 跌到 12V 有 6.8ms，而 `FRS` 窗口是百微秒级，把 `t_handover` 按 1ms 算也还有 6.8 倍。1707µF 在这条路径上是资产。
- 机理已由 TI 确认（E2E 993746）：`FRS` 不会抬高 `VBUS`，它等 `VBUS` 跌到 `VOTG` 才接手。所以**跌落深度 = max(0, 适配器电压 − `VOTG` 实际值) + `I·t/C`**：前者靠把设定值预偏置到适配器电压之上压到量化残差（≤20mV），后者只能实测。
- 后果一：`VAP` 不是这条路径。`VAP` = Vmin Active Protection，是 Intel 的 `VSYS` 峰值支撑特性，前提是「仅电池供电、`OTG` 口无负载」，面向 1S~2S。且 `VSYS_TH1` 上限只到 9.5V，4S 的 `VSYS_MIN` 12.3V 够不到——即使开了也永不触发。`OTG_VAP_MODE` 只一位，选 `VAP` 还必须放弃 `FRS`。
- 后果二：`FRS` 的配置时序与边沿触发已由 TI 明确——「每次切换前先把引脚拉低、写寄存器、再拉高」，`EN_FRS = 1` 时芯片会自动置 `EN_OTG`。配置甲（`CMPOUT` 直驱）天然满足：`VIN` 座在位时引脚低（可写寄存器）、拔出时上升沿、插回时自动重新武装。**这一处硬件设计是对的，不需要改。**
- 后果三：当前寄存器清单没有 `EN_FRS` 一项，只有 `EN_OTG`。不写 `EN_FRS = 1b` 就永远走不到 `FRS`，只能靠普通 `OTG` 等 `VBUS` 跌到 3.2V——那就不是「不跌落」。
- 后果四：`OTGVoltage` 必须按 `ADCVBUS` 重算。复位值 `0x09C4` 是 **5.0V**（`[13:2]`×8mV），不是 20V：不重算时 `FRS` 会等 `VBUS` 从 20V 跌到 5V 才接手，普通 `OTG` 则把输出定在 5V。且要**预偏置**而不是相等：`VOTG_REG_ACC` 手册只给到 12V/23V 两个 ±2% 标定点（20V 按 ±2% 外推），20V 时是 ±0.4V，比 96mV 量化大四倍，取 `= ADCVBUS` 时最低侧仍会跌 0.4V。取 `min(1.02 × ADCVBUS + 96mV, 21.0V)` 可把第一项压到 ≤20mV，代价是稳态上抬最多 4.6%（20V → 20.91V）。
- 后果五：配置甲下 `VIN` 座不在就第 5 脚常高，普通 `OTG` 在 `VBUS < 3.2V` 时无条件启动，**`VBUS` 座空载也带电**。这是「`VBUS` 座作为带电输出座」的设计意图，不是缺陷。
- 后果六：`EN_OTG_BIGCAP`（REG0x35 b0）判据为 33µF，本板 52 倍；复位 `0b` 按小电容整定，置 `1b` 后也无 52 倍的验证数据。
- 后果七：配置甲要求 `EN_LWPWR = 0b` 常驻（`REGN` 关闭则 `10kΩ` 上拉的上拉源 `CHRG_VDDA` 不存在），静态电流 22µA → 880µA，约 21mAh/天。配置甲不是无固件方案。
- 处置：
  1. 寄存器（模式 2）：`EN_FRS = 1b`、`EN_OTG = 1b`、`OTG_VAP_MODE = 1b`、`EN_OTG_BIGCAP = 1b`、`EN_LWPWR = 0b`；`OTGVoltage = min(1.02 × ADCVBUS + 96mV, 21.0V)`，在适配器插入事件后重算（连续 `ADC_CONV` 只作兜底）；`OTGCurrent` 按 `DC112-2.0-T` 与 4.7µH 额定下压。
  2. 实测：拔 `VIN` 座时记录 `VBUS` 最低点与 `t_handover`、`CHRG_OK` 与 `IN_OTG` 状态、`VBUS` 座重载与空载两种工况。判据见 `DESIGN-power.md` §「不跌落的三条」：2A 负载下跌落 ≤0.35V，接管后稳态 ≤21.42V。

## P-2 模式 1 只插 `VBUS` 座时，`EN_FRS`/`EN_OTG` 必须为 `0b`

- 背景：本板有两个模式，固件只激活一个，且**每模式只允许一个输入、一个输出**。模式 1：输入二选一（`VIN` 座或 `VBUS` 座），输出 `VOUT` 座；模式 2：输入 `VIN` 座，输出 `VBUS` 座。模式在出厂锁定，运行期不变。
- 事实：`CMPIN` 的分压只取自 `VIN`，即只看得见 `VIN` 座。模式 1 若选 `VBUS` 座作输入，这是一种**完全合法**的接法，但 `CMPIN` 完全看不到它。
- 后果：只插 `VBUS` 座时 `CMPIN = 0`、`CMPOUT` 恒高，第 5 脚从上电起就是高，而 `VBUS` 上有适配器电压。出厂复位组合（`OTGVoltage` 5.0V、`EN_FRS`/`EN_OTG` 均 `0b`、`OTG_VAP_MODE` `1b`）惰性、无危险。危险在固件写完寄存器之后，两条路径分开看：`EN_OTG = 1b` 时启动还要求 `VBUS < 3.2V`（§8.3.9），插着适配器不动，但**拔除后**会把外露的输入座升到 `OTGVoltage`；`EN_FRS = 1b` 时手册只保证「正向运行中拉高」的边沿，常高引脚没有新边沿，是否按电平武装手册未写，若武装成功且 `OTGVoltage` 高于适配器，就会在适配器仍接着时把 `VBUS` 顶高并倒灌适配器。若再把 `OTG_VAP_MODE` 写成 `0b`，该脚变成 `VAP` 的 EN/DIS，常高即常开。
- 这与 P-1 的 `OTGVoltage` 要求不是一回事：那条只适用于模式 2（「预偏置」），模式 1 的防线是「两个使能位写死为 `0b` + 不碰 `OTGVoltage`」。
- 处置：模式 1 的固件启动序列：先写 `EN_FRS = 0b`、`EN_OTG = 0b`，并让 `OTG_VAP_MODE` **保持 `1b`**（复位值）——两个使能位为 `0b` 时该脚惰性，而 `OTG_VAP_MODE = 0b` 会把常高引脚改成 `VAP` 的常开使能。然后写 `EN_LWPWR = 0b`（理由与反向供电无关：低功耗模式是「仅电池」工况，手册明确写「not recommended to enable low power mode when adapter present」；插着适配器要充电就必须在性能模式，代价是 880µA 常驻）。模式 1 **不写 `OTGVoltage`**，也不要把它改掉：5V 复位值是第二道防线，即使 `EN_OTG` 被误置 `1b`，顶多把外露输入座带到 5V。模式 1 输出在 `VOUT`，不需要任何反向供电路径。
- 同时：`VOUT` 座/`VBUS` 座都无反向阻断（`VOUT` 座经 `5mΩ` 输出采样电阻直抵 `VSYS`，`VBUS` 座只挂 `SMBJ22A`），而 `VBUS` 座在模式 1 是输入、模式 2 是输出，所以**无法用连接器机械防错**。防错靠「固件只激活一个模式」+ 外壳标明当前模式；用户违反模式的损坏属违规使用，但硬件无隔离。
- 模式与第 5 脚配置（`0Ω` 跳线 / `NX7002BKWX`）、固件寄存器组合必须成套锁定，见 §3.2。

---

# 二、共通

## C-1 设计规则未导出

- 事实：三份网表的 `netClass`、`differentialPair`、`differentialPairGroups`、`equalLengthNetGroup` 均为空对象；`designRule.netRule` 覆盖全部网络但 `TrackPhysics` 全为 `null`；`trackPhysics` 只给铜厚与线宽（默认 0.254mm），无间距。
- 后果：线宽、间距、差分对、等长组无法从网表审。
- 处置：工程内补齐规则后重导。

---

# 三、投产前须确认

## 3.1 需实测

| 项 | 已知 | 待确认 |
| --- | --- | --- |
| 蜂鸣器第 3 脚 | 符号与封装均无第 3 脚极性标记，网表接 `GND` | 量第 1–3 脚与第 2–3 脚通断；若第 3 脚与 `+` 连通即为 `3V3` 对地短路，须改接 `3V3` |
| 晶振频偏 | 40MHz，`CL` 10pF，两只 12pF，`XTAL_P` 串 24nH | 实测是否在 ±10ppm 内 |
| 5V 直通 | `VSYS_MIN` 1.00–23.00V，`BATDRV` 可线性工作 | `NCE30P50G` 在 5V 大电流下的 `RDS(on)` 与温升 |
| `INA226` 测量点 | `VIN+`/`VBUS` 在 `VOUT`，`VIN-` 在 `VSYS`，中间 5mΩ | 该 5mΩ 是否为主电流路径 |
| 均衡能力 | 16Ω 与节压决定，约 262mA | `SI2305A` 在 `VGS ≈ 1.4V` 的实际 `RDS(on)` |
| 保险丝焊盘 | 3 焊盘：`VC4`、点火管漏极、充电管源极 | 厂商图对第 2 焊盘的定义 |
| `HUSB305` 限流 | `ISET` 330kΩ，插值约 1.9A | 实测限流点与 `Rp` 档位 |
| `OTG` 空载启动 | `VBUS` 1707µF，`EN_OTG_BIGCAP` 判据为 33µF | 置 `EN_OTG_BIGCAP = 1b` 后能否稳定启动、有无过冲或环路振荡；空载拔 `VIN` 座后到 `VBUS` 座出电的实际时长 |
| `FRS` 切换 | 机理已由 TI E2E 确认（等 `VBUS` 跌到 `VOTG` 才接手），但未给最大时序与负载条件；`VOTG_REG_ACC` ±2% 是误差预算主项 | 实测拔 `VIN` 座时 `VBUS` 最低点、恢复时间与 `t_handover`，记录 `CHRG_OK`/`IN_OTG` 状态；2A 负载判据 ≤0.35V（`DESIGN-power.md` §「不跌落的三条」） |
| 模式 1 只插 `VBUS` 座 | `CMPIN` 只取 `VIN`，`CMPOUT` 恒高 | 在 `EN_FRS = 0b`、`EN_OTG = 0b` 的固件下，只插 `VBUS` 座、12V，上电后量 `VBUS` 座与 `VOUT` 是否稳定在适配器电压、不被顶高 |

## 3.2 需在发料前锁定的装配

所有器件 `Add into BOM` 均为 `yes`，直接导出 BOM 会把互斥变体同时装上，须人工拆分。

| 变体组 | 互斥内容 | 依据 |
| --- | --- | --- |
| 音频输出 | 甲：`MAX98357AETE+T`+`HDK-160908ZA-12P`；乙：`NX7002BKWX`+`FUET-5020`+`DSK34` | `DESIGN-panel.md` §五 |
| 第 5 脚（`OTG`/`VAP`/`FRS`）控制 | 甲：`0Ω` 跳线装、`NX7002BKWX` 不装；乙：`0Ω` 跳线不装、`NX7002BKWX` 装 | `DESIGN-power.md` §2.9 |
| **工作模式** | 模式 1（输入 `VIN` 座或 `VBUS` 座二选一、输出 `VOUT` 座）或模式 2（输入 `VIN` 座、输出 `VBUS` 座），二选一 | `DESIGN-power.md` §一、§2.9a |

模式决定 `VBUS` 座的输入/输出角色、`VOUT` 座是否启用，以及外壳对三个座的标注。它与上表第 5 脚控制、固件寄存器组合必须成套锁定：模式在出厂后不变，固件只激活一个模式，且每模式只有一个输入。
