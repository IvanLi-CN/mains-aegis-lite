//! EEPROM:`M24C64-FMC6TG`,I²C1 从地址 `0x50`,8KB、32 字节页、写周期 5ms。
//!
//! 本阶段只读:键集与格式尚未定义,见 `docs/DEVICE-FACTS.md` §三 缺口,固件不写入
//! 任何区域。

use embedded_hal_async::i2c::I2c;

use crate::pinmap;

/// 从器件读 `buffer.len()` 字节,起始 16 位地址 `address`。
pub async fn read<E: embedded_hal_async::i2c::Error>(
    bus: &mut impl I2c<Error = E>,
    address: u16,
    buffer: &mut [u8],
) -> Result<(), E> {
    let [high, low] = address.to_be_bytes();
    bus.write_read(pinmap::EEPROM_ADDRESS, &[high, low], buffer)
        .await
}
