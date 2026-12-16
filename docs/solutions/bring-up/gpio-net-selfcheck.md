---
title: 用内部上下拉反推板上外部上/下拉是否到位
module: firmware
problem_type: hardware-bring-up
component: 前面板 / ESP32-S3FH4R2
tags: [gpio, pull-up, pull-down, continuity, bring-up, cdc-port, esp32-s3]
status: active
related_specs: [hardware/netlist/DESIGN-panel.md, firmware/docs/DISPLAY-TOUCH.md, firmware/docs/PANEL-STANDALONE.md]
symptoms: 按键与中断线读不到、EEPROM 间歇不应答、屏与触摸无响应,且无法分辨是焊接还是软件
root_cause: 单点电平读数无法区分「电阻没导通」与「有源器件在拉」,叠加主机上多块同型 CDC 设备导致量错板
resolution_type: tooling
---

# 用内部上下拉反推板上外部上/下拉是否到位

## Context

前面板的每条可读网络都挂一只外部电阻:上拉 4.7kΩ 或 10kΩ 到 `3V3`,或下拉 10kΩ 到 `GND`(显示屏复位线)。装配缺陷的表现是功能缺失,与固件缺陷同形:触摸 NACK、EEPROM 间歇 NACK、按键读不到、背光不亮,单看现象分不开。

自检固件是独立二进制 `firmware/src/bin/selfcheck.rs`:不初始化屏、触摸、EEPROM、音频、风扇,只按引脚表逐条网络采样,因此缺件也跑得完一轮,并在运行中反复复测,返工后不必重新烧写。

## Symptoms

- `GPIO13` 推挽拉低整整 5s,而 `BLK` 网络恒读 `3.3V`。
- 触摸控制器 `0x15` 始终 NACK;EEPROM `0x50` 一次应答复发后连续 NACK。
- `BTN_UP`、`BTN_LEFT`、`BTN_RIGHT`、`BTN_DOWN` 无按键也能读到低。

## Root cause

两类原因叠在一起,必须分开处置:

1. **电气**:8 脚排阻(4D02WGF4701TCE 4.7kΩ、4D02WGJ0103TCE 10kΩ)个别脚或整颗没吃上锡;或芯片焊盘与网络之间开路。QFN 封装外观正常,肉眼不可判。
2. **方法**:同一台主机同时枚举两块 ESP32-S3 的 USB-Serial/JTAG,串口名只差一位(`/dev/cu.usbmodem2111401` 与 `/dev/cu.usbmodem21141401`)。用 `ls | head -1` 取端口会把固件刷到另一块板上,之后每一条读数都自洽却来自错误的板,足以得出「第 18 脚虚焊」这种错误结论。

## Resolution

判据是分压,不是感觉。数据手册 DC 表给出 `RPD`/`RPU` 典型 45kΩ、`VIH` = 0.75 × VDD:

- 外部上拉 10kΩ 加内部下拉 45kΩ,分压 $3.3 \times 45/55 \approx 2.70\text{V}$ > 2.475V,读**高**。
- 外部下拉 10kΩ 加内部上拉 45kΩ,分压约 0.60V,读**低**。
- 只有外部上拉弱于约 15kΩ 的等效阻值时,内部下拉才会把它压到 `VIH` 以下。

因此「反向拉一下能不能拉回去」等价于「那只电阻与它的焊点通不通」。签名表:

| idle(无上下拉) | 反向拉之后 | 结论 |
|---|---|---|
| high | 内部下拉仍 high | 外部上拉到位 |
| low | 内部上拉能把它抬 high | 无有效外部上拉:电阻或焊点开路,或焊盘脱网 |
| low | 内部上拉也抬不起 | 有源器件在拉:开漏输出、总线被拉死、对地短 |
| low(本应下拉的网络) | 内部上拉能把它抬 high | 外部下拉不到位 |

单看「下拉读低」还不够,必须补一次内部上拉:两者合起来才把「无源开路」与「有源在拉」分开。

```
cargo build --release --bin selfcheck
espflash flash --monitor --non-interactive -S --chip esp32s3 \
  --port /dev/cu.usbmodem2111401 \
  target/xtensa-esp32s3-none-elf/release/selfcheck
```

首行固定是 `board: mac=...`,烧录后先核对 MAC,再读后面的结论。

报告按**封装**聚合,因为一只 8 脚排阻里四只电阻共用一个体:

```
gpio8  I2C2_SDA     ext=4.7k-up   idle=high opp=high => ok
gpio37 BTN_UP       ext=10k-up    idle=low  opp=low  => open, the 10k leg does not reach the pad
gpio41 USB2_PG      ext=10k-up    idle=low  opp=low  => held-low, HUSB305 open drain drives it
array 4D02WGJ0103TCE {BTN_UP,BTN_LEFT,BTN_RIGHT,BTN_DOWN}: 0/4 conducting => reflow the whole package
```

2026-12-16 在屏未连接的状态下实测(19 条网络,14 条通):

| 封装 | 成员网络 | 结果 |
|---|---|---|
| 4D02WGF4701TCE | `I2C2_SDA`、`I2C2_SCL`、`CTP_IRQ`、`CHRG_OK` | 4/4,屏侧上拉与 16P 触点正常 |
| 4D02WGF4701TCE | `I2C1_SDA`、`I2C1_SCL`、`I2C1_INT`、`BMS_BTP_INT` | 4/4 |
| 4D02WGJ0103TCE | `USB2_PG`、`CS`、`RES`、`TP_RESET` | 3/4,`USB2_PG` 被 `HUSB305-01` 开漏按低,不是无源故障 |
| 4D02WGJ0103TCE | `FAN_EN`、`FAN_TACH`、`BLK` | 3/3 |
| 4D02WGJ0103TCE | `BTN_UP`、`BTN_LEFT`、`BTN_RIGHT`、`BTN_DOWN` | 0/4,整颗重新回流 |

同一型号的两颗排阻一颗全通、一颗全不通,这条对照本身就是结论:探针方法有效,问题在封装。

接上屏模组后复测(同一份固件、同一块板),差异只有一处:`TP_RESET` 从「下拉到位」变成 held-high。板上那条网络只有 10kΩ 下拉,空载时它稳定读低,所以带载读高只能来自模组侧——模组给复位线并了比 10kΩ 更强的上拉,且该触点确实通到了模组。这说明 FPC 的「配对」不能按整条排线推广:同一条排线上有的触点通、有的仍可能开路,判据必须逐条给。

2026-12-16 用同一份固件的触摸段实测:复位低脉冲 40ms、释放后等 300ms,`SDA`/`SCL` 两种接法各扫一遍,每个地址用三种方式探测(写一字节、读一字节、按 `0xA7` 读芯片 ID),结果全部 0 应答;`I2C2_SDA`、`I2C2_SCL`、`CTP_IRQ` 空闲都是高,没有线被按住。

这条结果的意义是「该总线上没有已上电的从机」,不是「地址猜错」——地址猜错只会让某个特定地址空,而全段三种方式皆空说明连一个能应答的器件都没有。主固件此前只等 50ms 且单次探测即判缺失,这是真缺陷,已改成 1ms 低脉冲 + 150ms 等待 + 100ms 间隔重试 4 次;改后仍 0 应答,所以时序缺陷与这个结论无关,各自独立成立。

之后又排掉两条假设。其一,`TP_RESET` 用 40 万次无延迟采样观察,得到 `lows=0 edges=0`:它是静态高,不是被周期性驱动的输出,模组侧给它的上拉不弱于约 3.3kΩ(面板本身还有 10kΩ 下拉到地)。其二,把复位改打到触点 12、或 12 与 13 同时打,再配上两种 `SDA`/`SCL` 接法,六种组合全部无 ACK。主控侧能构造的组合到此为空。

顺带发现继承来的连接器表并非权威:本板模组第 1/2 触点是 `GND` 与开关后的 `3V3`,而旧板表把第 1 触点写成背光供电、第 2 触点写成 `GND`,两者正好互换;背光实测正常,说明实物把背光供电放在第 2 触点。凡与实物冲突时以实测为准,并回写文档。

## Guardrails / Reuse notes

- 烧录一律显式 `--port`,并用首行 MAC 核对落点;禁止 `ls | head -1` 之类按顺序取端口。
- 探针只读:每次采样后立刻把上下拉复位成缺省,不改变引脚方向、不驱动任何网络,因此可以在带载板上跑。
- 触摸这类器件必须先满足手册的复位时序再判「不存在」:CST816D 的 `Trst` 是 0.1ms 下限,`Tron`(复位后重初始化)是 100ms 下限。2026-12-16 实测,主固件原先只等 50ms 就探测,一颗完好的芯片在 50/150/450ms 三个时间点全部 NACK;改成 1ms 低脉冲 + 150ms 等待并按 100ms 重试 4 次,判据才可信。单次 NACK 不足以判缺失。
- 带载时「某触点通」的证据只能来自模组侧对网络的主动影响:`TP_RESET` 空载读低、带载读高,才是模组给它并了强上拉的证据。主控侧的上拉/下拉读数只证明主控焊盘到电阻那一段,不能证明 FFC 排线到模组的通断。
- 报「总线上没有器件」之前,先拿一条已知有器件的总线验证扫描本身:同一段 `0x08`–`0x77` 逐地址读一字节的代码,在 `I2C1` 上必须找到 `0x50`。2026-12-16 实测正是如此,`I2C2` 在两种 `SDA`/`SCL` 接法下都是空,空结论才可信。
- 探测方式本身会漏设备:同一段地址用「写一字节」「读一字节」「寄存器读(如 `0xA7` 芯片 ID)」各试一次,并先记两条线的空闲电平。2026-12-16 三种方式结果一致为空,「该总线上没有从机」才成立;只试其中一种时,空结果不足以排除型号不同或只对某种访问方式应答的从机。
- 判断某根线是「输入」还是「被驱动的输出」不能只看单次电平:用无延迟高速采样统计低电平样本数与跳变数,静电线是 `lows=0 edges=0`,被驱动的输出会出现周期性窄脉冲。2026-12-16 靠这一条纠正了把 `TP_RESET` 的静态上拉误读成「模组主动驱动」的判断。
- 诊断代码只覆盖已验证的假设,并在验证后收回:曾为「复位其实落在触点 12」临时驱动触点 12,六种组合无 ACK 后即从自检里删掉,不把会驱动未知线路的组合长期留着每次启动都跑。
- 继承来的连接器表要拿实测校验:本板与旧板在模组第 1/2 触点上的 `GND`/背光供电正好互换,背光却能工作,说明旧表不是实物定义。
- 「被有源体顶住」与「开路」分开报:本应下拉的网络在完全没有内部上下拉时就已读高,说明外部有东西把它顶住(例如模组自带复位上拉),板上那只下拉测不出来,不算封装故障。自检里这类读数是 `held-high`,不入开路计数。
- 先看封装聚合再看单脚:`0/4` 是整颗没上锡,`3/4` 才是单腿开路。把结论写成「某脚虚焊」之前,必须有同封装其余脚正常的对照。
- 开漏网络(`USB2_PG`、`I2C1_INT`、电源板 `INT`、电池板 `BTP_INT`)读低不等于无源故障,按 `driver` 字段判。
- 自检不替代功能验收:它只证明电阻与走线,不证明屏、触摸、EEPROM 能通信。
- 诊断探针不进主固件。历史上把 `BLK` 探针写进主固件,定位后必须删掉,否则每次启动白等 3.4s。
- 屏未接时主固件仍应正常起:SPI 无回读所以 `display: init` 照常通过,触摸 NACK 后禁用且不阻塞主循环,这一条也要在无屏状态下复核。

## References

- 数据手册 DC 表(`RPD`/`RPU` 45kΩ、`VIH` 0.75 × VDD):`docs/datasheets/esp32-s3-fh4r2/esp32-s3-fh4r2.md`
- 引脚表与外部电阻方向:`hardware/netlist/DESIGN-panel.md` §1.7、`hardware/netlist/panel.enet`
- 自检固件:`firmware/src/bin/selfcheck.rs`
- 屏与触摸:`firmware/docs/DISPLAY-TOUCH.md`
- 单板范围:`firmware/docs/PANEL-STANDALONE.md`
