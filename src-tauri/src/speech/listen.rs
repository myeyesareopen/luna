use super::audio::RATE;
use anyhow::{ensure, Context, Result};
use sherpa_onnx::{
    KeywordSpotter, KeywordSpotterConfig, OfflineRecognizer, OfflineRecognizerConfig,
    OfflineSenseVoiceModelConfig, OnlineStream, SileroVadModelConfig, VadModelConfig,
    VoiceActivityDetector,
};
use std::collections::VecDeque;
use std::path::PathBuf;

pub const FRAME: usize = 512;
const PREROLL: usize = 56 * FRAME;
const KEYWORDS: &str = "l ù n à @露娜\nL UW1 N AH0 @LUNA\nl ù n a @露娜\nl ú n à @卢娜\nl ū n à @Luna\nL UW1 n à @Luna\n";

pub(super) fn directory() -> Result<PathBuf> {
    let exe = std::env::current_exe()?;
    for parent in exe.ancestors().skip(1).take(5) {
        let dir = parent.join("voice-models");
        if dir.is_dir() {
            return Ok(dir);
        }
        if parent.file_name().is_none_or(|n| {
            !["deps", "debug", "release", "target", "src-tauri"]
                .iter()
                .any(|a| n == *a)
        }) {
            break;
        }
    }
    anyhow::bail!("缺少语音模型，请运行 npm.cmd run voice:setup")
}

pub(super) fn runtime() -> Result<()> {
    use std::sync::OnceLock;
    use windows::core::HSTRING;
    use windows::Win32::System::LibraryLoader::*;
    static LOADED: OnceLock<()> = OnceLock::new();
    if LOADED.get().is_none() {
        let path = directory()?.join("v2.0.4").join("sherpa-onnx-c-api.dll");
        // Keep this module and its dependencies loaded for the lifetime of the
        // delay-import thunks. Never search the process working directory.
        unsafe {
            LoadLibraryExW(
                &HSTRING::from(path.as_os_str()),
                None,
                LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32,
            )
            .context("本地语音运行库不可用")?;
        }
        let _ = LOADED.set(());
    }
    Ok(())
}

fn model(file: &str) -> Result<Option<String>> {
    let path = directory()?.join(file);
    ensure!(
        path.is_file(),
        "缺少语音模型，请运行 npm.cmd run voice:setup"
    );
    Ok(Some(path.to_string_lossy().into_owned()))
}

pub struct Listener {
    kws: KeywordSpotter,
    stream: OnlineStream,
    vad: VoiceActivityDetector,
    asr: OfflineRecognizer,
    pre: VecDeque<f32>,
    frames: usize,
}

fn keyword_spotter() -> Result<KeywordSpotter> {
    let mut config = KeywordSpotterConfig {
        keywords_buf: Some(KEYWORDS.into()),
        keywords_score: 1.65,
        keywords_threshold: 0.12,
        num_trailing_blanks: 0,
        max_active_paths: 8,
        ..Default::default()
    };
    let transducer = &mut config.model_config.transducer;
    transducer.encoder = model("kws-encoder-epoch-13-avg-2-chunk-8-left-64.int8.onnx")?;
    transducer.decoder = model("kws-decoder-epoch-13-avg-2-chunk-8-left-64.onnx")?;
    transducer.joiner = model("kws-joiner-epoch-13-avg-2-chunk-8-left-64.int8.onnx")?;
    config.model_config.tokens = model("kws-tokens.txt")?;
    KeywordSpotter::create(&config).context("唤醒模型加载失败")
}

impl Listener {
    pub fn new() -> Result<Self> {
        runtime()?;
        let kws = keyword_spotter()?;
        let stream = kws.create_stream();
        let vad = VoiceActivityDetector::create(
            &VadModelConfig {
                silero_vad: SileroVadModelConfig {
                    model: model("silero_vad.onnx")?,
                    window_size: FRAME as i32,
                    threshold: 0.45,
                    min_speech_duration: 0.16,
                    min_silence_duration: 0.84,
                    max_speech_duration: 25.,
                },
                sample_rate: RATE,
                num_threads: 1,
                provider: Some("cpu".into()),
                ..Default::default()
            },
            32.,
        )
        .context("断句模型加载失败")?;
        let mut config = OfflineRecognizerConfig::default();
        config.model_config.sense_voice = OfflineSenseVoiceModelConfig {
            model: model("asr-model.int8.onnx")?,
            language: Some("zh".into()),
            use_itn: true,
        };
        config.model_config.tokens = model("asr-tokens.txt")?;
        config.model_config.num_threads = 2;
        let asr = OfflineRecognizer::create(&config).context("转写模型加载失败")?;
        Ok(Self {
            kws,
            stream,
            vad,
            asr,
            pre: VecDeque::with_capacity(PREROLL),
            frames: 0,
        })
    }

    pub fn reset(&mut self) {
        self.vad.reset();
        self.vad.clear();
        self.pre.clear();
        self.frames = 0;
        self.stream = self.kws.create_stream();
    }

    // KWS has algorithmic latency. Replay the bounded history to VAD on a hit
    // so "露娜帮我…" works even with no pause between name and request.
    pub fn wake(&mut self, frame: &[f32]) -> bool {
        if self.pre.len() >= PREROLL {
            self.pre.drain(..FRAME);
        }
        self.pre.extend(frame);
        self.frames += 1;
        if self.frames >= 3750 {
            self.frames = 0;
            self.stream = self.kws.create_stream();
            self.stream
                .accept_waveform(RATE, self.pre.make_contiguous());
        } else {
            self.stream.accept_waveform(RATE, frame);
        }
        while self.kws.is_ready(&self.stream) {
            self.kws.decode(&self.stream);
            if self
                .kws
                .get_result(&self.stream)
                .is_some_and(|r| !r.keyword.is_empty())
            {
                for f in self.pre.make_contiguous().chunks_exact(FRAME) {
                    self.vad.accept_waveform(f);
                }
                self.pre.clear();
                return true;
            }
        }
        false
    }

    pub fn feed(&self, frame: &[f32]) {
        self.vad.accept_waveform(frame);
    }

    pub fn talking(&self) -> bool {
        self.vad.detected()
    }

    pub fn segment(&self) -> Option<Vec<f32>> {
        let samples = self.vad.front()?.samples().to_vec();
        self.vad.pop();
        Some(samples)
    }

    pub fn text(&self, samples: &[f32]) -> Result<String> {
        let stream = self.asr.create_stream();
        stream.accept_waveform(RATE, samples);
        self.asr.decode(&stream);
        Ok(stream.get_result().context("没有转写结果")?.text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::speech::{
        audio::{self, level, synthesize},
        transcript,
    };
    use cpal::traits::HostTrait;

    fn replay(detector: &mut Listener, pcm: &[f32], follow: bool) -> Result<Option<String>> {
        detector.reset();
        let mut input = vec![0.; RATE as usize / 2];
        input.extend(pcm);
        input.extend(vec![0.; RATE as usize * 2]);
        let mut active = follow;
        for frame in input.chunks_exact(FRAME) {
            if !active {
                active = detector.wake(frame);
            } else {
                detector.feed(frame);
            }
            if let Some(samples) = detector.segment() {
                let text = detector.text(&samples)?;
                return Ok(transcript(&text, !follow));
            }
        }
        ensure!(!active, "已唤醒但未断句");
        Ok(None)
    }

    #[test]
    #[ignore = "需要中文 SAPI 和本地语音模型，不联网、不播放"]
    fn local_audio() -> Result<()> {
        let host = cpal::default_host();
        println!(
            "默认输入设备可用={}，默认输出设备可用={}",
            host.default_input_device().is_some(),
            host.default_output_device().is_some()
        );
        let mut detector = Listener::new()?;
        if host.default_input_device().is_none() {
            for _ in 0..2 {
                assert!(
                    matches!(audio::Mic::open(),Err(e) if e.to_string().contains("没有可用麦克风"))
                );
            }
        }
        for (text, expected) in [
            ("露娜帮我看一下今天的天气", "帮我看一下今天的天气"),
            ("露娜", ""),
            ("露娜，明天几点开会", "明天几点开会"),
            ("露娜打开记事本", "打开记事本"),
            ("露娜你在吗", "你在吗"),
            ("露娜，现在几点了", "现在几点了"),
            ("Luna帮我打开记事本", "帮我打开记事本"),
            ("露娜今天星期几", "今天星期几"),
            ("卢娜帮我关灯", "帮我关灯"),
        ] {
            let pcm = synthesize(text)?;
            let response = replay(&mut detector, &pcm, false)?;
            println!("{text} -> {response:?}");
            assert_eq!(response.as_deref(), Some(expected), "{text}");
            assert!(pcm.chunks(FRAME).any(|p| level(p) > 0.3));
        }
        if let Ok(pcm) = audio::english("Luna") {
            assert_eq!(replay(&mut detector, &pcm, false)?.as_deref(), Some(""));
            println!("英文 Luna 唤醒通过");
        }
        for text in ["帮我打开记事本", "今天天气不错", "你在吗", "今天路上有点堵"]
        {
            let pcm = synthesize(text)?;
            assert_eq!(replay(&mut detector, &pcm, false)?, None, "误触发 {text}");
        }
        // The same samples are a legitimate request in the post-reply window.
        let follow = synthesize("帮我打开记事本")?;
        assert_eq!(
            replay(&mut detector, &follow, true)?.as_deref(),
            Some("帮我打开记事本")
        );
        let up = sherpa_onnx::LinearResampler::create(RATE, 48000)
            .unwrap()
            .resample(&follow, true);
        let down = sherpa_onnx::LinearResampler::create(48000, RATE)
            .unwrap()
            .resample(&up, true);
        assert_eq!(
            replay(&mut detector, &down, true)?.as_deref(),
            Some("帮我打开记事本")
        );
        println!("无唤醒词对照、免唤醒追问与 48 kHz 重采样通过");
        Ok(())
    }
}
