# ESP32-S3-FH4R2 (ESP32-S3 series) datasheet

Chosen main MCU/SoC variant for this project: **ESP32-S3-FH4R2** (in-package **4 MB flash + 2 MB PSRAM**, Quad SPI).

## Source

- Main landing page (official): https://documentation.espressif.com/esp32-s3_datasheet_en.pdf
- Direct PDF used for the conversion (may change if Espressif updates their portal): https://documentation.espressif.com/api/resource/doc/file/rz94aWY3/FILE/esp32-s3_datasheet_en.pdf

## Text extraction

`esp32-s3-fh4r2.md` is generated from the v2.2 PDF with **`pdftotext -layout`**
(recorded in `esp32-s3-fh4r2.lock.json`). Earlier MinerU chunked extraction had
page-order errors and stale v2.1 content, so it was replaced.

- `esp32-s3-fh4r2.md` — complete ordered text (v2.2)
- `images/` — figures from the earlier MinerU extraction, kept for reference
