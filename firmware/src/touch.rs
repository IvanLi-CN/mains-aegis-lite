//! 触摸:CST816D 的 IRQ 门控轮询。
//!
//! crate `cst816d` 拥有寄存器访问、报文解码与接触边沿状态机;本文件只把它接到
//! `I2C2` 与 `CTP_IRQ`,并按屏坐标空间映射原始点。

use cst816d::{
    logic, Config as TouchConfig, Cst816d, Orientation, Poll, TouchSnapshot, TouchState,
};
use esp_hal::gpio::Input;
use esp_hal::i2c::master::{Error as I2cError, I2c};
use esp_hal::Blocking;

/// 一次读取的结果。
pub struct Reading {
    /// 映射到屏坐标空间的点;抬手、噪声或越界坐标时为 `None`。
    pub point: Option<(u16, u16)>,
    /// 报文中手指数非零。
    pub contact: bool,
    /// 原始报文。
    pub snapshot: TouchSnapshot,
}

pub struct Touch<'d> {
    device: Cst816d<I2c<'d, Blocking>>,
    irq: Input<'d>,
    state: TouchState,
    size: (u16, u16),
}

impl<'d> Touch<'d> {
    pub fn new(i2c: I2c<'d, Blocking>, irq: Input<'d>, size: (u16, u16)) -> Self {
        Self {
            device: Cst816d::new(i2c, TouchConfig::new()),
            irq,
            state: TouchState::new(),
            size,
        }
    }

    /// 探测控制器。NACK 表示器件不存在、仍在复位或总线卡死。
    pub fn probe(&mut self) -> Result<(), I2cError> {
        self.device.probe()
    }

    /// 只在 `CTP_IRQ` 拉低时读一次总线;同一有效窗口只返回一次,避免幽灵按键。
    pub fn poll(&mut self) -> Option<Reading> {
        let irq_active = self.irq.is_low();
        if !matches!(self.state.poll(irq_active), Poll::Read) {
            return None;
        }

        match self.device.read_touch() {
            Ok(snapshot) => {
                self.state.report(snapshot);
                let contact = snapshot.has_contact();
                let point = if contact {
                    logic::map_touch(
                        snapshot.raw_x,
                        snapshot.raw_y,
                        Orientation::Landscape,
                        self.size.0,
                        self.size.1,
                    )
                } else {
                    None
                };
                Some(Reading {
                    point,
                    contact,
                    snapshot,
                })
            }
            Err(_) => {
                self.state.read_failed();
                None
            }
        }
    }
}
