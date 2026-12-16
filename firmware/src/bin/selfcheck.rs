#![no_std]
#![no_main]

//! 连通性自检固件。
//!
//! 与主固件分开编译(见 docs/solutions/bring-up/gpio-net-selfcheck.md),不初始化
//! 任何外设:屏、触摸、EEPROM、音频、风扇全都不参与,缺件也跑得完一轮。
//!
//! 做法是把芯片内部上下拉当探针。每条网络在板上有一只外部电阻:上拉到 3V3 或
//! 下拉到 GND。内部电阻是 RPD/RPU 典型 45kΩ,与外部 4.7kΩ 或 10kΩ 组成分压:
//! 外部上拉 10kΩ 时分压约 2.7V,高于 VIH(0.75 x VDD 约 2.48V),读回高;
//! 外部下拉 10kΩ 时分压约 0.6V,读回低。于是「反向拉一下能不能拉回去」就等价于
//! 「那只电阻与它的焊点通不通」,不需要万用表。
//!
//! GPIO 编号取自 hardware/netlist/DESIGN-panel.md 的引脚表;外部电阻的方向取自
//! hardware/netlist/panel.enet 里每只 8 脚排阻的引脚网络。两侧都是权威,
//! 改动任一处都要同步本文件。

esp_bootloader_esp_idf::esp_app_desc!();

use esp_backtrace as _;
use esp_hal::clock::CpuClock;
use esp_hal::delay::Delay;
use esp_hal::efuse;
use esp_hal::gpio::{AnyPin, DriveStrength, Input, InputConfig, Level, Output, OutputConfig, Pull};
use esp_hal::i2c::master::{Config as I2cConfig, I2c, SoftwareTimeout};
use esp_hal::main;
use esp_hal::time::{Duration, Rate};
use esp_println::{print, println};

/// 换过上下拉后的建立时间。网络只有几十 pF、内部电阻 45kΩ,1ms 已远超 RC 时间。
const SETTLE_MILLIS: u32 = 1;

/// 全量报告的重复周期。返工后不必重新烧写,看下一轮就够。
const REPORT_PERIOD_MILLIS: u32 = 5_000;

/// 触摸复位释放后的等待时间。手册 `Tron` 为复位后重初始化 100ms 下限,取 300ms
/// 以覆盖模组侧 RC 与器件个体差异。
const TOUCH_SETTLE_MILLIS: u32 = 300;

/// 触摸复位低脉冲宽度。手册 `Trst` 只有 0.1ms 下限,这里取 20ms:模组侧的
/// 强上拉可能带 RC,短脉冲在触点上未必成形。
const TOUCH_RESET_LOW_MILLIS: u32 = 20;

/// 网络上那只外部电阻的方向与阻值。阻值只用于日志,判据只看方向。
#[derive(Clone, Copy)]
enum External {
    /// 上拉到 3V3。
    Up(&'static str),
    /// 下拉到 GND。
    Down(&'static str),
}

struct Net {
    gpio: u8,
    name: &'static str,
    external: External,
    /// 当前装配下可能主动按住这条网络的东西。读低时用来区分「电阻没到位」与
    /// 「有源器件在拉」,两者处理方式完全不同。
    driver: &'static str,
}

const NETS: &[Net] = &[
    // 屏与触摸经 16P;模组不在时这几条只剩排阻与触点。
    Net {
        gpio: 8,
        name: "I2C2_SDA",
        external: External::Up("4.7k"),
        driver: "display module",
    },
    Net {
        gpio: 9,
        name: "I2C2_SCL",
        external: External::Up("4.7k"),
        driver: "display module",
    },
    Net {
        gpio: 17,
        name: "CTP_IRQ",
        external: External::Up("4.7k"),
        driver: "display module",
    },
    Net {
        gpio: 15,
        name: "CS",
        external: External::Up("10k"),
        driver: "display module",
    },
    Net {
        gpio: 14,
        name: "RES",
        external: External::Down("10k"),
        driver: "display module",
    },
    Net {
        gpio: 16,
        name: "TP_RESET",
        external: External::Down("10k"),
        driver: "display module",
    },
    Net {
        gpio: 13,
        name: "BLK",
        external: External::Up("10k"),
        driver: "backlight gate",
    },
    // I2C1 上挂 EEPROM 与另外两块板;那两块不在场时只剩排阻。
    Net {
        gpio: 48,
        name: "I2C1_SDA",
        external: External::Up("4.7k"),
        driver: "eeprom",
    },
    Net {
        gpio: 47,
        name: "I2C1_SCL",
        external: External::Up("4.7k"),
        driver: "eeprom",
    },
    Net {
        gpio: 18,
        name: "CHRG_OK",
        external: External::Up("4.7k"),
        driver: "power board",
    },
    Net {
        gpio: 33,
        name: "I2C1_INT",
        external: External::Up("4.7k"),
        driver: "power board open drain",
    },
    Net {
        gpio: 34,
        name: "BMS_BTP_INT",
        external: External::Up("4.7k"),
        driver: "bms",
    },
    // 风扇与按键在外壳或电源板上,不接时只剩排阻。
    Net {
        gpio: 35,
        name: "FAN_TACH",
        external: External::Up("10k"),
        driver: "fan open collector",
    },
    Net {
        gpio: 36,
        name: "FAN_EN",
        external: External::Up("10k"),
        driver: "load switch",
    },
    Net {
        gpio: 37,
        name: "BTN_UP",
        external: External::Up("10k"),
        driver: "five-way switch",
    },
    Net {
        gpio: 38,
        name: "BTN_LEFT",
        external: External::Up("10k"),
        driver: "five-way switch",
    },
    Net {
        gpio: 39,
        name: "BTN_RIGHT",
        external: External::Up("10k"),
        driver: "five-way switch",
    },
    Net {
        gpio: 40,
        name: "BTN_DOWN",
        external: External::Up("10k"),
        driver: "five-way switch",
    },
    Net {
        gpio: 41,
        name: "USB2_PG",
        external: External::Up("10k"),
        driver: "HUSB305 open drain",
    },
];

const NET_COUNT: usize = NETS.len();

/// 一只 8 脚排阻封装里四只电阻共用一个体:缺一只就是整颗没吃上锡,所以报告按封装聚合。
struct Array {
    value: &'static str,
    preview: &'static str,
    members: &'static [&'static str],
}

const ARRAYS: &[Array] = &[
    Array {
        value: "4D02WGF4701TCE",
        preview: "I2C2_SDA,I2C2_SCL,CTP_IRQ,CHRG_OK",
        members: &["I2C2_SDA", "I2C2_SCL", "CTP_IRQ", "CHRG_OK"],
    },
    Array {
        value: "4D02WGF4701TCE",
        preview: "I2C1_SDA,I2C1_SCL,I2C1_INT,BMS_BTP_INT",
        members: &["I2C1_SDA", "I2C1_SCL", "I2C1_INT", "BMS_BTP_INT"],
    },
    Array {
        value: "4D02WGJ0103TCE",
        preview: "BTN_UP,BTN_LEFT,BTN_RIGHT,BTN_DOWN",
        members: &["BTN_UP", "BTN_LEFT", "BTN_RIGHT", "BTN_DOWN"],
    },
    Array {
        value: "4D02WGJ0103TCE",
        preview: "USB2_PG,CS,RES,TP_RESET",
        members: &["USB2_PG", "CS", "RES", "TP_RESET"],
    },
    Array {
        value: "4D02WGJ0103TCE",
        preview: "FAN_EN,FAN_TACH,BLK",
        members: &["FAN_EN", "FAN_TACH", "BLK"],
    },
];

/// 探针结果。Open 与 HeldLow 的区别只在读低之后再用内部上拉拉一次:拉得起来
/// 说明网络上没有别的驱动源,是那只电阻或它的焊点开路;拉不起来说明有东西在往下按。
enum Verdict {
    Conducts,
    Open(&'static str),
    HeldLow,
    /// 本应被下拉的网络在没有任何内部上下拉时已经读高:有源器件把它顶住了,
    /// 面板那只下拉因此测不出来,也不该算作封装故障。
    HeldHigh,
}

/// 采样一次引脚电平,随后把上下拉复位成缺省。
///
/// 用 steal 是因为这些引脚在主固件里由外设持有,而本固件只做只读探针:取回后
/// 立刻恢复缺省配置,不留下任何有别于复位状态的东西。
fn sample(delay: &Delay, gpio: u8, pull: Pull) -> bool {
    let mut pin = Input::new(
        unsafe { AnyPin::steal(gpio) },
        InputConfig::default().with_pull(pull),
    );
    delay.delay_millis(SETTLE_MILLIS);
    let high = pin.is_high();
    pin.apply_config(&InputConfig::default());
    high
}

fn classify(delay: &Delay, net: &Net) -> (bool, bool, Verdict) {
    let idle = sample(delay, net.gpio, Pull::None);
    match net.external {
        External::Up(value) => {
            let pulled_down = sample(delay, net.gpio, Pull::Down);
            let verdict = if pulled_down {
                Verdict::Conducts
            } else if sample(delay, net.gpio, Pull::Up) {
                Verdict::Open(value)
            } else {
                Verdict::HeldLow
            };
            (idle, pulled_down, verdict)
        }
        External::Down(value) => {
            let pulled_up = sample(delay, net.gpio, Pull::Up);
            let verdict = if idle {
                Verdict::HeldHigh
            } else if pulled_up {
                Verdict::Open(value)
            } else {
                Verdict::Conducts
            };
            (idle, !pulled_up, verdict)
        }
    }
}

fn external_text(external: External) -> &'static str {
    match external {
        External::Up("4.7k") => "4.7k-up",
        External::Up(_) => "10k-up",
        External::Down("10k") => "10k-down",
        External::Down(_) => "down",
    }
}

fn level_text(high: bool) -> &'static str {
    if high {
        "high"
    } else {
        "low"
    }
}

#[main]
fn main() -> ! {
    let _peripherals = esp_hal::init(esp_hal::Config::default().with_cpu_clock(CpuClock::max()));
    let delay = Delay::new();

    // 板号先打出来。同一台主机上会同时枚举出多块 ESP32-S3,落错板时每一条读数
    // 都自洽却毫无意义,所以这是自检的第一行,烧录时用它核对落点。
    println!("board: mac={}", efuse::base_mac_address());
    println!(
        "selfcheck: {} net(s), internal pull 45k typ, VIH 0.75 x VDD",
        NET_COUNT
    );

    report(&delay, 1, true);
    touch_check(&delay);

    let mut round = 1_u32;
    loop {
        delay.delay_millis(REPORT_PERIOD_MILLIS);
        round = round.wrapping_add(1);
        report(&delay, round, false);
    }
}

fn report(delay: &Delay, round: u32, verbose: bool) {
    let mut conducting = [false; NET_COUNT];
    // 只有「开路」才是封装问题;被有源器件按低的网络不该把整颗排阻算进去。
    let mut open_leg = [false; NET_COUNT];
    let mut failed = 0_u32;

    println!("--- round {} ---", round);
    for (index, net) in NETS.iter().enumerate() {
        let (idle, opposite, verdict) = classify(delay, net);
        conducting[index] = matches!(verdict, Verdict::Conducts);
        open_leg[index] = matches!(verdict, Verdict::Open(_));
        if !conducting[index] {
            failed += 1;
        }

        if verbose {
            print!(
                "gpio{:<2} {:<12} ext={:<9} idle={:<4} opp={:<4} => ",
                net.gpio,
                net.name,
                external_text(net.external),
                level_text(idle),
                level_text(opposite)
            );
        } else if conducting[index] {
            continue;
        } else {
            print!("gpio{:<2} {:<12} ", net.gpio, net.name);
        }

        match verdict {
            Verdict::Conducts => println!("ok"),
            Verdict::Open(value) => println!("open, the {} leg does not reach the pad", value),
            Verdict::HeldLow => println!("held-low, {} drives it", net.driver),
            Verdict::HeldHigh => println!("held-high, {} drives it", net.driver),
        }
    }

    if failed == 0 {
        println!("summary: all {} net(s) conduct", NET_COUNT);
    } else {
        println!("summary: {} of {} net(s) not conducting", failed, NET_COUNT);
    }

    for array in ARRAYS {
        let mut good = 0_usize;
        let mut open = 0_usize;
        for member in array.members {
            if let Some(index) = NETS.iter().position(|net| net.name == *member) {
                if conducting[index] {
                    good += 1;
                }
                if open_leg[index] {
                    open += 1;
                }
            }
        }
        if open > 0 {
            println!(
                "array {} {{{}}}: {}/{} conducting, {} open => reflow the whole package",
                array.value,
                array.preview,
                good,
                array.members.len(),
                open
            );
        }
    }
}

/// 触摸链路自检:走 16P 的 `TP_RESET`(13)、`CTP_IRQ`(12)与 `I2C2`(10/11)。
///
/// 这是本文件唯一会驱动引脚的一段:探针段只读,而这一段必须发复位脉冲并主动
/// 发起 I2C 传输。顺序按手册:`Trst` ≥ 0.1ms 的复位脉冲,释放后等 ≥ `Tron` 100ms。
/// 随后把 `I2C2` 全地址段扫一遍:有应答说明地址或型号与 CST816D 不同;全空则
/// 指向模组侧控制器或其供电,而不是主控配置。
fn touch_check(delay: &Delay) {
    // 先被动看两条模组侧线:不加内部上下拉、不驱动,只统计低电平样本与跳变。
    // 静电线只有一种电平;被驱动的输出会出现周期性窄脉冲。
    observe_pulses(delay, 16, "contact13", 400_000);
    observe_pulses(delay, 17, "contact12", 400_000);

    // 复位按网表定义打在触点 13:先按手册给一次低脉冲。
    pulse_low(delay, 16);
    delay.delay_millis(TOUCH_SETTLE_MILLIS);

    // 触点 13 的持有态直接决定芯片是否处于复位,而「放过一次低脉冲后由谁撑着这条线」
    // 此前从未单独验证。三种态各扫一次总线:
    // - open:不驱动,线由模组侧自己撑住;
    // - high:推挽拉高,主控明确保证芯片不在复位;
    // - low :推挽拉低,芯片被按在复位里。这一态是矩阵的对照,它必须给出与前两者
    //   不同的结果,否则说明扫描根本没反映复位电平。
    for hold in [ResetHold::Open, ResetHold::High, ResetHold::Low] {
        hold_reset(hold);
        delay.delay_millis(TOUCH_SETTLE_MILLIS);
        for (sda, scl) in [(8_u8, 9_u8), (9, 8)] {
            scan_and_report(delay, sda, scl, hold.label());
        }
    }

    // 收尾时把复位线明确拉高:主固件就是以推挽高电平让触摸芯片工作的。
    hold_reset(ResetHold::High);
}

/// 触点 13(复位线)的持有态。
#[derive(Clone, Copy)]
enum ResetHold {
    /// 不驱动,线由模组侧自己撑住。
    Open,
    /// 推挽拉高,主控明确让芯片处于非复位。
    High,
    /// 推挽拉低,芯片被按在复位里。
    Low,
}

impl ResetHold {
    fn label(self) -> &'static str {
        match self {
            ResetHold::Open => "open",
            ResetHold::High => "high",
            ResetHold::Low => "low",
        }
    }
}

/// 把触点 13 置成给定持有态。
///
/// 句柄丢掉后焊盘保持配置(esp-hal 的 `Output` 没有 `Drop` 复位),所以这里不必
/// 长期持有 token;下一次调用会用 `steal()` 重新接管同一条线。
fn hold_reset(hold: ResetHold) {
    const GPIO: u8 = 16;
    let config = OutputConfig::default().with_drive_strength(DriveStrength::_20mA);
    match hold {
        ResetHold::Open => drop(Input::new(
            unsafe { AnyPin::steal(GPIO) },
            InputConfig::default(),
        )),
        ResetHold::High => drop(Output::new(
            unsafe { AnyPin::steal(GPIO) },
            Level::High,
            config,
        )),
        ResetHold::Low => drop(Output::new(
            unsafe { AnyPin::steal(GPIO) },
            Level::Low,
            config,
        )),
    }
}

/// 扫一遍 `I2C2` 全地址段,按「持有态 + 接法」打一行。
fn scan_and_report(delay: &Delay, sda: u8, scl: u8, tag: &str) {
    let sda_idle = Input::new(
        unsafe { AnyPin::steal(sda) },
        InputConfig::default().with_pull(Pull::Up),
    );
    let scl_idle = Input::new(
        unsafe { AnyPin::steal(scl) },
        InputConfig::default().with_pull(Pull::Up),
    );
    delay.delay_millis(1);
    let (sda_high, scl_high) = (sda_idle.is_high(), scl_idle.is_high());
    drop(sda_idle);
    drop(scl_idle);

    match scan_bus(sda, scl) {
        Some(address) => {
            let mut bus = touch_bus(sda, scl);
            let mut id = [0_u8; 1];
            match bus.write_read(0x15, &[0xA7], &mut id) {
                Ok(()) => println!(
                    "touch: reset={} sda=gpio{} scl=gpio{} idle sda={} scl={} => ack 0x{:02x} chip id 0x{:02x}",
                    tag,
                    sda,
                    scl,
                    level_text(sda_high),
                    level_text(scl_high),
                    address,
                    id[0]
                ),
                Err(_) => println!(
                    "touch: reset={} sda=gpio{} scl=gpio{} idle sda={} scl={} => ack 0x{:02x}, chip id read failed",
                    tag,
                    sda,
                    scl,
                    level_text(sda_high),
                    level_text(scl_high),
                    address
                ),
            }
        }
        None => println!(
            "touch: reset={} sda=gpio{} scl=gpio{} idle sda={} scl={} => no ack",
            tag,
            sda,
            scl,
            level_text(sda_high),
            level_text(scl_high)
        ),
    }
}

/// 被动观察:不加内部上下拉、不驱动,连续采样一段时间,记录低电平样本数与跳变数。
///
/// 用途是把「静态上拉」与「被驱动的输出」分开:静电线只有一种电平,被驱动的线
/// 会出现周期性的窄脉冲(屏的 `TE` 就是 60Hz 一个、宽度约一行的脉冲)。
fn observe_pulses(delay: &Delay, gpio: u8, label: &str, samples: u32) -> u32 {
    let pin = Input::new(unsafe { AnyPin::steal(gpio) }, InputConfig::default());
    delay.delay_millis(1);
    let mut lows = 0_u32;
    let mut edges = 0_u32;
    let mut last = pin.is_high();
    for _ in 0..samples {
        let now = pin.is_high();
        if !now {
            lows += 1;
        }
        if now != last {
            edges += 1;
            last = now;
        }
    }
    println!(
        "touch: {} gpio{} passive {} samples lows={} edges={}",
        label, gpio, samples, lows, edges
    );
    drop(pin);
    lows
}

/// 把给定引脚拉低 20ms 再释放。手册 `Trst` 只要 0.1ms,20ms 覆盖模组侧 RC。
fn pulse_low(delay: &Delay, gpio: u8) {
    let mut out = Output::new(
        unsafe { AnyPin::steal(gpio) },
        Level::Low,
        OutputConfig::default().with_drive_strength(DriveStrength::_5mA),
    );
    delay.delay_millis(TOUCH_RESET_LOW_MILLIS);
    out.set_high();
}

/// 全地址段扫描:写一字节与读一字节各试一次,返回第一个应答地址。
fn scan_bus(sda: u8, scl: u8) -> Option<u8> {
    let mut bus = touch_bus(sda, scl);
    for address in 0x08..=0x77_u8 {
        let mut byte = [0_u8; 1];
        if bus.write(address, &[0x00]).is_ok() || bus.read(address, &mut byte).is_ok() {
            return Some(address);
        }
    }
    None
}

/// 按给定引脚开后 `I2C2`。
fn touch_bus(sda: u8, scl: u8) -> I2c<'static, esp_hal::Blocking> {
    I2c::new(
        unsafe { esp_hal::peripherals::I2C0::steal() },
        I2cConfig::default()
            .with_frequency(Rate::from_khz(100))
            .with_software_timeout(SoftwareTimeout::PerByte(Duration::from_millis(1))),
    )
    .expect("I2C0 configuration is static and valid")
    .with_sda(unsafe { AnyPin::steal(sda) })
    .with_scl(unsafe { AnyPin::steal(scl) })
}
