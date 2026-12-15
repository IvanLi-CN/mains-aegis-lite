//! 音频:I²S 输出与 `SD_MODE` 时序。
//!
//! 只实现变体甲(功放 + 扬声器),见 `docs/AUDIO-VARIANT.md`。顺序固定:
//! 时钟已在运行 -> 送数据 -> 拉高 `SD_MODE`;停播时先拉低 `SD_MODE` 再停时钟。
//! `GPIO6` 从上电起由 I²S 外设驱动,固件不再把它当通用 IO。

use esp_hal::delay::Delay;
use esp_hal::dma::DmaTxBuf;
use esp_hal::gpio::Output;
use esp_hal::i2s::master::I2sTx;
use esp_hal::time::Instant;
use esp_hal::Blocking;
use esp_println::println;

/// 采样率。沿用上位项目的提示音方案,见 `docs/DEVICE-FACTS.md` §1.5。
pub const SAMPLE_RATE_HZ: u32 = 8_000;

/// 每毫秒的字节数:16 位、双声道、8kHz。
const BYTES_PER_MILLIS: u32 = SAMPLE_RATE_HZ / 1_000 * 4;

/// 每段提示音的时长。太短的响声在上电噪声与功放起机声里容易被忽略。
pub const CHIME_MILLIS: u32 = 300;

/// 自检播放的段数。
pub const CHIME_BURSTS: u8 = 3;

/// 段与段之间的间隔。
const CHIME_GAP_MILLIS: u32 = 200;

/// 提示音缓冲区。
pub const CHIME_BYTES: usize = CHIME_MILLIS as usize * BYTES_PER_MILLIS as usize;

/// 一个 1kHz 正弦周期的 8 个采样点(8kHz 采样)。
const SINE_1KHZ: [i16; 8] = [0, 23170, 32767, 23170, 0, -23170, -32767, -23170];

/// DMA 排空后继续跑时钟的时间,让 FIFO 里的最后几个采样播完再关功放。
const CLOCK_RUNOUT_MILLIS: u32 = 2;

pub struct Audio<'d> {
    tx: Option<I2sTx<'d, Blocking>>,
    sd_mode: Output<'d>,
    buffer: Option<DmaTxBuf>,
}

impl<'d> Audio<'d> {
    pub fn new(tx: I2sTx<'d, Blocking>, sd_mode: Output<'d>, buffer: DmaTxBuf) -> Self {
        Self {
            tx: Some(tx),
            sd_mode,
            buffer: Some(buffer),
        }
    }

    /// 播放自检提示音。失败时保持关断,并把 I²S 与缓冲区收回供下次重试。
    pub fn play_chime(&mut self) {
        let (Some(mut tx), Some(mut buffer)) = (self.tx.take(), self.buffer.take()) else {
            return;
        };

        fill_sine(buffer.as_mut_slice());

        let started = Instant::now();
        let mut played = 0;

        for burst in 0..CHIME_BURSTS {
            let transfer = match tx.write(buffer) {
                Ok(transfer) => transfer,
                Err((error, returned_tx, returned_buffer)) => {
                    println!("audio: write failed: {:?}", error);
                    tx = returned_tx;
                    buffer = returned_buffer;
                    break;
                }
            };

            // 时钟已由 `write` 启动,此刻才释放功放。
            self.sd_mode.set_high();

            // DMA 排空后时钟仍在跑:先让 FIFO 里的最后几个采样播完,再按手册的顺序
            // 「先关 `SD_MODE`,后停时钟」收尾,不靠 `wait` 顺带停时钟。
            while !transfer.is_done() {}
            Delay::new().delay_millis(CLOCK_RUNOUT_MILLIS);
            self.sd_mode.set_low();

            let (returned_tx, returned_buffer) = transfer.stop();
            tx = returned_tx;
            buffer = returned_buffer;
            played += 1;

            if burst + 1 < CHIME_BURSTS {
                Delay::new().delay_millis(CHIME_GAP_MILLIS);
            }
        }

        println!(
            "audio: {} of {} burst(s) of {}ms at {}Hz in {:?}",
            played,
            CHIME_BURSTS,
            CHIME_MILLIS,
            SAMPLE_RATE_HZ,
            started.elapsed()
        );

        self.tx = Some(tx);
        self.buffer = Some(buffer);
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
