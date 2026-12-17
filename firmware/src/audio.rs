//! 音频:I²S 输出与 `SD_MODE` 时序。
//!
//! 只实现变体甲(功放 + 扬声器),见 `docs/AUDIO-VARIANT.md`。上电后送出
//! `SEGMENT_LIMIT` 段 1kHz 正弦即按手册顺序停播(先关 `SD_MODE`,等 FIFO 播完,
//! 再停时钟),之后 `poll` 不再做事。自检音只在上电时响一次,不常驻发声。

use esp_hal::delay::Delay;
use esp_hal::dma::DmaTxBuf;
use esp_hal::gpio::Output;
use esp_hal::i2s::master::{I2sTx, I2sTxDmaTransfer};
use esp_hal::Blocking;
use esp_println::println;

/// 采样率。见 `docs/DEVICE-FACTS.md` §1.5。
pub const SAMPLE_RATE_HZ: u32 = 8_000;

/// 每毫秒的字节数:16 位、双声道、8kHz。
const BYTES_PER_MILLIS: u32 = SAMPLE_RATE_HZ / 1_000 * 4;

/// 每段缓冲的时长。整秒一段可以让连续播放只每秒补一次数据。
pub const SEGMENT_MILLIS: u32 = 1_000;

/// 段缓冲字节数。
pub const BUFFER_BYTES: usize = SEGMENT_MILLIS as usize * BYTES_PER_MILLIS as usize;

/// 一个 1kHz 正弦周期的 8 个采样点(8kHz 采样),幅度 -12dBFS:功放固定 12dB 增益,
/// 满幅会长时间削顶,反而不好判断是否出声。
const SINE_1KHZ: [i16; 8] = [0, 8192, 11585, 8192, 0, -8192, -11585, -8192];

/// 心跳间隔:每播这么多段打一行日志。
const REPORT_SEGMENTS: u32 = 5;

/// 自检音播几段就停。够听清、够量波形,又不会变成常驻长鸣。
const SEGMENT_LIMIT: u32 = 2;

/// 停时钟前留给 FIFO 的余量。手册要求 `SD_MODE` 先进入关断,时钟才能停。
const CLOCK_RUNOUT_MILLIS: u32 = 2;

enum State<'d> {
    Idle(I2sTx<'d, Blocking>, DmaTxBuf),
    Playing(I2sTxDmaTransfer<'d, Blocking, DmaTxBuf>),
}

pub struct Audio<'d> {
    state: Option<State<'d>>,
    sd_mode: Output<'d>,
    segments: u32,
    failed: bool,
    stopped: bool,
}

impl<'d> Audio<'d> {
    pub fn new(tx: I2sTx<'d, Blocking>, sd_mode: Output<'d>, buffer: DmaTxBuf) -> Self {
        Self {
            state: Some(State::Idle(tx, buffer)),
            sd_mode,
            segments: 0,
            failed: false,
            stopped: false,
        }
    }

    /// 自检音是否已经播完并关断。
    pub fn is_finished(&self) -> bool {
        self.state.is_none()
    }

    /// 续播下一段,或者播满 `SEGMENT_LIMIT` 段后按手册顺序停播。每次调用只占用
    /// 一个缓冲段的时长,主循环的风扇、测速与触摸照常运行。
    pub fn poll(&mut self) {
        let Some(state) = self.state.take() else {
            return;
        };

        let (tx, buffer) = match state {
            State::Playing(transfer) => {
                if !transfer.is_done() {
                    self.state = Some(State::Playing(transfer));
                    return;
                }
                transfer.stop()
            }
            State::Idle(tx, buffer) => (tx, buffer),
        };

        if self.segments >= SEGMENT_LIMIT {
            if !self.stopped {
                // 先关 `SD_MODE`,再让时钟跑完 FIFO,最后停时钟;顺序反了会留下直流偏置。
                self.sd_mode.set_low();
                Delay::new().delay_millis(CLOCK_RUNOUT_MILLIS);
                drop(tx);
                self.stopped = true;
                println!(
                    "audio: {} segment(s) done, amplifier shut down",
                    self.segments
                );
            }
            return;
        }

        let mut buffer = buffer;
        if self.segments == 0 {
            fill_sine(buffer.as_mut_slice());
            // 首帧落在正弦零点,取第二帧才能看出数据确实非零。
            let head = &buffer.as_mut_slice()[4..8];
            println!(
                "audio: 1kHz at {}Hz stereo 16-bit, frame 1 {:02x?}, BCLK=GPIO4 WS=GPIO5 DOUT=GPIO6 SD_MODE=GPIO7",
                SAMPLE_RATE_HZ, head
            );
        }

        match tx.write(buffer) {
            Ok(transfer) => {
                // 时钟已由 `write` 启动,此刻才释放功放。
                self.sd_mode.set_high();
                self.state = Some(State::Playing(transfer));
                self.segments = self.segments.wrapping_add(1);
                if self.segments % REPORT_SEGMENTS == 0 {
                    println!("audio: {} segment(s) played", self.segments);
                }
            }
            Err((error, tx, buffer)) => {
                if !self.failed {
                    println!("audio: write failed: {:?}", error);
                    self.failed = true;
                }
                self.state = Some(State::Idle(tx, buffer));
            }
        }
    }
}

fn fill_sine(buffer: &mut [u8]) {
    for (index, frame) in buffer.chunks_exact_mut(4).enumerate() {
        let sample = SINE_1KHZ[index % SINE_1KHZ.len()].to_le_bytes();
        frame[0] = sample[0];
        frame[1] = sample[1];
        frame[2] = sample[0];
        frame[3] = sample[1];
    }
}
