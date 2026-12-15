#![no_std]
#![no_main]

//! 前面板单板固件。
//!
//! 实现范围是 `docs/PANEL-STANDALONE.md`:电源板与电池板都不连接时的最大能力,
//! 以及两块板缺失时的显式占位。音频只做 I²S 变体,见 `docs/AUDIO-VARIANT.md`。
//!
//! GPIO 分配取自 `hardware/netlist/DESIGN-panel.md` §1.7,编号只在此处出现一次:
//! `GPIO15`=`CS`、`GPIO14`=`RES`、`GPIO10`=`DC`、`GPIO11`=`MOSI`、`GPIO12`=`SCLK`、
//! `GPIO13`=`BLK`、`GPIO16`=`TP_RESET`、`GPIO17`=`CTP_IRQ`、`GPIO8`/`GPIO9`=`I2C2`、
//! `GPIO48`/`GPIO47`=`I2C1` 的 `SDA`/`SCL`、`GPIO4`/`GPIO5`/`GPIO6`/`GPIO7`=音频、
//! `GPIO35`/`GPIO36`=风扇、
//! `GPIO18`/`GPIO33`/`GPIO34`/`GPIO41`=只读状态。
//!
//! `GPIO1`(`PRES`)与 `GPIO2`(`VAP_CTL`)刻意不出现:两者必须保持高阻输入,
//! 见 `docs/PANEL-STANDALONE.md` §4.2。

esp_bootloader_esp_idf::esp_app_desc!();

mod audio;
mod display;
mod eeprom;
mod fan;
mod pinmap;
mod presence;
mod thermal;
mod touch;

use embedded_graphics_core::pixelcolor::Rgb565;
use esp_backtrace as _;
use esp_hal::clock::CpuClock;
use esp_hal::delay::Delay;
use esp_hal::dma::DmaTxBuf;
use esp_hal::gpio::{Input, InputConfig, Level, Output, OutputConfig, Pull};
use esp_hal::i2c::master::{Config as I2cConfig, I2c, SoftwareTimeout};
use esp_hal::i2s::master::{Channels, DataFormat, I2s, TdmConfig};
use esp_hal::main;
use esp_hal::spi::master::Spi;
use esp_hal::time::{Duration, Instant, Rate};
use esp_hal::tsens::{Config as TsensConfig, TemperatureSensor};
use esp_println::println;

use crate::presence::Presence;

/// 主循环节拍。测速靠 1kHz 采样计数边沿,触摸由 IRQ 门控,两者都够用。
const TICK_MILLIS: u32 = 1;

/// 风扇策略周期。
const FAN_TICKS: u32 = 100;

/// 测速上报周期。
const TACH_REPORT_TICKS: u32 = 1_000;

/// 找屏阶段背光的低电平持续节拍。50% 占空比在万用表上读成约 1.6V,既不像低也不像高;
/// 拉长低电平,表笔落在哪个节点,读数就明确停在 0V 或 3.3V。
const BACKLIGHT_LOW_TICKS: u32 = 5_000;

/// 找屏阶段背光的高电平持续节拍。
const BACKLIGHT_HIGH_TICKS: u32 = 1_000;

/// 触摸复位释放后的等待时间,让控制器完成自检。
const TOUCH_BOOT_MILLIS: u32 = 50;

/// `BLK` 连通性自检的保持时间。够万用表读出稳态,又不至于明显拖慢启动。
const BLK_PROBE_MILLIS: u32 = 3_000;

/// `BLK` 上拉探针的保持时间。用来分辨「悬空」与「对地短路」,不需要读数时间。
const BLK_PULLUP_MILLIS: u32 = 300;

/// 两只对照探针的保持时间。
const CONTROL_PROBE_MILLIS: u32 = 100;

/// 探针读数转成日志文本。
fn level(high: bool) -> &'static str {
    if high {
        "high"
    } else {
        "low"
    }
}

/// 两条 I²C 总线共用的配置:100kHz + 按字节的软件超时。
///
/// 器件缺失时地址 NACK 立刻返回,不需要额外保护;但 FFC 半插或总线被外部拉死时
/// SDA/SCL 会停在中间状态,而 ESP32-S3 的硬件总线超时默认关闭,传输会在那儿
/// 一直自旋。按字节限时把这类访问变成错误返回,主循环照常继续。
fn i2c_config() -> I2cConfig {
    I2cConfig::default().with_software_timeout(SoftwareTimeout::PerByte(Duration::from_millis(1)))
}

#[main]
fn main() -> ! {
    let peripherals = esp_hal::init(esp_hal::Config::default().with_cpu_clock(CpuClock::max()));
    let delay = Delay::new();

    // 1. 音频安全态先建立:`SD_MODE`(`GPIO7`)拉低,`GPIO6` 交给 I²S 外设输出静音位流。
    //    这两步必须早于任何慢速初始化,见 `docs/AUDIO-VARIANT.md` §4.2 与 §五。
    let sd_mode = Output::new(peripherals.GPIO7, Level::Low, OutputConfig::default());
    let i2s = I2s::new(
        peripherals.I2S0,
        peripherals.DMA_CH0,
        TdmConfig::new_tdm_philips()
            .with_sample_rate(Rate::from_hz(audio::SAMPLE_RATE_HZ))
            .with_data_format(DataFormat::Data16Channel16)
            .with_channels(Channels::STEREO),
    )
    .expect("I2S0 configuration is static and valid");
    // 本板只发不收:`TdmConfig` 两个方向都会申请时钟,接收侧立刻放掉。
    drop(i2s.i2s_rx);
    // `dma_buffers!` 会剥掉对齐包装,这里要的是 `DmaTxBuf::new` 接受的对齐切片。
    let (audio_buffer, audio_descriptors) =
        esp_hal::dma_buffers_impl!(audio::BUFFER_BYTES, esp_hal::dma::CHUNK_SIZE);
    let audio_tx = i2s
        .i2s_tx
        .with_bclk(peripherals.GPIO4)
        .with_ws(peripherals.GPIO5)
        .with_dout(peripherals.GPIO6)
        .build();
    let audio_buffer = DmaTxBuf::new(audio_descriptors, audio_buffer)
        .expect("chime buffer is a whole number of DMA chunks");
    let mut audio = audio::Audio::new(audio_tx, sd_mode, audio_buffer);

    // 2. 背光默认关断。建 `Output` 之前先用一对探针判定 `BLK` 焊盘与这条网络的关系,
    //    两次都只动引脚内部上下拉(典型 45kΩ),完全不碰输出级:
    //    - 下拉:网络上有 10kΩ 上拉到 `3V3`,焊盘若真在网上,分压约 2.7V,高于
    //      `VIH` 的 0.75 × VDD ≈ 2.48V,读高;焊盘脱网才会被 45kΩ 按到地。
    //    - 上拉:焊盘悬空时被 45kΩ 抬到 `3V3`,读高;只有被别处硬拉到地才读低。
    //    于是「下拉低 + 上拉高」是脱网悬空,「两条都低」是对地短路。
    //    对照打在 `GPIO46` 上:网表里该脚空置,焊盘确实悬空,内部下拉必须读低、
    //    上拉必须读高;两条都对不上就说明上下拉本身没生效,这次判定作废。
    {
        let control_pull_down = {
            let mut pin = Input::new(
                unsafe { esp_hal::gpio::AnyPin::steal(46) },
                InputConfig::default().with_pull(Pull::Down),
            );
            delay.delay_millis(CONTROL_PROBE_MILLIS);
            let high = pin.is_high();
            pin.apply_config(&InputConfig::default());
            high
        };
        let control_pull_up = {
            let mut pin = Input::new(
                unsafe { esp_hal::gpio::AnyPin::steal(46) },
                InputConfig::default().with_pull(Pull::Up),
            );
            delay.delay_millis(CONTROL_PROBE_MILLIS);
            let high = pin.is_high();
            pin.apply_config(&InputConfig::default());
            high
        };

        println!(
            "blk: control gpio46 pull-down={} pull-up={}",
            level(control_pull_down),
            level(control_pull_up)
        );
    }

    let blk_pull_down = {
        println!(
            "blk: pull-down window opens for {}ms, meter the BLK net now",
            BLK_PROBE_MILLIS
        );
        let mut probe = Input::new(
            unsafe { esp_hal::gpio::AnyPin::steal(13) },
            InputConfig::default().with_pull(Pull::Down),
        );
        delay.delay_millis(BLK_PROBE_MILLIS);
        let high = probe.is_high();
        probe.apply_config(&InputConfig::default());
        high
    };
    let blk_pull_up = {
        let mut probe = Input::new(
            unsafe { esp_hal::gpio::AnyPin::steal(13) },
            InputConfig::default().with_pull(Pull::Up),
        );
        delay.delay_millis(BLK_PULLUP_MILLIS);
        let high = probe.is_high();
        probe.apply_config(&InputConfig::default());
        high
    };
    println!(
        "blk: {}ms pull-down={} {}ms pull-up={} => {}",
        BLK_PROBE_MILLIS,
        level(blk_pull_down),
        BLK_PULLUP_MILLIS,
        level(blk_pull_up),
        match (blk_pull_down, blk_pull_up) {
            (true, _) => "pad sits on the BLK net",
            (false, true) => "pad floats, the BLK net does not reach it",
            (false, false) => "pad is held low, shorted to ground",
        }
    );

    let mut backlight = Output::new(peripherals.GPIO13, Level::High, OutputConfig::default());
    // `FAN_EN` 上电已由 10kΩ 上拉使能,固件接管后保持使能。
    let mut fan_enable = Output::new(peripherals.GPIO36, Level::High, OutputConfig::default());

    // 3. 过 `CS`/`RES`/`TP_RESET` 的上电毛刺窗口,见 `docs/DISPLAY-TOUCH.md` §四。
    delay.delay_micros(pinmap::POWER_ON_GLITCH_MICROS);

    // 4. 屏:SPI2 + 直连 `CS`/`DC`/`RES`。
    let spi = Spi::new(peripherals.SPI2, display::Display::spi_config())
        .expect("SPI2 configuration is static and valid")
        .with_sck(peripherals.GPIO12)
        .with_mosi(peripherals.GPIO11);
    let mut display = display::Display::new(
        spi,
        Output::new(peripherals.GPIO10, Level::Low, OutputConfig::default()),
        Output::new(peripherals.GPIO15, Level::High, OutputConfig::default()),
        Output::new(peripherals.GPIO14, Level::Low, OutputConfig::default()),
    );
    let init_started = Instant::now();
    let display_ready = match display.init() {
        Ok(()) => true,
        Err(_) => {
            println!("display: GC9307 init failed");
            false
        }
    };
    println!("display: init in {:?}", init_started.elapsed());
    if display_ready {
        // 找屏阶段先填白:屏亮与不亮因此一眼可分,不用看黑底上的暗纹。
        let fill_started = Instant::now();
        let _ = display.fill(Rgb565::new(31, 63, 31));
        println!("display: white fill in {:?}", fill_started.elapsed());
    }

    // 5. 触摸:`TP_RESET` 先保持复位,初始化 `I2C2` 后再释放并探测。
    let mut touch_reset = Output::new(peripherals.GPIO16, Level::Low, OutputConfig::default());
    let i2c2 = I2c::new(peripherals.I2C0, i2c_config())
        .expect("I2C0 configuration is static and valid")
        .with_sda(peripherals.GPIO8)
        .with_scl(peripherals.GPIO9);
    let touch_irq = Input::new(
        peripherals.GPIO17,
        InputConfig::default().with_pull(Pull::Up),
    );

    touch_reset.set_high();
    delay.delay_millis(TOUCH_BOOT_MILLIS);

    let mut touch = touch::Touch::new(i2c2, touch_irq, display::panel_size());

    // 控制器不在場时不保留句柄:主循环因此既不会读这条总线,也不会把缺失当成
    // 「一直没触摸」。模组要接上必须重新上电,本阶段不做热插拔重探。
    let mut touch = match touch.probe() {
        Ok(()) => Some(touch),
        Err(_) => {
            println!(
                "touch: no CST816D at 0x{:02x}; touch input disabled until reset",
                pinmap::TOUCH_ADDRESS
            );
            None
        }
    };

    // 6. `I2C1`:EEPROM 与电源板的在場判定。板不在場时探测失败即判缺失。
    let mut i2c1 = I2c::new(peripherals.I2C1, i2c_config())
        .expect("I2C1 configuration is static and valid")
        .with_sda(peripherals.GPIO48)
        .with_scl(peripherals.GPIO47);

    let mut eeprom_head = [0_u8; 2];
    let eeprom_read = eeprom::read(&mut i2c1, 0x0000, &mut eeprom_head);
    let eeprom_present = eeprom_read.is_ok();
    match eeprom_read {
        Ok(()) => println!("eeprom 0x50: head {:02x?}", eeprom_head),
        Err(error) => println!("eeprom 0x50: read failed: {:?}", error),
    }
    let power_board = presence::probe(&mut i2c1, pinmap::INA226_ADDRESS, 0x00);

    // 7. 其余只读输入:两条 FFC 链路与输出口状态。方向固定为输入,不驱动。
    let _chrg_ok = Input::new(peripherals.GPIO18, InputConfig::default());
    let _i2c1_int = Input::new(peripherals.GPIO33, InputConfig::default());
    let _bms_int = Input::new(peripherals.GPIO34, InputConfig::default());
    let _usb2_pg = Input::new(peripherals.GPIO41, InputConfig::default());

    // 8. 风扇与测速。
    let mut tach = fan::Tach::new(Input::new(
        peripherals.GPIO35,
        InputConfig::default().with_pull(Pull::Up),
    ));
    let mut fan_policy = fan::Policy::new();
    let mut thermal = thermal::Thermal::new(
        TemperatureSensor::new(peripherals.TSENS, TsensConfig::default())
            .expect("TSENS configuration is static and valid"),
    );

    println!(
        "panel: display={} touch={} eeprom={}",
        display_ready,
        touch.is_some(),
        eeprom_present
    );
    println!(
        "panel: power_board={} bms={}",
        presence_name(power_board),
        presence_name(presence::BMS)
    );

    // 9. 音频自检音(有限段)播完即停,随后进入找屏阶段。
    audio.poll();
    backlight.set_low();
    let mut backlight_on = true;
    let mut backlight_wait: u32 = 0;

    let mut ticks: u32 = 0;
    let mut tach_total: u32 = 0;
    let mut die_celsius: f32 = 0.0;

    loop {
        delay.delay_millis(TICK_MILLIS);
        ticks = ticks.wrapping_add(1);

        tach.poll();
        audio.poll();

        if let Some(touch) = touch.as_mut() {
            if let Some(reading) = touch.poll() {
                match reading.point {
                    Some((x, y)) => println!("touch: press x={} y={}", x, y),
                    None if reading.contact => println!(
                        "touch: press raw=({}, {}) outside panel",
                        reading.snapshot.raw_x, reading.snapshot.raw_y
                    ),
                    None => println!("touch: release"),
                }
            }
        }

        if ticks % FAN_TICKS == 0 {
            die_celsius = thermal.read();
            let enabled = fan_policy.update(Some(die_celsius), false, false);
            if enabled {
                fan_enable.set_high();
            } else {
                fan_enable.set_low();
            }
        }

        // 找屏阶段把背光做成 5s 低 / 1s 高:模组、开关管、16P 第 2 触点任一段通,
        // 屏都会跟着一亮一灭;全黑则说明这几段都没电。
        if backlight_wait == 0 {
            backlight_on = !backlight_on;
            if backlight_on {
                backlight.set_low();
            } else {
                backlight.set_high();
            }
            backlight_wait = if backlight_on {
                BACKLIGHT_LOW_TICKS
            } else {
                BACKLIGHT_HIGH_TICKS
            };

            // 与背光同相翻转整屏:背光完全不亮时,借着外部光源仍能看出画面在动,
            // 因此「屏没数据」与「背光没电」可以分开判定。
            if display_ready {
                let color = if backlight_on {
                    Rgb565::new(31, 63, 31)
                } else {
                    Rgb565::new(31, 0, 0)
                };
                let _ = display.fill(color);
            }

            println!(
                "backlight: {} image={}",
                if backlight_on { "on" } else { "off" },
                if backlight_on { "white" } else { "red" }
            );
        }
        backlight_wait -= 1;

        if ticks % TACH_REPORT_TICKS == 0 {
            let pulses = tach.take_pulses();
            tach_total = tach_total.wrapping_add(pulses);
            println!(
                "fan: tach_edges={} total={} enabled={} die_c={:.1} calibrated={}",
                pulses,
                tach_total,
                fan_policy.enabled(),
                die_celsius,
                thermal.is_calibrated()
            );
        }
    }
}

fn presence_name(presence: Presence) -> &'static str {
    match presence {
        Presence::Present => "present",
        Presence::Absent => "absent",
        Presence::Unknown => "unknown",
    }
}
