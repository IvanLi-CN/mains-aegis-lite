//! 屏:GC9307 控制器初始化与整屏填色。
//!
//! 初始化序列与写帧由 crate `gc9307-async` 提供,本文件只负责引脚、SPI 设备包装与
//! 时序。分辨率、像素格式与偏移沿用该 crate 的缺省值,见 `docs/DISPLAY-TOUCH.md` §五。

use core::convert::Infallible;
use core::future::{ready, Future};

use embedded_graphics_core::pixelcolor::Rgb565;
use embedded_hal::digital::{ErrorType as PinErrorType, OutputPin};
use embedded_hal::spi::{ErrorType, Operation, SpiBus, SpiDevice};
use esp_hal::delay::Delay;
use esp_hal::gpio::Output;
use esp_hal::spi::master::{Config as SpiConfig, Spi};
use esp_hal::spi::Mode;
use esp_hal::time::Rate;
use esp_hal::Blocking;
use gc9307_async::{Config as PanelConfig, Timer as PanelTimer, GC9307C};

/// 屏 SPI 时钟。20MHz 是保守档,40MHz 未启用,见 `docs/DISPLAY-TOUCH.md` §2.2。
const SPI_FREQUENCY_MHZ: u32 = 20;

pub type DriverError = gc9307_async::Error<esp_hal::spi::Error>;

/// 屏的有效区域,取自 crate 缺省配置;触摸的坐标映射复用同一份几何。
pub fn panel_size() -> (u16, u16) {
    let config = PanelConfig::default();
    (config.width, config.height)
}

pub struct Display<'d> {
    spi: Spi<'d, Blocking>,
    dc: Output<'d>,
    cs: Output<'d>,
    rst: Output<'d>,
}

impl<'d> Display<'d> {
    pub fn new(spi: Spi<'d, Blocking>, dc: Output<'d>, cs: Output<'d>, rst: Output<'d>) -> Self {
        Self { spi, dc, cs, rst }
    }

    /// SPI 配置:模式 0,固定时钟。SPI2 外设,引脚在 `main` 中绑定。
    pub fn spi_config() -> SpiConfig {
        SpiConfig::default()
            .with_frequency(Rate::from_mhz(SPI_FREQUENCY_MHZ))
            .with_mode(Mode::_0)
    }

    /// 复位并初始化控制器。调用前 `CS`/`RES` 的上电毛刺必须已经过去。
    pub fn init(&mut self) -> Result<(), DriverError> {
        let mut buffer = [0_u8; gc9307_async::BUF_SIZE];
        let mut driver = GC9307C::<_, DcPin<'_, '_>, RstPin<'_, '_>, DelayTimer>::new(
            PanelConfig::default(),
            SpiCs {
                bus: &mut self.spi,
                cs: &mut self.cs,
            },
            DcPin(&mut self.dc),
            RstPin(&mut self.rst),
            &mut buffer,
        );
        driver.init()
    }

    /// 整屏填色。用作 SPI 数据通路与地址窗口的自检图案。
    pub fn fill(&mut self, color: Rgb565) -> Result<(), DriverError> {
        let mut buffer = [0_u8; gc9307_async::BUF_SIZE];
        let mut driver = GC9307C::<_, DcPin<'_, '_>, RstPin<'_, '_>, DelayTimer>::new(
            PanelConfig::default(),
            SpiCs {
                bus: &mut self.spi,
                cs: &mut self.cs,
            },
            DcPin(&mut self.dc),
            RstPin(&mut self.rst),
            &mut buffer,
        );
        driver.fill_color(color)
    }
}

/// 片选由本包装按事务拉低,驱动本身不拥有 `CS`。
struct SpiCs<'a, 'd> {
    bus: &'a mut Spi<'d, Blocking>,
    cs: &'a mut Output<'d>,
}

impl ErrorType for SpiCs<'_, '_> {
    type Error = esp_hal::spi::Error;
}

impl SpiDevice<u8> for SpiCs<'_, '_> {
    fn transaction(&mut self, operations: &mut [Operation<'_, u8>]) -> Result<(), Self::Error> {
        self.cs.set_low();

        let mut result = Ok(());
        for operation in operations.iter_mut() {
            result = match operation {
                Operation::Read(buffer) => SpiBus::read(&mut *self.bus, buffer),
                Operation::Write(buffer) => SpiBus::write(&mut *self.bus, buffer),
                Operation::Transfer(read, write) => SpiBus::transfer(&mut *self.bus, read, write),
                Operation::TransferInPlace(buffer) => {
                    SpiBus::transfer_in_place(&mut *self.bus, buffer)
                }
                _ => Ok(()),
            };
            if result.is_err() {
                break;
            }
        }

        self.cs.set_high();
        result
    }
}

struct DcPin<'a, 'd>(&'a mut Output<'d>);

impl PinErrorType for DcPin<'_, '_> {
    type Error = Infallible;
}

impl OutputPin for DcPin<'_, '_> {
    fn set_low(&mut self) -> Result<(), Self::Error> {
        self.0.set_low();
        Ok(())
    }

    fn set_high(&mut self) -> Result<(), Self::Error> {
        self.0.set_high();
        Ok(())
    }
}

struct RstPin<'a, 'd>(&'a mut Output<'d>);

impl PinErrorType for RstPin<'_, '_> {
    type Error = Infallible;
}

impl OutputPin for RstPin<'_, '_> {
    fn set_low(&mut self) -> Result<(), Self::Error> {
        self.0.set_low();
        Ok(())
    }

    fn set_high(&mut self) -> Result<(), Self::Error> {
        self.0.set_high();
        Ok(())
    }
}

/// 驱动的延时接口。初始化只在开机跑一次,阻塞延时足够。
struct DelayTimer;

impl PanelTimer for DelayTimer {
    fn after_millis(milliseconds: u64) -> impl Future<Output = ()> {
        Delay::new().delay_millis(milliseconds as u32);
        ready(())
    }
}
