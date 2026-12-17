#![no_std]
#![no_main]

//! 触摸链路功能探针。
//!
//! 正常地跟 `0x15` 通信:需要时只复位一次,其余时间让 `TP_RESET` 保持高电平。
//! 不做线路试验。

esp_bootloader_esp_idf::esp_app_desc!();

use esp_backtrace as _;
use esp_hal::clock::CpuClock;
use esp_hal::delay::Delay;
use esp_hal::efuse;
use esp_hal::gpio::{AnyPin, Input, InputConfig, Level, Output, OutputConfig, Pull};
use esp_hal::i2c::master::{Config as I2cConfig, I2c, SoftwareTimeout};
use esp_hal::main;
use esp_hal::time::{Duration, Rate};
use esp_println::{print, println};

const ADDRESS: u8 = 0x15;
const CHIP_ID: u8 = 0xA7;

const SDA: u8 = 8;
const SCL: u8 = 9;
const TP_RESET: u8 = 16;
const CTP_IRQ: u8 = 17;

fn level_text(high: bool) -> &'static str {
    if high {
        "high"
    } else {
        "low"
    }
}

fn idle_level(gpio: u8) -> bool {
    let line = Input::new(
        unsafe { AnyPin::steal(gpio) },
        InputConfig::default().with_pull(Pull::Up),
    );
    line.is_high()
}

#[main]
fn main() -> ! {
    let peripherals = esp_hal::init(esp_hal::Config::default().with_cpu_clock(CpuClock::max()));
    let delay = Delay::new();

    println!("board: mac={}", efuse::base_mac_address());

    // 上电复位一次:低脉冲 200ms,释放后等 Tron(>=100ms,取 200ms)。
    let mut touch_reset = Output::new(
        unsafe { esp_hal::peripherals::GPIO16::steal() },
        Level::Low,
        OutputConfig::default(),
    );
    delay.delay_millis(100);
    touch_reset.set_high();
    let _ = TP_RESET;
    delay.delay_millis(100);

    // `CTP_IRQ` 只作输入;空闲被上拉为高。
    let irq = Input::new(
        unsafe { esp_hal::peripherals::GPIO17::steal() },
        InputConfig::default().with_pull(Pull::Up),
    );
    println!(
        "bus: idle sda={} scl={} irq={}",
        level_text(idle_level(SDA)),
        level_text(idle_level(SCL)),
        level_text(irq.is_high())
    );
    println!(
        "pins: sda=GPIO{} scl=GPIO{} reset=high irq=GPIO{}",
        SDA, SCL, CTP_IRQ
    );

    let mut bus = I2c::new(
        peripherals.I2C0,
        I2cConfig::default()
            .with_frequency(Rate::from_khz(100))
            .with_software_timeout(SoftwareTimeout::PerByte(Duration::from_millis(1))),
    )
    .expect("I2C0 configuration is static and valid")
    .with_sda(peripherals.GPIO8)
    .with_scl(peripherals.GPIO9);

    let mut devices = 0_u32;
    for address in 0x08..=0x77_u8 {
        let mut value = [0_u8; 1];
        if bus.write_read(address, &[0x02], &mut value).is_ok() {
            println!("bus: ack 0x{:02x}", address);
            devices += 1;
        }
    }
    println!("bus: {} device(s)", devices);

    let mut id = [0_u8; 1];
    match bus.write_read(ADDRESS, &[CHIP_ID], &mut id) {
        Ok(()) => println!("id: 0x{:02x} (expected 0xb6)", id[0]),
        Err(error) => println!("id: {:?}", error),
    }

    // 判定哪根线真的接在芯片 RST 上:拉低时芯片应掉出总线(NACK),放开等待后回来。
    touch_reset.set_low();
    delay.delay_millis(100);
    let held = bus.write_read(ADDRESS, &[CHIP_ID], &mut id).is_ok();
    touch_reset.set_high();
    delay.delay_millis(300);
    let mut back = [0_u8; 1];
    let released = bus.write_read(ADDRESS, &[CHIP_ID], &mut back).is_ok();
    println!(
        "hold gpio16: ack-while-low={} ack-after-release={} id=0x{:02x}",
        held, released, back[0]
    );

    drop(irq);
    let mut alt = Output::new(
        unsafe { esp_hal::peripherals::GPIO17::steal() },
        Level::High,
        OutputConfig::default(),
    );
    alt.set_low();
    delay.delay_millis(100);
    let held17 = bus.write_read(ADDRESS, &[CHIP_ID], &mut id).is_ok();
    alt.set_high();
    delay.delay_millis(300);
    let rel17 = bus.write_read(ADDRESS, &[CHIP_ID], &mut back).is_ok();
    println!(
        "hold gpio17: ack-while-low={} ack-after-release={} id=0x{:02x}",
        held17, rel17, back[0]
    );
    drop(alt);

    let irq = Input::new(
        unsafe { esp_hal::peripherals::GPIO17::steal() },
        InputConfig::default().with_pull(Pull::Up),
    );

    // 按 CST816D 自己的库(max22-/cst816d)的 begin() 初始化:复位 100/100 后核对
    // ChipID,再写 DisAutoSleep=1、IrqCtl=0x41(点触模式)、IrqPulseWidth=1、
    // NorScanPer=1。此前读到的 IrqCtl 是 0x70,少了 bit0,且 NorScanPer 为 0。
    for (register, value) in [(0xFE_u8, 0x01_u8), (0xFA, 0x41), (0xED, 0x01), (0xEE, 0x01)] {
        let mut before = [0_u8; 1];
        let read = bus.write_read(ADDRESS, &[register], &mut before).is_ok();
        let wrote = bus.write(ADDRESS, &[register, value]).is_ok();
        let mut after = [0_u8; 1];
        let reread = bus.write_read(ADDRESS, &[register], &mut after).is_ok();
        println!(
            "cfg 0x{:02x}: {}=>0x{:02x} (read={} write={} reread={})",
            register, before[0], after[0], read, wrote, reread
        );
    }
    delay.delay_millis(200);

    // 轮询报文区并同时采 IRQ,持续 90 秒。
    println!("poll: start, touch the panel now");
    let start = esp_hal::time::Instant::now();
    let mut last_edge = irq.is_high();
    let mut edges = 0_u32;
    let mut last = [0xff_u8; 7];
    let mut next_alive = 30_000u64;
    while start.elapsed().as_millis() < 900_000 {
        let now_irq = irq.is_high();
        if now_irq != last_edge {
            last_edge = now_irq;
            edges += 1;
        }
        let mut header = [0_u8; 7];
        if bus.write_read(ADDRESS, &[0x00], &mut header).is_ok() && header != last {
            println!(
                "poll: {:?} irq={} edges={} at {}ms",
                header,
                level_text(now_irq),
                edges,
                start.elapsed().as_millis()
            );
            last = header;
        }
        delay.delay_millis(5);
        if start.elapsed().as_millis() >= next_alive {
            next_alive += 30_000;
            println!(
                "poll: alive {}s edges={} last={:?} irq={}",
                start.elapsed().as_millis() / 1000,
                edges,
                last,
                level_text(now_irq)
            );
        }
    }
    println!("poll: done, edges={}", edges);

    // 定论后的静态核对:读一次报文区与 0xFA,把当前状态留在日志里。
    let mut header = [0_u8; 7];
    if bus.write_read(ADDRESS, &[0x00], &mut header).is_ok() {
        println!(
            "final: status=0x{:02x} gesture=0x{:02x} fingers={} raw=({}, {})",
            header[0],
            header[1],
            header[2] & 0x0f,
            ((header[3] as u16 & 0x0f) << 8) | header[4] as u16,
            ((header[5] as u16 & 0x0f) << 8) | header[6] as u16
        );
    }
    loop {
        delay.delay_millis(1_000);
    }
}
