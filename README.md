# mains-aegis-lite

UPS 项目。

## 约束

- **项目自撰文件不得使用位号**（电阻/电容/管子的 `字母+数字` 短标识）。定位器件一律用**器件型号 + 网络名 + 引脚号**，例如「`CMPOUT`–`VAP` 之间的 `0Ω` 跳线」「`BQ25730RSNR` 第 5 脚」「两枚 `NCEP3065QU` 并联对管」。
  - 位号在改板、换封装、重新注释后会漂移，而型号与网络名不会。
  - 例外：从外部导入的原始资料（`hardware/netlist/*.enet`）保留其自带的位号与属性，不作改写。
  - 校验：`python3 tools/check_no_designators.py`，命中即以非零退出。
- 板与板之间的连接只走 FFC，三条链路都是同面直连排线；触点对应见 `hardware/netlist/DESIGN.md`。
- 网表审查按 `docs/netlist-review-policy.md` 执行。该文件界定了什么算缺陷、什么不算（例如 BOM 料号缺失不算缺陷）、每版必跑的检查项以及报告格式。
