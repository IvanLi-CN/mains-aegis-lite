//! 与引脚无关的板级常量。
//!
//! GPIO 编号只写在 `main` 里一处,避免同一份分配出现两份副本而漂移;数值取自
//! `hardware/netlist/DESIGN-panel.md` §1.7 的 GPIO 分配表。未列出的引脚是未使用引脚,
//! 固件不接触它们,保持复位缺省状态。

// I²C 从地址。两条总线都是 100kHz,即 `esp-hal` 的 `I2cConfig::default()`,见
// `docs/DISPLAY-TOUCH.md` §五。
pub const TOUCH_ADDRESS: u8 = 0x15;
pub const EEPROM_ADDRESS: u8 = 0x50;
pub const INA226_ADDRESS: u8 = 0x40;

// 上电毛刺窗口:`CS`/`RES`/`TP_RESET` 各有约 60µs 低电平毛刺,初始化必须在其后。
pub const POWER_ON_GLITCH_MICROS: u32 = 500;
