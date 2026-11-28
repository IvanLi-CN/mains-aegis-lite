# 三块板网表审查

| 网表 | 器件 | 引脚 | 网络 |
| --- | --- | --- | --- |
| `bms.enet` | 82 | 268 | 57 |
| `power.enet` | 73 | 273 | 43 |
| `panel.enet` | 77 | 379 | 66 |

网络数即 `designRule.netRule` 条目数（含 `$1N*` 自动网络，三份各 35/11/17 个）；空网络名引脚 4/2/36 个不计入。三份均无单引脚网络。

只记**硬件网表本身**未关闭的缺陷：连接错误、额定越界、网络遗漏、必须改料或改板才能解决的问题。固件寄存器配置、装配变体与已验证的设计意图都不算缺陷，分别见 `DESIGN-power.md` §5.1、`DESIGN-panel.md` §五、`DESIGN-bms.md` §2.10；待实测项见第三节。手册代号：`BQ40Z50`=SLUSCS4C、`BQ25730`=SLUSE65A、`BQ2961/2`=SLUSBU5V、`TPS62933`=SLUSEA4D、`NX7002BKWX`=Nexperia、`ESP32-S3`=乐鑫 v2.2、`MAX98357A`=ADI Rev.6、`HUSB305`=Hynetek、`ECMF02-2AMX6`=ST DocID17815 Rev 3、`FUET-5020`=福声 2018-08-28、`MX5050L`=无锡明芯 Rev 1.x。

---

# 一、电源板

本版网表未发现需改料或改板的缺陷。已逐项复核：`R13` 已改 100kΩ（12–19V 的 `CMPIN` 覆盖成立，判据见 `DESIGN-power.md` §2.9）；未接引脚全部有依据——`U1` 的 `PSYS` 由 `PSYS_CONFIG` 关闭、`U4` 的 `OFF` 引脚表允许悬空、其余为空置的 GPIO 或 `NC`。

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
| 蜂鸣器驱动级 | `FUET-5020` 线圈 12±3Ω、最大 110mA；`GPIO6` 的 `IOL` 典型 28mA，不能直驱，必须保留 `NX7002BKWX` + `DSK34`（见 `DESIGN-panel.md` §5.2） | 实测 `$1N469` 关断尖峰与 `NX7002BKWX` 温升；确认 4kHz、50% 占空比下的线圈电流不超过 110mA 有效值 |
| 晶振频偏 | 40MHz，`CL` 10pF，两只 12pF，`XTAL_P` 串 24nH | 实测是否在 ±10ppm 内 |
| 5V 直通 | `VSYS_MIN` 1.00–23.00V，`BATDRV` 可线性工作 | `NCE30P50G` 在 5V 大电流下的 `RDS(on)` 与温升 |
| `INA226` 测量点 | `VIN+`/`VBUS` 在 `VOUT`，`VIN-` 在 `VSYS`，中间 5mΩ | 该 5mΩ 是否为主电流路径 |
| 均衡能力 | 16Ω 与节压决定，约 262mA | `SI2305A` 在 `VGS ≈ 1.4V` 的实际 `RDS(on)` |
| 保险丝焊盘 | 3 焊盘：`VC4`、点火管漏极、充电管源极 | 厂商图对第 2 焊盘的定义 |
| `HUSB305` 限流 | `ISET` 330kΩ，插值约 1.9A | 实测限流点与 `Rp` 档位 |
| `OTG` 空载启动 | `VBUS` 1707µF，`EN_OTG_BIGCAP` 判据为 33µF | 置 `EN_OTG_BIGCAP = 1b` 后能否稳定启动、有无过冲或环路振荡；空载拔 `VIN` 座后到 `VBUS` 座出电的实际时长 |
| `FRS` 切换 | 机理已由 TI E2E 确认（等 `VBUS` 跌到 `VOTG` 才接手），但未给最大时序与负载条件；`VOTG_REG_ACC` ±2% 是误差预算主项 | **12V 与 19V 两档各测**，拔 `VIN` 座时记录 `VBUS` 最低点、恢复时间与 `t_handover`，以及 `CHRG_OK`/`IN_OTG` 状态；2A 下 5% 跌落对应 `t_handover` ≤501µs（12V）/ ≤801µs（19V） |
| `CMPIN` 跳变点 | 改 `R13` = 100kΩ 后分压 0.13043，名义下降沿 9.20V；计容差后窗口 8.82–9.60V | 用可调电源扫 `VIN`，测 `CMPOUT` 翻转点与回差；**确认 12V 与 19V 时 `CMPOUT` 都为低**，并确认 11.4V 仍判在场 |
| `VOUT` 输出模式只插 `VBUS` 座 | `CMPIN` 只取 `VIN`，`CMPOUT` 恒高 | 只插 `VBUS` 座、12V，量 `VBUS` 座与 `VOUT` 是否稳定在适配器电压、不被顶高（固件按 `DESIGN-power.md` §5.1 把两个使能位写 `0b`） |

## 3.2 需在发料前锁定的装配

所有器件 `Add into BOM` 均为 `yes`，直接导出 BOM 会把互斥变体同时装上，须人工拆分。

| 变体组 | 互斥内容 | 依据 |
| --- | --- | --- |
| 音频输出 | 甲：`MAX98357AETE+T`+`HDK-160908ZA-12P`；乙：`NX7002BKWX`+`FUET-5020`+`DSK34` | `DESIGN-panel.md` §五 |
| 第 5 脚驱动源 | 甲：装 `R11`（`0Ω`），`CMPOUT` 直驱，`GPIO2` 只作高阻输入；乙：不装 `R11`，`GPIO2` 推挽直驱 | `DESIGN-power.md` §2.9 |
| **工作模式** | `VOUT` 输出模式（输入 `VIN` 座或 `VBUS` 座二选一、输出 `VOUT` 座）或 `VBUS` 输出模式（输入 `VIN` 座、输出 `VBUS` 座），二选一 | `DESIGN-power.md` §一、§2.9a |

模式决定 `VBUS` 座的输入/输出角色、`VOUT` 座是否启用，以及外壳对三个座的标注。它与第 5 脚驱动源的 `R11` 装配、固件寄存器组合必须成套锁定：模式在出厂后不变，固件只激活一个模式，且每模式只有一个输入。
