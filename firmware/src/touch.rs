//! 触摸:CST816D 的 IRQ 边沿驱动 + 异步 I²C。
//!
//! 链路是事件驱动而不是轮询:GPIO 下降沿由中断锁存,事件到达后再发起一次异步读。
//! 控制器对「按下」和「抬手」都会拉低 `CTP_IRQ`,两种报文各读一次;接触边沿由
//! crate 的 `TouchState` 按报文内容判定,同一份报文不会重复触发。
//!
//! crate `cst816d` 拥有寄存器访问、报文解码与边沿状态机;本文件只负责把它接到
//! `I2C2`、`CTP_IRQ` 与屏坐标空间。

use cst816d::{logic, Config as TouchConfig, Cst816d, Orientation, Phase, Poll, TouchState};
use esp_hal::i2c::master::{Error as I2cError, I2c};
use esp_hal::Async;
use esp_println::println;

/// CST816D `ChipID` 寄存器与期望值。
pub const CHIP_ID_REGISTER: u8 = 0xA7;
pub const CHIP_ID: u8 = 0xB6;

/// 当前样机的触摸坐标方向。实物标定若不同,修改此常量并记录到 EEPROM。
const ORIENTATION: Orientation = Orientation::Landscape;

/// 一次读取的结果。
pub struct Reading {
    /// 映射到屏坐标空间的点;抬手、噪声或越界坐标时为 `None`。
    pub point: Option<(u16, u16)>,
    /// 本次读取构成一次新的按下边沿。
    pub pressed: bool,
}

pub struct Touch<'d> {
    device: Cst816d<I2c<'d, Async>>,
    state: TouchState,
    size: (u16, u16),
    errors: u32,
}

impl<'d> Touch<'d> {
    pub fn new(i2c: I2c<'d, Async>, size: (u16, u16)) -> Self {
        Self {
            device: Cst816d::new(i2c, TouchConfig::new()),
            state: TouchState::new(),
            size,
            errors: 0,
        }
    }

    /// 探测控制器。NACK 表示器件不存在、仍在复位或总线卡死。
    pub async fn probe(&mut self) -> Result<(), I2cError> {
        self.device.probe().await
    }

    /// 读取 `ChipID`。主固件在写模式寄存器前核对 `0xB6`。
    pub async fn chip_id(&mut self) -> Result<u8, I2cError> {
        self.device.read_register(CHIP_ID_REGISTER).await
    }

    /// 上一次读取失败后,状态机是否处于待重试阶段。
    pub fn needs_retry(&self) -> bool {
        matches!(self.state.phase(), Phase::Backoff)
    }

    /// 写 CST816D 的四个模式寄存器;crate 只做报文解析,初始化归固件。
    ///
    /// 取值与厂商库 `max22-/cst816d` 的 `begin()` 一致:`0xFE=0x01` 禁止自动睡眠,
    /// `0xFA=0x41` 点触模式,`0xED=0x01` 中断脉冲宽度 1ms,`0xEE=0x01` 正常扫描周期。
    pub async fn configure(&mut self) -> Result<(), I2cError> {
        for (register, value) in [(0xFE_u8, 0x01_u8), (0xFA, 0x41), (0xED, 0x01), (0xEE, 0x01)] {
            self.device.write_register(register, value).await?;
        }
        Ok(())
    }

    /// 读一次报文。`pressed` 只在接触由松到按的那一次为真。
    ///
    /// 总线失败按次计数并限流打印:读不到与「没有触摸」是两件事,不能混成静默。
    pub async fn read(&mut self) -> Option<Reading> {
        // IRQ 已拉低才走到这里;`poll` 保证同一窗口只读一次。
        if !matches!(self.state.poll(true), Poll::Read) {
            return None;
        }
        match self.device.read_touch().await {
            Ok(snapshot) => {
                let pressed = self.state.report(snapshot);
                let point = if snapshot.has_contact() {
                    logic::map_touch(
                        snapshot.raw_x,
                        snapshot.raw_y,
                        ORIENTATION,
                        self.size.0,
                        self.size.1,
                    )
                } else {
                    None
                };
                Some(Reading { point, pressed })
            }
            Err(error) => {
                self.state.read_failed();
                self.errors += 1;
                if self.errors % 20 == 1 {
                    println!("touch: read error {:?} ({} total)", error, self.errors);
                }
                None
            }
        }
    }
}
