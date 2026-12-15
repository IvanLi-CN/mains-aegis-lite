//! 音频:I²S 输出与 `SD_MODE` 时序。
//!
//! 只实现变体甲(功放 + 扬声器),见 `docs/AUDIO-VARIANT.md`。当前是找声音的排障
//! 版本:上电后把 1kHz 正弦按整秒分段连续送出,不再自动停播,便于在板上量
//! `DIN`/`BCLK`/`LRCLK` 与功放输出,也便于直接听扬声器。停播顺序仍按手册,
//! 只是循环期间不进入停播态。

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

enum State<'d> {
    Idle(I2sTx<'d, Blocking>, DmaTxBuf),
    Playing(I2sTxDmaTransfer<'d, Blocking, DmaTxBuf>),
}

pub struct Audio<'d> {
    state: Option<State<'d>>,
    sd_mode: Output<'d>,
    segments: u32,
    failed: bool,
}

impl<'d> Audio<'d> {
    pub fn new(tx: I2sTx<'d, Blocking>, sd_mode: Output<'d>, buffer: DmaTxBuf) -> Self {
        Self {
            state: Some(State::Idle(tx, buffer)),
            sd_mode,
            segments: 0,
            failed: false,
        }
    }

    /// 连续播放:上一段排空后立刻续下一段,每次调用只占用一个缓冲段的时长,
    /// 主循环的风扇、测速与触摸照常运行。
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
