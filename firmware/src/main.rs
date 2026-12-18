#![no_std]
#![no_main]

//! 前面板单板固件。
//!
//! 实现范围是 `docs/PANEL-STANDALONE.md`:电源板与电池板都不连接时的最大能力,
//! 以及两块板缺失时的显式占位。音频只做 I²S 变体,见 `docs/AUDIO-VARIANT.md`。
//!
//! 运行时是 `esp-rtos` + `embassy-executor`:入口是 `async fn main`,各功能各自是
//! 任务,靠 `await` 让出而不是靠一个手动推进的主循环。等中断的地方(`CTP_IRQ` 边沿、
//! I²S 缓冲完成、SPI 与 I²C 事务)一律挂起任务,不空转轮询。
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

use embassy_executor::Spawner;
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_sync::signal::Signal;
use embassy_time::{Duration as AsyncDuration, Ticker, Timer};
use embedded_graphics_core::pixelcolor::Rgb565;
use esp_backtrace as _;
use esp_hal::clock::CpuClock;
use esp_hal::delay::Delay;
use esp_hal::dma::DmaTxBuf;
use esp_hal::gpio::{Input, InputConfig, Level, Output, OutputConfig, Pull};
use esp_hal::i2c::master::{Config as I2cConfig, I2c, SoftwareTimeout};
use esp_hal::i2s::master::{Channels, DataFormat, I2s, TdmConfig};
use esp_hal::spi::master::Spi;
use esp_hal::time::{Duration, Instant, Rate};
use esp_hal::timer::timg::TimerGroup;
use esp_hal::tsens::{Config as TsensConfig, TemperatureSensor};
use esp_println::println;

use crate::presence::Presence;

/// 寄存器与报文区共用的 I²C 配置:100kHz + 按字节的软件超时。
///
/// 器件缺失时地址 NACK 立刻返回,不需要额外保护;但 FFC 半插或总线被外部拉死时
/// SDA/SCL 会停在中间状态,而 ESP32-S3 的硬件总线超时默认关闭,传输会在那儿
/// 一直自旋。按字节限时把这类访问变成错误返回,任务照常继续。
fn i2c_config() -> I2cConfig {
    I2cConfig::default().with_software_timeout(SoftwareTimeout::PerByte(Duration::from_millis(1)))
}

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

/// 触摸报文读取失败时的重试次数与间隔。
const TOUCH_READ_RETRIES: u32 = 3;
const TOUCH_READ_RETRY_MILLIS: u64 = 1;

/// 触摸任务与屏任务之间的颜色槽。`Signal` 覆盖旧值:连点时只保留最新一色,不排队闪回。
static COLOR: Signal<CriticalSectionRawMutex, usize> = Signal::new();

/// 触摸 IRQ 边沿信号:独立监听任务发出,触摸任务负责读取报文。
static TOUCH_EDGE: Signal<CriticalSectionRawMutex, ()> = Signal::new();

/// 测速采样周期。`FAN_TACH` 是开集电极输出,按固定节拍采样数边沿。
const TACH_TICK_MILLIS: u64 = 1;

/// 风扇策略与状态上报周期,以测速节拍为单位。
const FAN_UPDATE_TICKS: u32 = 100;
const STATUS_REPORT_TICKS: u32 = 1_000;

/// 外板在場的重探周期与故障退避。
const BOARDS_PROBE_MILLIS: u64 = 5_000;
const BOARDS_RETRY_MILLIS: u64 = 500;
const BOARDS_ERROR_THRESHOLD: u32 = 3;
/// 每这么多次探测打一行计数,证明重探在跑。
const BOARDS_REPORT_PROBES: u32 = 12;

#[esp_rtos::main]
async fn main(spawner: Spawner) {
    let peripherals = esp_hal::init(esp_hal::Config::default().with_cpu_clock(CpuClock::max()));

    // 调度器要一个定时器源;`TimerGroup` 的 `TIMG0` 不被别处占用。
    let timer_group = TimerGroup::new(peripherals.TIMG0);
    esp_rtos::start(timer_group.timer0);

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
    .expect("I2S0 configuration is static and valid")
    .into_async();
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
    let audio = audio::Audio::new(audio_tx, sd_mode, audio_buffer);

    // 2. 背光默认关断。
    let mut backlight = Output::new(peripherals.GPIO13, Level::High, OutputConfig::default());
    // `FAN_EN` 上电已由 10kΩ 上拉使能,固件接管后保持使能。
    let fan_enable = Output::new(peripherals.GPIO36, Level::High, OutputConfig::default());

    // 3. 过 `CS`/`RES`/`TP_RESET` 的上电毛刺窗口,见 `docs/DISPLAY-TOUCH.md` §四。
    delay.delay_micros(pinmap::POWER_ON_GLITCH_MICROS);

    // 4. 屏:SPI2 + 直连 `CS`/`DC`/`RES`,转异步后填充由 DMA/中断推进。
    let spi = Spi::new(peripherals.SPI2, display::Display::spi_config())
        .expect("SPI2 configuration is static and valid")
        .with_sck(peripherals.GPIO12)
        .with_mosi(peripherals.GPIO11)
        .into_async();
    let mut display = display::Display::new(
        spi,
        Output::new(peripherals.GPIO10, Level::Low, OutputConfig::default()),
        Output::new(peripherals.GPIO15, Level::High, OutputConfig::default()),
        Output::new(peripherals.GPIO14, Level::Low, OutputConfig::default()),
    );
    let init_started = Instant::now();
    let mut display_ready = match display.init().await {
        Ok(()) => true,
        Err(error) => {
            println!("display: GC9307 init failed: {:?}", error);
            false
        }
    };
    println!("display: init in {:?}", init_started.elapsed());
    if display_ready {
        // 找屏阶段先填白:屏亮与不亮因此一眼可分,不用看黑底上的暗纹。
        let fill_started = Instant::now();
        match display.fill(Rgb565::new(31, 63, 31)).await {
            Ok(()) => println!("display: white fill in {:?}", fill_started.elapsed()),
            Err(error) => {
                println!("display: white fill failed: {:?}", error);
                display_ready = false;
            }
        }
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
    delay.delay_millis(TOUCH_BOOT_MILLIS);
    // 只绑定一次,保证这条线在整个运行期都是推挽高电平。
    let _touch_reset = touch_reset;

    let i2c2 = I2c::new(peripherals.I2C0, i2c_config())
        .expect("I2C0 configuration is static and valid")
        .with_sda(peripherals.GPIO8)
        .with_scl(peripherals.GPIO9)
        .into_async();

    let mut candidate = touch::Touch::new(i2c2, display::panel_size());
    // 控制器不在場时不保留句柄:触摸任务因此既不会读这条总线,也不会把缺失当成
    // 「一直没触摸」。模组要接上必须重新上电,本阶段不做热插拔重探。
    //
    // 单次 NACK 不等于器件不在:手册 `Tron` 是复位后重初始化 100ms 的下限,实际
    // 可能更久,所以按固定间隔重试,并在日志里记下第几次应答。
    let mut touch = None;
    for attempt in 1..=TOUCH_PROBE_ATTEMPTS {
        if candidate.probe().await.is_err() {
            if attempt < TOUCH_PROBE_ATTEMPTS {
                delay.delay_millis(TOUCH_RETRY_MILLIS);
            }
            continue;
        }
        match candidate.chip_id().await {
            Ok(touch::CHIP_ID) => {}
            Ok(id) => {
                println!(
                    "touch: unexpected chip id 0x{:02x} (expected 0x{:02x})",
                    id,
                    touch::CHIP_ID
                );
                if attempt < TOUCH_PROBE_ATTEMPTS {
                    delay.delay_millis(TOUCH_RETRY_MILLIS);
                }
                continue;
            }
            Err(error) => {
                println!("touch: chip id read failed: {:?}", error);
                if attempt < TOUCH_PROBE_ATTEMPTS {
                    delay.delay_millis(TOUCH_RETRY_MILLIS);
                }
                continue;
            }
        }
        println!("touch: CST816D answered on attempt {}", attempt);
        match candidate.configure().await {
            Ok(()) => {
                println!("touch: mode registers written");
                touch = Some(candidate);
                break;
            }
            Err(error) => {
                println!("touch: mode register write failed: {:?}", error);
                if attempt < TOUCH_PROBE_ATTEMPTS {
                    delay.delay_millis(TOUCH_RETRY_MILLIS);
                }
            }
        }
    }
    if touch.is_none() {
        println!(
            "touch: no configured CST816D at 0x{:02x} after {} probes; touch input disabled until reset",
            pinmap::TOUCH_ADDRESS, TOUCH_PROBE_ATTEMPTS
        );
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
        .with_scl(peripherals.GPIO47)
        .into_async();

    let mut eeprom_head = [0_u8; 2];
    let eeprom_read = eeprom::read(&mut i2c1, 0x0000, &mut eeprom_head).await;
    let eeprom_present = eeprom_read.is_ok();
    match eeprom_read {
        Ok(()) => println!("eeprom 0x50: head {:02x?}", eeprom_head),
        Err(error) => println!("eeprom 0x50: read failed: {:?}", error),
    }
    // 两块外板经 I²C1 探测:缓存状态,由 `boards_task` 按周期重探。
    let boards =
        presence::Tracker::new(&mut i2c1, pinmap::INA226_ADDRESS, presence::BMS_ADDRESS).await;

    // 7. 其余只读输入:两条 FFC 链路与输出口状态。方向固定为输入,不驱动。
    let _chrg_ok = Input::new(peripherals.GPIO18, InputConfig::default());
    let _i2c1_int = Input::new(peripherals.GPIO33, InputConfig::default());
    let _bms_int = Input::new(peripherals.GPIO34, InputConfig::default());
    // 输出口 `HUSB305` 的 `STAT` 是开漏输出,排阻上拉在本板;只读不驱动。
    let usb2_stat = Input::new(peripherals.GPIO41, InputConfig::default());

    // 8. 风扇与测速。
    let tach = fan::Tach::new(Input::new(
        peripherals.GPIO35,
        InputConfig::default().with_pull(Pull::Up),
    ));
    let fan_policy = fan::Policy::new();
    let thermal = thermal::Thermal::new(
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

    // 9. 屏初始化成功才点亮背光并保持常亮;初始化失败时背光保持关断。
    if display_ready {
        backlight.set_low();
    }

    // 触摸任务:等 `CTP_IRQ` 下降沿(GPIO 中断锁存,不会漏边沿),再异步读报文。
    // 接触边沿由 crate 的 `TouchState` 判定,一次按下只切一次颜色。
    if let Some(device) = touch {
        let irq = Input::new(
            peripherals.GPIO17,
            InputConfig::default().with_pull(Pull::Up),
        );
        spawner.spawn(touch_irq_task(irq).expect("one touch irq task"));
        spawner.spawn(touch_task(device).expect("one touch task"));
    }

    // 屏任务只做换色:填充是异步 SPI,期间触摸任务照常等边沿。
    if display_ready {
        spawner.spawn(display_task(display).expect("one display task"));
    }

    spawner.spawn(
        status_task(tach, fan_policy, thermal, fan_enable, usb2_stat).expect("one status task"),
    );
    spawner.spawn(boards_task(i2c1, boards).expect("one boards task"));
    spawner.spawn(audio_task(audio).expect("one audio task"));
}

/// 触摸 IRQ:只负责等待 `CTP_IRQ` 下降沿并把边沿交给触摸任务。
#[embassy_executor::task]
async fn touch_irq_task(mut irq: Input<'static>) {
    loop {
        irq.wait_for_falling_edge().await;
        TOUCH_EDGE.signal(());
    }
}

/// 触摸任务:收到边沿后读报文;读取失败按短间隔重试,有效接触边沿才换色。
#[embassy_executor::task]
async fn touch_task(mut device: touch::Touch<'static>) {
    let mut color_index = 0_usize;
    loop {
        TOUCH_EDGE.wait().await;
        let mut reading = None;
        for attempt in 0..TOUCH_READ_RETRIES {
            match device.read().await {
                Some(value) => {
                    reading = Some(value);
                    break;
                }
                None if device.needs_retry() && attempt + 1 < TOUCH_READ_RETRIES => {
                    Timer::after(AsyncDuration::from_millis(TOUCH_READ_RETRY_MILLIS)).await;
                }
                None => break,
            }
        }
        let Some(reading) = reading else {
            continue;
        };
        if !reading.pressed {
            continue;
        }
        let Some((x, y)) = reading.point else {
            continue;
        };
        color_index = (color_index + 1) % PALETTE.len();
        println!("tap: x={} y={} color={}", x, y, PALETTE[color_index].1);
        COLOR.signal(color_index);
    }
}

/// 屏:收到新颜色就整屏填充。
#[embassy_executor::task]
async fn display_task(mut display: display::Display<'static>) {
    loop {
        let index = COLOR.wait().await;
        if display.fill(PALETTE[index].0).await.is_err() {
            println!("display: fill failed");
        }
    }
}

/// 风扇策略、测速与输出口状态。
#[embassy_executor::task]
async fn status_task(
    mut tach: fan::Tach<'static>,
    mut policy: fan::Policy,
    mut thermal: thermal::Thermal<'static>,
    mut fan_enable: Output<'static>,
    usb2_stat: Input<'static>,
) {
    let mut ticker = Ticker::every(AsyncDuration::from_millis(TACH_TICK_MILLIS));
    let mut ticks: u32 = 0;
    let mut tach_total: u32 = 0;
    let mut die_celsius: f32 = 0.0;
    let mut usb2_high = usb2_stat.is_high();
    println!("usb2: stat={}", level_text(usb2_high));

    loop {
        ticker.next().await;
        ticks = ticks.wrapping_add(1);
        tach.poll();

        if ticks % FAN_UPDATE_TICKS == 0 {
            die_celsius = thermal.read();
            let enabled = policy.update(Some(die_celsius), false, false);
            if enabled {
                fan_enable.set_high();
            } else {
                fan_enable.set_low();
            }
        }

        if ticks % STATUS_REPORT_TICKS == 0 {
            let pulses = tach.take_pulses();
            tach_total = tach_total.wrapping_add(pulses);
            let high = usb2_stat.is_high();
            println!(
                "fan: tach_edges={} total={} enabled={} die_c={:.1} calibrated={} usb2_stat={}",
                pulses,
                tach_total,
                policy.enabled(),
                die_celsius,
                thermal.is_calibrated(),
                level_text(high)
            );
            if high != usb2_high {
                println!(
                    "usb2: stat {} -> {}",
                    level_text(usb2_high),
                    level_text(high)
                );
                usb2_high = high;
            }
        }
    }
}

/// 外板在場:定时重探;总线错误累计到阈值就缩短间隔,状态翻转才打印。
#[embassy_executor::task]
async fn boards_task(mut i2c1: I2c<'static, esp_hal::Async>, mut boards: presence::Tracker) {
    let mut probes: u32 = 0;
    loop {
        let wait = if boards.errors() >= BOARDS_ERROR_THRESHOLD {
            BOARDS_RETRY_MILLIS
        } else {
            BOARDS_PROBE_MILLIS
        };
        Timer::after(AsyncDuration::from_millis(wait)).await;

        probes = probes.wrapping_add(1);
        if let Some((power, bms)) = boards.probe_now(&mut i2c1).await {
            println!(
                "panel: power_board={} bms={}",
                presence_name(power),
                presence_name(bms)
            );
        }
        if probes % BOARDS_REPORT_PROBES == 0 {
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

/// 自检音:异步 DMA 播完两段后关断放大器,然后退出任务。
#[embassy_executor::task]
async fn audio_task(audio: audio::Audio<'static>) {
    audio.play().await;
}

fn presence_name(presence: Presence) -> &'static str {
    match presence {
        Presence::Present => "present",
        Presence::Absent => "absent",
    }
}

fn level_text(high: bool) -> &'static str {
    if high {
        "high"
    } else {
        "low"
    }
}
