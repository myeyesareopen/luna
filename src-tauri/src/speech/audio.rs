//! Windows SAPI renders plain text directly into an in-memory PCM stream.
//! The very same samples drive both playback and the volume meter.
use anyhow::{ensure, Context, Result};
use windows::{
    core::{w, GUID, HSTRING, PCWSTR},
    Win32::{
        Media::{Audio::WAVEFORMATEX, Speech::*},
        System::Com::{StructuredStorage::CreateStreamOnHGlobal, *},
    },
};

pub const RATE: i32 = 16000;

pub fn synthesize(text: &str) -> Result<Vec<f32>> {
    render(text, w!("Language=804"))
}

fn render(text: &str, language: PCWSTR) -> Result<Vec<f32>> {
    struct Apartment;
    impl Drop for Apartment {
        fn drop(&mut self) {
            unsafe { CoUninitialize() }
        }
    }
    // SAFETY: lifetime of every COM object is contained in this call on the worker
    // thread. SAPI is not allowed to reinterpret model replies as XML or file paths.
    unsafe {
        // Match CPAL's WASAPI apartment on the same thread, including after
        // disconnect/reconnect or an earlier preview playback.
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let _apartment = Apartment;
        let voice: ISpVoice = CoCreateInstance(&SpVoice, None, CLSCTX_INPROC_SERVER)?;
        let voices: ISpObjectTokenCategory =
            CoCreateInstance(&SpObjectTokenCategory, None, CLSCTX_INPROC_SERVER)?;
        voices.SetId(SPCAT_VOICES, false)?;
        let list = voices.EnumTokens(language, PCWSTR::null())?;
        voice.SetVoice(&list.Item(0).context("请安装 Windows 中文语音包")?)?;
        let memory = CreateStreamOnHGlobal(Default::default(), true)?;
        let stream: ISpStream = CoCreateInstance(&SpStream, None, CLSCTX_INPROC_SERVER)?;
        const WAVE_FORMAT: GUID = GUID::from_u128(0xc31adbae_527f_4ff5_a230_f62bb61ff70c);
        let format = WAVEFORMATEX {
            wFormatTag: 1,
            nChannels: 1,
            nSamplesPerSec: RATE as u32,
            nAvgBytesPerSec: RATE as u32 * 2,
            nBlockAlign: 2,
            wBitsPerSample: 16,
            cbSize: 0,
        };
        stream.SetBaseStream(&memory, &WAVE_FORMAT, &format)?;
        voice.SetOutput(&stream, false)?;
        voice.Speak(&HSTRING::from(text), SPF_IS_NOT_XML.0 as u32, None)?;
        let mut size = 0u64;
        memory.Seek(0, STREAM_SEEK_END, Some(&mut size))?;
        ensure!(
            size > 0 && size <= 16_000_000 && size.is_multiple_of(2),
            "合成音频长度异常"
        );
        memory.Seek(0, STREAM_SEEK_SET, None)?;
        let mut pcm = vec![0i16; size as usize / 2];
        let mut read = 0;
        memory
            .Read(pcm.as_mut_ptr().cast(), size as u32, Some(&mut read))
            .ok()?;
        ensure!(read == size as u32, "合成音频不完整");
        Ok(pcm.into_iter().map(|x| x as f32 / 32768.).collect())
    }
}

#[cfg(test)]
pub fn english(text: &str) -> Result<Vec<f32>> {
    render(text, w!("Language=409"))
}

pub fn level(pcm: &[f32]) -> f32 {
    let rms = (pcm.iter().map(|x| x * x).sum::<f32>() / pcm.len().max(1) as f32).sqrt();
    ((rms.max(0.0001).log10() * 20. + 55.) / 42.).clamp(0., 1.)
}

use cpal::{
    traits::{DeviceTrait, HostTrait, StreamTrait},
    Device, FromSample, SampleFormat, SizedSample, Stream, StreamConfig,
};
use sherpa_onnx::LinearResampler;
use std::sync::{
    atomic::{AtomicBool, AtomicUsize, Ordering},
    mpsc::{sync_channel, Receiver, SyncSender},
    Arc,
};
use std::time::{Duration, Instant};

pub struct Mic {
    _stream: Stream,
    rx: Receiver<Vec<f32>>,
    resampler: LinearResampler,
    failed: Arc<AtomicBool>,
    last: Instant,
}

fn input<T: SizedSample>(
    device: &Device,
    config: &StreamConfig,
    tx: SyncSender<Vec<f32>>,
    failed: Arc<AtomicBool>,
) -> Result<Stream>
where
    f32: FromSample<T>,
{
    let channels = config.channels as usize;
    let overflow = failed.clone();
    Ok(device.build_input_stream(
        config,
        move |data: &[T], _| {
            let mono = data
                .chunks_exact(channels)
                .map(|samples| {
                    samples.iter().map(|&s| s.to_sample::<f32>()).sum::<f32>() / channels as f32
                })
                .collect();
            // Never block WASAPI. Treat a gap as a disconnect instead of submitting
            // a partial command with potentially different meaning.
            if tx.try_send(mono).is_err() {
                overflow.store(true, Ordering::Relaxed);
            }
        },
        move |_| failed.store(true, Ordering::Relaxed),
        None,
    )?)
}

impl Mic {
    pub fn available() -> bool {
        cpal::default_host().default_input_device().is_some()
    }

    pub fn open() -> Result<Self> {
        let device = cpal::default_host()
            .default_input_device()
            .context("没有可用麦克风")?;
        let cfg = device
            .default_input_config()
            .context("无法访问麦克风，请检查录音权限")?;
        let (tx, rx) = sync_channel(128);
        let failed = Arc::new(AtomicBool::new(false));
        let config = cfg.config();
        let stream = match cfg.sample_format() {
            SampleFormat::F32 => input::<f32>,
            SampleFormat::I16 => input::<i16>,
            SampleFormat::I24 => input::<cpal::I24>,
            SampleFormat::I32 => input::<i32>,
            _ => anyhow::bail!("不支持当前麦克风格式"),
        }(&device, &config, tx, failed.clone())
        .context("无法打开麦克风，请检查录音权限")?;
        let resampler =
            LinearResampler::create(config.sample_rate as i32, RATE).context("无法转换采样率")?;
        stream.play()?;
        Ok(Self {
            _stream: stream,
            rx,
            resampler,
            failed,
            last: Instant::now(),
        })
    }

    pub fn read(&mut self, buf: &mut Vec<f32>) -> Result<()> {
        ensure!(
            !self.failed.load(Ordering::Relaxed) && self.last.elapsed() < Duration::from_secs(3),
            "麦克风已断开"
        );
        if let Ok(samples) = self.rx.recv_timeout(Duration::from_millis(25)) {
            self.last = Instant::now();
            if !samples.is_empty() {
                buf.extend(self.resampler.resample(&samples, false));
            }
        }
        Ok(())
    }
}

struct Track {
    samples: Vec<f32>,
    position: AtomicUsize,
    failed: AtomicBool,
}
fn output<T: SizedSample + FromSample<f32>>(
    device: &Device,
    config: &StreamConfig,
    track: Arc<Track>,
) -> Result<Stream> {
    let channels = config.channels as usize;
    let errors = track.clone();
    let mut at = 0;
    Ok(device.build_output_stream(
        config,
        move |buf: &mut [T], _| {
            for frame in buf.chunks_exact_mut(channels) {
                frame.fill(T::from_sample(
                    track.samples.get(at).copied().unwrap_or_default(),
                ));
                at += 1;
            }
            track.position.store(at, Ordering::Relaxed);
        },
        move |_| errors.failed.store(true, Ordering::Relaxed),
        None,
    )?)
}
pub struct Playback {
    _stream: Stream,
    track: Arc<Track>,
    rate: usize,
    limit: Instant,
}

impl Playback {
    pub fn start(pcm: &[f32]) -> Result<Self> {
        let device = cpal::default_host()
            .default_output_device()
            .context("没有音频输出设备")?;
        let cfg = device.default_output_config()?;
        let config = cfg.config();
        let rate = config.sample_rate as usize;
        let samples = LinearResampler::create(RATE, rate as i32)
            .context("无法转换播放格式")?
            .resample(pcm, true);
        let limit = Instant::now() + Duration::from_secs(4 + (samples.len() / rate) as u64);
        let track = Arc::new(Track {
            samples,
            position: 0.into(),
            failed: false.into(),
        });
        let stream = match cfg.sample_format() {
            SampleFormat::F32 => output::<f32>,
            SampleFormat::I16 => output::<i16>,
            SampleFormat::I24 => output::<cpal::I24>,
            SampleFormat::I32 => output::<i32>,
            _ => anyhow::bail!("不支持当前播放格式"),
        }(&device, &config, track.clone())?;
        stream.play()?;
        Ok(Self {
            _stream: stream,
            track,
            rate,
            limit,
        })
    }

    pub fn meter(&self) -> Result<Option<f32>> {
        ensure!(
            !self.track.failed.load(Ordering::Relaxed) && Instant::now() < self.limit,
            "播放中断"
        );
        let at = self.track.position.load(Ordering::Relaxed);
        let samples = &self.track.samples;
        // Allow already queued hardware frames to drain before closing the endpoint.
        if at > samples.len() + self.rate / 6 {
            return Ok(None);
        }
        let end = at.min(samples.len());
        Ok(Some(level(
            &samples[end.saturating_sub(self.rate / 32)..end],
        )))
    }
}
