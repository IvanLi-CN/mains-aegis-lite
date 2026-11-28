# 三块板网表审查

| 网表 | 器件 | 引脚 | 网络 |
|---|---|---|---|
| `bms.enet` | 82 | 268 | 57 |
| `power.enet` | 74 | 276 | 44 |
| `panel.enet` | 77 | 379 | 66 |

网络数即 `designRule.netRule` 条目数（含 `$1N*` 自动网络，三份各 35/11/17 个）；空网络名引脚 4/2/36 个不计入。三份均无单引脚网络。

只记未关闭的缺陷。装配变体与固件配置是既定设计，见 `DESIGN-panel.md` §五、`DESIGN-power.md` §2.9、`DESIGN-bms.md` §2.10；待实测项见第三节。手册代号：`BQ40Z50`=SLUSCS4C、`BQ25730`=SLUSE65A、`BQ2961/2`=SLUSBU5V、`TPS62933`=SLUSEA4D、`NX7002BKWX`=Nexperia、`ESP32-S3`=乐鑫 v1.9、`MAX98357A`=ADI Rev.6、`HUSB305`=Hynetek、`ECMF02-2AMX6`=ST DocID17815 Rev 3、`FUET-5020`=福声 2018-08-28、`MX5050L`=无锡明芯 Rev 1.x。

---

# 一、电源板

## P-1 反向供电：`OTG` 入口被 1707µF 拖慢；`FRS` 与 `VAP` 互斥，且 `FRS` 语义未公开

- 事实：`VBUS` 上 `C28`/`C29` 两只 820µF、`C4`–`C6` 三只 22µF、`C3` 一只 1µF，合计约 1707µF；`OTG/VAP/FRS` 脚被 `CMPOUT`（配置甲）或面板 `GPIO2`（配置乙）拉高，`OTG_VAP_MODE` 复位 `1b` 即 `OTG` 模式。
- 依据一：§8.3.9 的使能步骤要求「`VBUS` is below `VVBUS_CONVENZ`」（2.9/3.2/3.5V，下降沿）。`VBUS` 高于该值时 `OTG` 不启动。
- 依据二：`EN_OTG_BIGCAP`（REG0x35 b0）复位 `0b` 对应「`VBUS` 有效电容小于 33µF」，大于应置 `1b`；本板为其 52 倍，置位后也无 52 倍的验证数据。
- 依据三：`VAP` 与 `OTG`/`FRS` 共用第 5 脚，`OTG_VAP_MODE`（REG0x34 b5）只有一位，`0b` 控 `VAP`、`1b` 控 `OTG`/`FRS`。两者不能同时由引脚使能；`EN_VBUS_VAP` 只对应未公开的 VAP 模式 2/3。
- 依据四：`FRS` 的引脚定义是「enable FRS mode **in forward operation**」，且 §8.3.3 只说「original power source is disconnected」时切换；手册不定义引脚为高但源仍在位时的行为，也明确写「contact factory for more detail」。
- 后果一：空载时靠漏电从 20V 跌到 3.2V，即使按电解漏电上限算也要 87s，实际可达数分钟，反向供电等于「延时很久才来电」；带载时由负载决定，1A 为 29ms、100mA 为 287ms，不是问题。该延迟只发生在「`DC2` 刚拔、电容还满」的工况；冷启动时 `VBUS = 0`，普通 `OTG` 只需 15ms 软启动。
- 后果二：`VAP` 的能量方向是 `VBUS` → `VSYS`（`BQ25720` §9.3.2 明写），在 `BQ25730` 中也没有公开的输出电压/限流寄存器。它能当 `VSYS` 尖峰缓冲（1707µF 在 20V 可释放 0.33J），但不能当对外供电用。
- 后果三：若按「引脚高即切换」理解 `FRS`，当 `DC2` 已拔而 `DC3` 仍插着适配器时，`OTGVoltage` 高于该适配器电压就会**向适配器倒灌**。若按「只在源消失时切换」理解则不发生，但两种理解都无公开依据，且本板无 `DC3` 在位检测。
- 后果四：`FRS` 不能从冷态（一直电池供电、`DC3` 无适配器）拉起转换器，仍需 `EN_OTG`；`EN_FRS` 与 `EN_OTG` 同置的行为手册未定义。另外手册未说清 `FRS` 是边沿还是电平触发：按边沿读只有「拔 `DC2`」有合法触发窗口，按电平读则「`DC2` 一直空、插 `DC3` 适配器」也触发，正是倒灌工况。两种读法差别很大，必须先问 TI。
- 后果五：配置甲下只要 `DC2` 不在，第 5 脚就为高；普通 `OTG` 因此会在 `VBUS` 低于 3.2V 时无条件启动，**`DC3` 在空载时也带电**。`DC3` 平时是输入座，用户可能拿它当「插适配器」用；此时座子内部带电，触碰、金属异物、或插入一个低压适配器都可能形成倒灌或短路。若产品不要求 `DC3` 常态出电，应由面板 `GPIO2`（配置乙）或固件按需使能，而不是硬件常通。
- 后果六：普通 `OTG` 的 `VVBUS_CONVENZ` 门槛只挡「启动时 `DC3` 已有电」，不挡「输出中插入源」。`OTG` 已在 `DC3` 上输出 20V 时再插入一个低压适配器，适配器会被倒灌；`VACOV` 阈值在 26V 以上不会触发。
- 后果七：配置甲要求 `EN_LWPWR = 0b` 常驻（`REGN` 关闭则 `R10` 的上拉源 `CHRG_VDDA` 不存在，第 5 脚无法被抬到高），静态电流从 22µA 升到 880µA，约 21mAh/天。这是「硬件自动反向供电」的隐含代价；该方案仍需固件写 `EN_LWPWR`、`OTGVoltage`、`OTGCurrent`、`EN_OTG_BIGCAP`，并非无固件。
- 处置：先二选一—要 `VSYS` 尖峰缓冲就 `OTG_VAP_MODE = 0b`（放弃对外供电）；要对外供电就 `OTG_VAP_MODE = 1b`（放弃 `VAP`）。选对外供电后：`OTGVoltage`/`OTGCurrent` 按实际负载显式写入（不能靠复位 20V），`EN_OTG_BIGCAP = 1`，`EN_LWPWR = 0`，并做上电与负载跃变实测。若要用 `FRS` 无缝接管，先向 TI 取 `FRS` 时序与 `EN_FRS`/`EN_OTG` 优先级，并按 `OTGVoltage ≈ DC3` 适配器电压设计；否则用普通 `OTG` 并在面板上给出等待提示。若 `DC3` 确实要兼作第二输入，必须加在位/电压检测，或改用配置乙由固件按 `ADCVBUS` 决定。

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
|---|---|---|
| 蜂鸣器第 3 脚 | 符号与封装均无第 3 脚极性标记，网表接 `GND` | 量第 1–3 脚与第 2–3 脚通断；若第 3 脚与 `+` 连通即为 `3V3` 对地短路，须改接 `3V3` |
| 晶振频偏 | 40MHz，`CL` 10pF，两只 12pF，`XTAL_P` 串 24nH | 实测是否在 ±10ppm 内 |
| 5V 直通 | `VSYS_MIN` 1.00–23.00V，`BATDRV` 可线性工作 | `NCE30P50G` 在 5V 大电流下的 `RDS(on)` 与温升 |
| `INA226` 测量点 | `VIN+`/`VBUS` 在 `VOUT`，`VIN-` 在 `VSYS`，中间 5mΩ | 该 5mΩ 是否为主电流路径 |
| 均衡能力 | 16Ω 与节压决定，约 262mA | `SI2305A` 在 `VGS ≈ 1.4V` 的实际 `RDS(on)` |
| 保险丝焊盘 | 3 焊盘：`VC4`、点火管漏极、充电管源极 | 厂商图对第 2 焊盘的定义 |
| `HUSB305` 限流 | `ISET` 330kΩ，插值约 1.9A | 实测限流点与 `Rp` 档位 |
| `OTG` 空载启动 | `VBUS` 1707µF，`EN_OTG_BIGCAP` 判据为 33µF | 置 `EN_OTG_BIGCAP = 1b` 后能否稳定启动、有无过冲或环路振荡；空载拔 `DC2` 后到 `DC3` 出电的实际时长 |
| `FRS` 切换 | 手册只有定性描述，明确写「contact factory」 | 先向 TI 取时序；实测拔 `DC2` 时 `VBUS` 跌落深度与 `CHRG_OK`/`IN_OTG` 状态 |

## 3.2 需在发料前锁定的装配

所有器件 `Add into BOM` 均为 `yes`，直接导出 BOM 会把互斥变体同时装上，须人工拆分。

| 变体组 | 互斥内容 | 依据 |
|---|---|---|
| 音频输出 | 甲：`U6`+`SPK1`；乙：`Q2`+`BUZZER1`+`D3` | `DESIGN-panel.md` §五 |
| 第 5 脚（`OTG`/`VAP`/`FRS`）控制 | 甲：`R11` 装、`Q6` 不装；乙：`R11` 不装、`Q6` 装 | `DESIGN-power.md` §2.9 |
