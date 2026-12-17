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

use core::cell::Cell;
use core::future::{pending, Future};
use core::pin::pin;
use core::task::{Context, Poll, RawWaker, RawWakerVTable, Waker};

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

/// 点击切换的整屏颜色。第一项是上电初始色。
const PALETTE: [(Rgb565, &str); 5] = [
    (Rgb565::new(31, 63, 31), "white"),
    (Rgb565::new(31, 0, 0), "red"),
    (Rgb565::new(0, 63, 0), "green"),
    (Rgb565::new(0, 0, 31), "blue"),
    (Rgb565::new(31, 40, 0), "amber"),
];

/// 复位释放到触摸控制器可应答的时间。手册 `Tron` 为复位后重初始化 100ms 下限。
const TOUCH_BOOT_MILLIS: u32 = 150;

/// 首次探测的额外重试次数与间隔。`Tron` 只是下限,单次 NACK 不等于器件不在。
const TOUCH_PROBE_ATTEMPTS: u32 = 4;
const TOUCH_RETRY_MILLIS: u32 = 100;

/// 两条 I²C 总线共用的配置:100kHz + 按字节的软件超时。
///
/// 器件缺失时地址 NACK 立刻返回,不需要额外保护;但 FFC 半插或总线被外部拉死时
/// SDA/SCL 会停在中间状态,而 ESP32-S3 的硬件总线超时默认关闭,传输会在那儿
/// 一直自旋。按字节限时把这类访问变成错误返回,主循环照常继续。
fn i2c_config() -> I2cConfig {
    I2cConfig::default().with_software_timeout(SoftwareTimeout::PerByte(Duration::from_millis(1)))
}

/// 空 waker:触摸任务由主循环每 1ms 推一次,事件靠硬件锁存而不是靠唤醒。
fn noop_waker() -> Waker {
    const VTABLE: RawWakerVTable = RawWakerVTable::new(
        |_| RawWaker::new(core::ptr::null(), &VTABLE),
        |_| {},
        |_| {},
        |_| {},
    );
    // SAFETY:`RawWaker` 只带一个空指针,四个操作都不解引用,满足契约。
    unsafe { Waker::from_raw(RawWaker::new(core::ptr::null(), &VTABLE)) }
}

/// 把启动阶段几个立即完成的异步调用跑完。
fn block_on<F: Future>(fut: F) -> F::Output {
    let waker = noop_waker();
    let mut cx = Context::from_waker(&waker);
    let mut fut = pin!(fut);
    loop {
        if let Poll::Ready(value) = fut.as_mut().poll(&mut cx) {
            return value;
        }
    }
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

    // 2. 背光默认关断。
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

    // 5. 触摸:`TP_RESET` 上电复位一次,之后固定在高电平,运行期不再拉低。
    //
    //    手册 §7.2:进入 Sleep Mode 后只有复位脚能把它切回 Dynamic Mode,所以上电
    //    这一次复位是必要的。低电平保持 30ms(手册 `Trst` 只要求 ≥0.1ms,取厂商
    //    驱动的 30ms),释放后等 `Tron`(取 150ms)。实测该线拉低时芯片确实掉出总线
    //    (NACK),释放后恢复应答,确认这条线接在芯片的 `RST` 上。
    let mut touch_reset = Output::new(peripherals.GPIO16, Level::Low, OutputConfig::default());
    delay.delay_millis(30);
    touch_reset.set_high();
    let touch_irq = Input::new(
        peripherals.GPIO17,
        InputConfig::default().with_pull(Pull::Up),
    );

    delay.delay_millis(TOUCH_BOOT_MILLIS);
    // 只绑定一次,保证这条线在整个运行期都是推挽高电平。
    let _touch_reset = touch_reset;

    let i2c2 = I2c::new(peripherals.I2C0, i2c_config())
        .expect("I2C0 configuration is static and valid")
        .with_sda(peripherals.GPIO8)
        .with_scl(peripherals.GPIO9)
        .into_async();

    let mut touch_irq = touch_irq;
    let mut candidate = touch::Touch::new(i2c2, display::panel_size());
    // 控制器不在場时不保留句柄:主循环因此既不会读这条总线,也不会把缺失当成
    // 「一直没触摸」。模组要接上必须重新上电,本阶段不做热插拔重探。
    //
    // 单次 NACK 不等于器件不在:手册 `Tron` 是复位后重初始化 100ms 的下限,实际
    // 可能更久,所以按固定间隔重试,并在日志里记下第几次应答。
    let mut touch = None;
    for attempt in 1..=TOUCH_PROBE_ATTEMPTS {
        match block_on(candidate.probe()) {
            Ok(()) => {
                println!("touch: CST816D answered on attempt {}", attempt);
                match block_on(candidate.configure()) {
                    Ok(()) => println!("touch: mode registers written"),
                    Err(error) => println!("touch: mode register write failed: {:?}", error),
                }
                touch = Some(candidate);
                break;
            }
            Err(_) if attempt < TOUCH_PROBE_ATTEMPTS => {
                delay.delay_millis(TOUCH_RETRY_MILLIS);
            }
            Err(_) => {
                println!(
                    "touch: no CST816D at 0x{:02x} after {} probes; touch input disabled until reset",
                    pinmap::TOUCH_ADDRESS, TOUCH_PROBE_ATTEMPTS
                );
            }
        }
    }

    // 6. `I2C1`:EEPROM 与电源板的在場判定。板不在場时探测失败即判缺失。
    //
    //    网表把 `SDA` 放在第 36 脚、`SCL` 放在第 37 脚;数据手册引脚表把这两脚列为
    //    `GPIO48`/`GPIO47`,因此 `SDA` = `GPIO48`、`SCL` = `GPIO47`。同一份手册的
    //    脚注写成「`SPICLK_N` and `SPICLK_P` (`GPIO47` and `GPIO48`)」,列举顺序与引脚
    //    表相反,照脚注接会把两线交换。2026-12-15 实机两种接法各测一次:`0x50` 只在
    //    `GPIO48` 作 `SDA` 时应答,与引脚表一致。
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
    // 两块外板经 I²C1 探测:缓存状态,按周期重探(见 presence.rs)。
    let mut boards =
        presence::Tracker::new(&mut i2c1, pinmap::INA226_ADDRESS, presence::BMS_ADDRESS);

    // 7. 其余只读输入:两条 FFC 链路与输出口状态。方向固定为输入,不驱动。
    let _chrg_ok = Input::new(peripherals.GPIO18, InputConfig::default());
    let _i2c1_int = Input::new(peripherals.GPIO33, InputConfig::default());
    let _bms_int = Input::new(peripherals.GPIO34, InputConfig::default());
    // 输出口 `HUSB305` 的 `STAT` 是开漏输出,排阻上拉在本板;只读不驱动。
    let usb2_stat = Input::new(peripherals.GPIO41, InputConfig::default());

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
        presence_name(boards.power()),
        presence_name(boards.bms())
    );

    // 9. 音频自检音有限段播完即停;背光常亮,整屏颜色由点击切换。
    audio.poll();
    backlight.set_low();
    let pending_color: Cell<Option<usize>> = Cell::new(None);

    // 触摸任务:等 `CTP_IRQ` 下降沿(GPIO 中断锁存,不会漏边沿),再异步读报文。
    // 接触边沿由 crate 的 `TouchState` 判定,一次按下只切一次颜色。
    let mut touch_task = pin!(async {
        // 换色只登记,不在这个任务里做:整屏填充要 55ms,而填充期间 IRQ 监听是开着的,
        // 抬手边沿靠中断锁存,不会因为慢动作丢失。
        let mut color_index = 0_usize;
        loop {
            match touch.as_mut() {
                Some(device) => {
                    touch_irq.wait_for_falling_edge().await;
                    if let Some(reading) = device.read().await {
                        if reading.pressed {
                            color_index = (color_index + 1) % PALETTE.len();
                            pending_color.set(Some(color_index));
                            match reading.point {
                                Some((x, y)) => println!(
                                    "tap: x={} y={} color={}",
                                    x, y, PALETTE[color_index].1
                                ),
                                None => println!("tap: color={}", PALETTE[color_index].1),
                            }
                        }
                    }
                }
                None => pending::<()>().await,
            }
        }
    });
    let waker = noop_waker();
    let mut cx = Context::from_waker(&waker);

    let mut ticks: u32 = 0;
    let mut tach_total: u32 = 0;
    let mut die_celsius: f32 = 0.0;
    let mut usb2_stat_high = usb2_stat.is_high();
    println!("usb2: stat={}", level_text(usb2_stat_high));

    loop {
        delay.delay_millis(TICK_MILLIS);
        ticks = ticks.wrapping_add(1);

        tach.poll();
        audio.poll();

        // 每 1ms 推进一次触摸任务:无事件时立即返回,有事件时完成读取。
        let _ = touch_task.as_mut().poll(&mut cx);
        if let Some(index) = pending_color.take() {
            if display_ready {
                let _ = display.fill(PALETTE[index].0);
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

        // 外板在場:到点重探,状态翻转才打印。
        if let Some((power, bms)) = boards.tick(&mut i2c1, ticks.wrapping_mul(TICK_MILLIS)) {
            println!(
                "panel: power_board={} bms={}",
                presence_name(power),
                presence_name(bms)
            );
        }

        // `HUSB305` 的 `STAT` 只在变化时打印;1s 汇总里也带一份。
        if ticks % TACH_REPORT_TICKS == 0 {
            let pulses = tach.take_pulses();
            tach_total = tach_total.wrapping_add(pulses);
            let stat_high = usb2_stat.is_high();
            println!(
                "fan: tach_edges={} total={} enabled={} die_c={:.1} calibrated={} usb2_stat={}",
                pulses,
                tach_total,
                fan_policy.enabled(),
                die_celsius,
                thermal.is_calibrated(),
                level_text(stat_high)
            );
            if stat_high != usb2_stat_high {
                println!(
                    "usb2: stat {} -> {}",
                    level_text(usb2_stat_high),
                    level_text(stat_high)
                );
                usb2_stat_high = stat_high;
            }
        }

        // 每分钟一份在場探测计数,证明重探在跑而不是只在启动时探过一次。
        if ticks % 60_000 == 0 {
            println!(
                "boards: power_board={} bms={} probes={} errors={}",
                presence_name(boards.power()),
                presence_name(boards.bms()),
                boards.probes(),
                boards.errors()
            );
        }
    }
}

fn level_text(high: bool) -> &'static str {
    if high {
        "high"
    } else {
        "low"
    }
}

fn presence_name(presence: Presence) -> &'static str {
    match presence {
        Presence::Present => "present",
        Presence::Absent => "absent",
    }
}
