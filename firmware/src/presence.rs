//! 板级在場判定。
//!
//! 规则见 `firmware/docs/PANEL-STANDALONE.md` §五:其他板的芯片一律经"在場"抽象访问,
//! 不直接依赖芯片应答。判定手段只有 `I2C1` 探测;结果缓存,并按周期重探,坏总线不会
//! 被误当成"板不在"。

use embedded_hal_async::i2c::I2c;
use esp_hal::i2c::master::{AcknowledgeCheckFailedReason, Error};

/// 电池保护板计量 IC 的 7 位从地址。
///
/// TI 技术参考手册把它写作 `Device SMBus Address` 默认 `0x16`,那是含读写位的 8 位
/// 形式(`0x16` 写 / `0x17` 读),7 位地址是 `0x0B`。出处见 `firmware/docs/DEVICE-FACTS.md`。
pub const BMS_ADDRESS: u8 = 0x0B;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Presence {
    /// 从地址有应答。
    Present,
    /// 从地址 NACK,即该板上没有这颗器件。
    Absent,
}

/// 单次事务:地址 ACK 即在場。地址 NACK 是"不在",Data NACK 说明地址已 ACK;
/// 无法分辨的 NACK 与其它错误都是总线故障,两者必须分开。
async fn probe_once(bus: &mut impl I2c<Error = Error>, address: u8) -> Result<Presence, Error> {
    let mut value = [0_u8; 1];
    match bus.write_read(address, &[0x00], &mut value).await {
        Ok(()) => Ok(Presence::Present),
        Err(error) => match error {
            Error::AcknowledgeCheckFailed(AcknowledgeCheckFailedReason::Address) => {
                Ok(Presence::Absent)
            }
            Error::AcknowledgeCheckFailed(AcknowledgeCheckFailedReason::Data) => {
                Ok(Presence::Present)
            }
            other => Err(other),
        },
    }
}

/// 探一次,`Present` 必须连续两次确认。
///
/// 实机(RP2040 无关,本板 ESP32-S3 / esp-hal 1.3.0)在**一次成功的 `0x50` 事务之后**,
/// 紧跟着的第一条 `write_read` 会把上一次的 ACK 当成自己的结果:对不存在的 `0x40`、
/// `0x0B` 都读出 `Ok`。同地址再探立刻变成 NACK。这个假 ACK 只往"在場"方向错,所以
/// 只对 `Present` 做二次确认;`Absent` 直接采信,一次多花一条事务。
async fn probe(bus: &mut impl I2c<Error = Error>, address: u8) -> Result<Presence, Error> {
    match probe_once(bus, address).await? {
        Presence::Present => probe_once(bus, address).await,
        Presence::Absent => Ok(Presence::Absent),
    }
}

/// 两块外板在場状态的缓存与重探。
pub struct Tracker {
    power_address: u8,
    bms_address: u8,
    power: Presence,
    bms: Presence,
    probes: u32,
    errors: u32,
}

impl Tracker {
    /// 上电先探一次,随后由调用方按自己的节奏调 [`Tracker::probe_now`]。
    pub async fn new(
        bus: &mut impl I2c<Error = Error>,
        power_address: u8,
        bms_address: u8,
    ) -> Self {
        let mut tracker = Self {
            power_address,
            bms_address,
            power: Presence::Absent,
            bms: Presence::Absent,
            probes: 0,
            errors: 0,
        };
        let _ = tracker.run(bus).await;
        tracker
    }

    pub fn power(&self) -> Presence {
        self.power
    }

    pub fn bms(&self) -> Presence {
        self.bms
    }

    pub fn probes(&self) -> u32 {
        self.probes
    }

    pub fn errors(&self) -> u32 {
        self.errors
    }

    /// 跑一轮探测,返回原始结果供调用方上报;状态只在拿到确定结果时改写。
    async fn run(
        &mut self,
        bus: &mut impl I2c<Error = Error>,
    ) -> (Result<Presence, Error>, Result<Presence, Error>) {
        self.probes += 1;
        let power = probe(bus, self.power_address).await;
        let bms = probe(bus, self.bms_address).await;
        // 总线故障时不改写状态:读不到与不在板是两件事,后者才允许翻转。
        if let Ok(state) = power {
            self.power = state;
        }
        if let Ok(state) = bms {
            self.bms = state;
        }
        if power.is_ok() && bms.is_ok() {
            self.errors = 0;
        } else {
            self.errors += 1;
        }
        (power, bms)
    }

    /// 重新探一轮。返回 `Some` 表示状态发生了变化,调用方负责上报。
    ///
    /// 节奏由调用方决定:定时重探属于调度策略,不该埋在状态机里。
    pub async fn probe_now(
        &mut self,
        bus: &mut impl I2c<Error = Error>,
    ) -> Option<(Presence, Presence)> {
        let before = (self.power, self.bms);
        let _ = self.run(bus).await;
        if before == (self.power, self.bms) {
            None
        } else {
            Some((self.power, self.bms))
        }
    }
}
