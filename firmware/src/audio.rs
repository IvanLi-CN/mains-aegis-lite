//! 音频:I²S 输出与 `SD_MODE` 时序。
//!
//! 只实现变体甲(功放 + 扬声器),见 `docs/AUDIO-VARIANT.md`。上电后送出
//! `SEGMENT_LIMIT` 段 1kHz 正弦即按手册顺序停播(先关 `SD_MODE`,等 FIFO 播完,
//! 再停时钟),之后任务结束。自检音只在上电时响一次,不常驻发声。
//!
//! DMA 传输走 `I2sTx<'d, Async>` 的 `write` + `wait_async`,等待期间不占 CPU。

use embassy_time::{Duration as AsyncDuration, Timer};
use esp_hal::dma::DmaTxBuf;
use esp_hal::gpio::Output;
use esp_hal::i2s::master::I2sTx;
use esp_hal::Async;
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

pub struct Audio<'d> {
    tx: Option<I2sTx<'d, Async>>,
    buffer: Option<DmaTxBuf>,
    sd_mode: Output<'d>,
}

impl<'d> Audio<'d> {
    pub fn new(tx: I2sTx<'d, Async>, sd_mode: Output<'d>, buffer: DmaTxBuf) -> Self {
        Self {
            tx: Some(tx),
            buffer: Some(buffer),
            sd_mode,
        }
    }

    /// 播放自检音,播满 `SEGMENT_LIMIT` 段后按手册顺序关断放大器。
    ///
    /// 全程是异步等待:每段的 DMA 完成由 `wait_async` 挂起任务,风扇、测速与
    /// 触摸任务照常运行。
    pub async fn play(mut self) {
        let mut tx = self.tx.take().expect("audio tx");
        let mut buffer = self.buffer.take().expect("audio buffer");

        fill_sine(buffer.as_mut_slice());
        // 首帧落在正弦零点,取第二帧才能看出数据确实非零。
        let head = &buffer.as_mut_slice()[4..8];
        println!(
            "audio: 1kHz at {}Hz stereo 16-bit, frame 1 {:02x?}, BCLK=GPIO4 WS=GPIO5 DOUT=GPIO6 SD_MODE=GPIO7",
            SAMPLE_RATE_HZ, head
        );

        let mut played = 0_u32;
        while played < SEGMENT_LIMIT {
            match tx.write(buffer) {
                Ok(transfer) => {
                    // 时钟已由 `write` 启动,此刻才释放功放。
                    self.sd_mode.set_high();
                    let (result, tx_back, buffer_back) = transfer.wait_async().await;
                    tx = tx_back;
                    buffer = buffer_back;
                    played += 1;
                    if let Err(error) = result {
                        println!("audio: transfer failed: {:?}", error);
                        break;
                    }
                    if played % REPORT_SEGMENTS == 0 {
                        println!("audio: {} segment(s) played", played);
                    }
                }
                Err((error, tx_back, _buffer_back)) => {
                    println!("audio: write failed: {:?}", error);
                    tx = tx_back;
                    break;
                }
            }
        }

        // 先关 `SD_MODE`,再让时钟跑完 FIFO,最后停时钟;顺序反了会留下直流偏置。
        self.sd_mode.set_low();
        Timer::after(AsyncDuration::from_millis(CLOCK_RUNOUT_MILLIS as u64)).await;
        drop(tx);
        println!("audio: {} segment(s) done, amplifier shut down", played);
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
