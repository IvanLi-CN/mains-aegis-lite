//! 板级在場判定。
//!
//! 规则见 `docs/PANEL-STANDALONE.md` §五:其他板的芯片一律经"在場"抽象访问,
//! 不直接依赖芯片应答。判定手段只有 `I2C1` 探测。

use embedded_hal::i2c::I2c;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Presence {
    /// 总线上有应答。
    Present,
    /// 总线上无应答。
    Absent,
    /// 没有可用于判定的地址,本阶段无法判定。
    Unknown,
}

/// 读一个寄存器,有应答即判在場。
pub fn probe<E: embedded_hal::i2c::Error>(
    bus: &mut impl I2c<Error = E>,
    address: u8,
    register: u8,
) -> Presence {
    let mut scratch = [0_u8; 1];
    match bus.write_read(address, &[register], &mut scratch) {
        Ok(()) => Presence::Present,
        Err(_) => Presence::Absent,
    }
}

/// 电池保护板的在場判定。
///
/// `BQ40Z50RSMR-R2` 的从地址尚未进仓库文档,按 `docs/DEVICE-FACTS.md` §三 的规则
/// 不能作为实现依据,因此本阶段不做探测,状态为未知而不是"未连接"。
pub const BMS: Presence = Presence::Unknown;
