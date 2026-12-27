# mains-aegis-lite

UPS 项目。

## 约束

- **项目自撰文件不得使用位号**（电阻/电容/管子的 `字母+数字` 短标识）。定位器件一律用**器件型号 + 网络名 + 引脚号**，例如「`CMPOUT`–`VAP` 之间的 `0Ω` 跳线」「`BQ25730RSNR` 第 5 脚」「两枚 `NCEP3065QU` 并联对管」。
  - 位号在改板、换封装、重新注释后会漂移，而型号与网络名不会。
  - 例外：从外部导入的原始资料（`hardware/netlist/*.enet`、`docs/datasheets/` 下的厂商文档与提取文本）保留其自带的位号与属性，不作改写。
  - 校验：`python3 tools/check_no_designators.py`，命中即以非零退出。
- 板与板之间的连接只走 FFC，三条链路都是同面直连排线；触点对应见 `hardware/netlist/DESIGN.md`。

## 目录

| 目录 | 内容 |
|---|---|
| `hardware/netlist/` | 导入的网表与由其推导出的板内设计信息 |
| `firmware/docs/` | 固件决策与实现基线（单板实现要求、音频变体选型） |
| `docs/` | 数据手册原件、提取文本与来源记录（`docs/datasheets/`） |
| `docs/battery-interconnect-selection.md` | 电池组连接片选型、几何长度与热估算总结 |
| `docs/solutions/` | 可复用的处置经验：症状、判据与命令，按主题分目录 |
| `tools/` | 校验脚本 |
