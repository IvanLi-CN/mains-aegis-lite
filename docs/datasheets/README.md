# 数据手册资料库

本目录存放前面板固件所依赖的厂商数据手册，每条含 PDF、提取文本与 `lock.json`（来源 URL、SHA256、生成器）。提取文本与图片用于离线阅读，**不得手工编辑**；内容有缺口时按 `lock.json` 记录的工具从 PDF 重新生成。

## 器件

| 目录 | 器件 | 状态 | 来源 |
|---|---|---|---|
| `GC9307/` | 显示控制器 `GC9307` | 完整（PDF + MD + 图片） | GalaxyCore，经 `datasheet4u` 镜像 |
| `CST816D/` | 触摸控制器 `CST816D` | 完整（PDF + MD + 图片） | Hynitron，经 Waveshare 分发 |
| `M24C64/` | EEPROM `M24C64-FMC6TG` | PDF + 文本提取；图片提取本阶段不做 | STMicroelectronics 官方 |
| `esp32-s3-fh4r2/` | 主控 `ESP32-S3FH4R2` | 完整（PDF + MD + 图片），Datasheet v2.2 | Espressif 官方 |

## 约定

- `lock.json` 的 `source.url` 指向实际获取该 PDF 的地址：厂商官方地址优先；只能取得分发商镜像时，URL 指向实际镜像并在器件 README 注明分发方。
- 提取工具记录在 `lock.json` 的 `generator.tool`；文本完整性优先于排版（例如 `pdftotext -layout`）。
- PDF 原样保存，不改写。
- 提取文本只作为阅读与检索用，判据以 PDF 原文为准。
- 新增器件时，先下载 PDF，再提取文本，最后写 `lock.json`。

## 与设计文档的关系

事实到出处的对应写在 `../../firmware/docs/DEVICE-FACTS.md`。本目录只存资料，不复述结论。
