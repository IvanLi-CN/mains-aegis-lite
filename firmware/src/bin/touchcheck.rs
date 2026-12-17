#![no_std]
#![no_main]

//! 触摸链路功能探针。
//!
//! 只做一件事:`TP_RESET` 从加电起保持高电平,然后正常地跟 `0x15` 通信。
//!
//! 不做线路试验,也不打复位脉冲。模组给 `TP_RESET` 并了上拉,主控复位期间该脚是
//! 高阻,所以芯片从加电起就在工作态;主控接管后再拉低一次,等于把一颗已经初始化好
//! 的芯片推进未定义状态。探针因此只保证这一条线的不变式,其余全部交给正常的 I2C。

esp_bootloader_esp_idf::esp_app_desc!();

use esp_backtrace as _;
use esp_hal::clock::CpuClock;
use esp_hal::delay::Delay;
use esp_hal::efuse;
use esp_hal::gpio::{AnyPin, Input, InputConfig, Level, Output, OutputConfig, Pull};
use esp_hal::i2c::master::{Config as I2cConfig, I2c, SoftwareTimeout};
use esp_hal::main;
use esp_hal::time::{Duration, Rate};
use esp_println::println;

/// 触摸控制器的 7 位地址、芯片 ID 寄存器与报文区起点。
const ADDRESS: u8 = 0x15;
const CHIP_ID: u8 = 0xA7;
const TOUCH_REGISTER: u8 = 0x01;
const TOUCH_LEN: usize = 6;

/// 引脚取自 `hardware/netlist/DESIGN-panel.md` §七:经 16P 到屏模组。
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

/// 只读地看一眼某条线的空闲电平。上拉由本板 4.7kΩ 提供,内部上拉只是兜底。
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

    // 接管即拉高,整个运行期不再动它。
    let _touch_reset = Output::new(
        unsafe { esp_hal::peripherals::GPIO16::steal() },
        Level::High,
        OutputConfig::default(),
    );
    let _ = TP_RESET;

    // 这条线只作输入;`CTP_IRQ` 由模组推低表示有待读报文。
    let irq = Input::new(
        unsafe { esp_hal::peripherals::GPIO17::steal() },
        InputConfig::default().with_pull(Pull::Up),
    );

    delay.delay_millis(200);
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

    // 报文只在变化时打一行;IRQ 一并记下,方便分辨「没报点」与「报点没被读到」。
    let mut last: Option<[u8; TOUCH_LEN + 1]> = None;
    let mut errors = 0_u32;
    loop {
        let mut report = [0_u8; TOUCH_LEN];
        match bus.write_read(ADDRESS, &[TOUCH_REGISTER], &mut report) {
            Ok(()) => {
                let mut now = [0_u8; TOUCH_LEN + 1];
                now[..TOUCH_LEN].copy_from_slice(&report);
                now[TOUCH_LEN] = u8::from(irq.is_high());
                if last != Some(now) {
                    last = Some(now);
                    println!(
                        "touch: gesture=0x{:02x} fingers={} raw=({}, {}) irq={} errors={}",
                        report[0],
                        report[1] & 0x0f,
                        ((report[2] as u16 & 0x0f) << 8) | report[3] as u16,
                        ((report[4] as u16 & 0x0f) << 8) | report[5] as u16,
                        level_text(now[TOUCH_LEN] == 1),
                        errors
                    );
                }
            }
            Err(error) => {
                errors += 1;
                if errors % 50 == 1 {
                    println!("read: {:?} ({} error(s) so far)", error, errors);
                }
            }
        }
        delay.delay_millis(20);
    }
}
