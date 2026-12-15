//! 温度输入:片内温度传感器。
//!
//! 本板没有独立温度传感器,单板阶段只有 `ESP32-S3` 的片内传感器可用。它量的是
//! 芯片结温,通常高于环境温度,只能作为风扇的粗略判据,见
//! `docs/DEVICE-FACTS.md` §三 与 `docs/PANEL-STANDALONE.md` §4.1。

use esp_hal::tsens::TemperatureSensor;

pub struct Thermal<'d> {
    sensor: TemperatureSensor<'d>,
    calibrated: bool,
}

impl<'d> Thermal<'d> {
    pub fn new(sensor: TemperatureSensor<'d>) -> Self {
        Self {
            sensor,
            calibrated: true,
        }
    }

    /// 读一次温度。校准值缺失时退回未校准换算,并把 `calibrated` 置为 `false`。
    pub fn read(&mut self) -> f32 {
        let sample = self.sensor.get_temperature();
        match sample.to_celsius() {
            Some(celsius) => celsius,
            None => {
                self.calibrated = false;
                sample.to_uncalibrated_celsius()
            }
        }
    }

    /// 是否用过未校准换算。
    pub const fn is_calibrated(&self) -> bool {
        self.calibrated
    }
}
