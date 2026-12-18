//! 风扇:负载开关使能与测速计数。
//!
//! 策略见 `docs/PANEL-STANDALONE.md` §4.1:充放电使能,其余状态下任一路温度超过阈值使能。
//! 单板阶段唯一的温度来源是片内传感器,由 `thermal` 模块提供(见 `docs/DEVICE-FACTS.md`
//! §三);充放电标志来自不在場的板,恒为 `false`。

use esp_hal::gpio::Input;

/// 高于该温度使能。
pub const ENABLE_CELSIUS: f32 = 40.0;

/// 低于该温度关断。回差是实现约定,避免阈值附近反复开关。
pub const DISABLE_CELSIUS: f32 = 37.0;

/// 风扇开关决策。上电默认使能,与 `FAN_EN` 的 10kΩ 上拉一致。
pub struct Policy {
    enabled: bool,
}

impl Policy {
    pub const fn new() -> Self {
        Self { enabled: true }
    }

    pub const fn enabled(&self) -> bool {
        self.enabled
    }

    /// 返回本 tick 之后的开关状态。
    ///
    /// `charging`/`discharging` 在单板阶段恒为 `false`,两者都来自不在場的板;
    /// `temperature_c` 为 `None` 时不改变状态,保持既有开关。
    pub fn update(
        &mut self,
        temperature_c: Option<f32>,
        charging: bool,
        discharging: bool,
    ) -> bool {
        if charging || discharging {
            self.enabled = true;
        } else if let Some(temperature_c) = temperature_c {
            if temperature_c >= ENABLE_CELSIUS {
                self.enabled = true;
            } else if temperature_c <= DISABLE_CELSIUS {
                self.enabled = false;
            }
        }
        self.enabled
    }
}

/// 测速输入。按采样到的边沿计数:空座时上拉恒高,计数为 0。
pub struct Tach<'d> {
    pin: Input<'d>,
    last_level: bool,
    pulses: u32,
}

impl<'d> Tach<'d> {
    pub fn new(pin: Input<'d>) -> Self {
        Self {
            last_level: pin.is_high(),
            pin,
            pulses: 0,
        }
    }

    /// 采样一次引脚电平,电平变化即计一个边沿。
    pub fn poll(&mut self) {
        let level = self.pin.is_high();
        if level != self.last_level {
            self.pulses = self.pulses.wrapping_add(1);
            self.last_level = level;
        }
    }

    /// 取走累计边沿数并清零。
    pub fn take_pulses(&mut self) -> u32 {
        core::mem::take(&mut self.pulses)
    }
}
