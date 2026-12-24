//! A single speech turn and its follow-ups share a synthesizer. Nothing is
//! loaded while the orb is idle or just listening for the wake word.
use super::{audio, listen};
use anyhow::{ensure, Context, Result};
use sherpa_onnx::{
    GenerationConfig, OfflineTts, OfflineTtsConfig, OfflineTtsKokoroModelConfig,
    OfflineTtsModelConfig,
};
use std::{
    collections::HashMap,
    path::Path,
    sync::mpsc::{sync_channel, Receiver, SyncSender},
    thread,
};

// Kokoro v1.1-zh speaker 18 is zf_026. Other releases use different IDs.
const SPEAKER: i32 = 18;
const RATE: i32 = 24_000;

struct Kokoro {
    tts: OfflineTts,
    chinese: HashMap<String, String>,
}

fn load(dir: &Path) -> Result<Kokoro> {
    let file = |name: &str| -> Result<String> {
        let path = dir.join(name);
        ensure!(path.is_file(), "缺少语音资源 {name}");
        let path = path.to_string_lossy();
        ensure!(!path.contains(','), "语音资源路径中不能包含逗号");
        Ok(path.into_owned())
    };
    // Reject truncated assets before handing them to the native runtime.
    ensure!(
        dir.join("voices.bin").metadata()?.len() == 103 * 510 * 256 * 4
            && dir.join("model.onnx").metadata()?.len() == 325_561_476,
        "语音模型不完整"
    );
    let config = OfflineTtsConfig {
        model: OfflineTtsModelConfig {
            kokoro: OfflineTtsKokoroModelConfig {
                model: Some(file("model.onnx")?),
                voices: Some(file("voices.bin")?),
                tokens: Some(file("tokens.txt")?),
                lexicon: Some([file("lexicon-us-en.txt")?, file("lexicon-zh.txt")?].join(",")),
                ..Default::default()
            },
            provider: Some("cpu".into()),
            num_threads: 6,
            ..Default::default()
        },
        rule_fsts: Some(
            [
                file("date-zh.fst")?,
                file("phone-zh.fst")?,
                file("number-zh.fst")?,
            ]
            .join(","),
        ),
        max_num_sentences: 1,
        silence_scale: 0.65,
        ..Default::default()
    };
    listen::runtime()?;
    let tts = OfflineTts::create(&config).context("无法加载 Kokoro")?;
    ensure!(
        tts.num_speakers() == 103 && tts.sample_rate() == RATE,
        "语音模型版本不匹配"
    );
    let chinese = std::fs::read_to_string(dir.join("lexicon-zh.txt"))?
        .lines()
        .filter_map(|line| line.split_once(' '))
        .map(|(word, phones)| (word.to_owned(), phones.replace(' ', "")))
        .collect();
    Ok(Kokoro { tts, chinese })
}

// The default text splitter merges short clauses and strips the space after
// punctuation. Preserve that boundary inside one utterance for short Chinese
// replies. Leave numbers, mixed languages and long streamed replies to sherpa.
fn phrasing(mut text: &str, lexicon: &HashMap<String, String>) -> Option<Vec<Vec<i32>>> {
    let body = text.trim_matches(['，', '。', '！', '？']);
    if text.chars().count() > 30 || !body.contains(['，', '。', '！', '？']) {
        return None;
    }
    let mut phones = String::new();
    while let Some(ch) = text.chars().next() {
        let mark = match ch {
            '，' | '、' => ',',
            '。' => '.',
            '？' => '?',
            '！' => '!',
            c if c.is_whitespace() => ' ',
            _ => {
                // Longest match keeps word-specific tones, e.g. 处理 vs 处.
                let (len, pronunciation) = text
                    .char_indices()
                    .take(10)
                    .filter_map(|(i, c)| {
                        let end = i + c.len_utf8();
                        lexicon.get(&text[..end]).map(|p| (end, p))
                    })
                    .last()?;
                phones.push_str(pronunciation);
                text = &text[len..];
                continue;
            }
        };
        text = text[ch.len_utf8()..].trim_start();
        phones.push(mark);
        if mark != ' ' && !text.is_empty() {
            phones.push(' ');
        }
    }
    Some(vec![phones.chars().map(|ch| ch as i32).collect()])
}

pub(super) struct Clip {
    pub samples: Vec<f32>,
    pub rate: i32,
}

type Output = SyncSender<Result<Clip>>;

// A two-syllable request can produce a spurious trailing vowel. Use the same
// isolated Speaker 18 take for the preview and an exact "我在" reply.
pub(super) fn acknowledgement() -> Receiver<Result<Clip>> {
    const WAV: &[u8] = include_bytes!("speaker-18.wav");
    let samples = WAV[44..]
        .chunks_exact(2)
        .map(|p| i16::from_le_bytes([p[0], p[1]]) as f32 / 32768.)
        .collect();
    let (tx, rx) = sync_channel(1);
    let _ = tx.send(Ok(Clip {
        samples,
        rate: RATE,
    }));
    rx
}

fn render(model: Option<&Kokoro>, text: &str, output: Output) {
    if let Some(model) = model {
        let tx = output.clone();
        let config = GenerationConfig {
            sid: SPEAKER,
            phoneme_codepoints: phrasing(text, &model.chinese),
            ..Default::default()
        };
        // Kokoro delivers one sentence at a time. Dropping the receiver on
        // cancellation tells sherpa to stop before starting the next one.
        let audio = model.tts.generate_with_config(
            if config.phoneme_codepoints.is_some() {
                ""
            } else {
                text
            },
            &config,
            Some(move |pcm: &[f32], _progress: f32| {
                pcm.is_empty()
                    || tx
                        .send(Ok(Clip {
                            samples: trim_padding(pcm).to_vec(),
                            rate: RATE,
                        }))
                        .is_ok()
            }),
        );
        if audio.is_some_and(|a| !a.samples().is_empty()) {
            return;
        }
    }
    let _ = output.send(audio::synthesize(text).map(|samples| Clip {
        samples,
        rate: audio::RATE,
    }));
}

// Keep breaths and pauses inside the phrase. The device itself drains for
// another 1/6 s between clips, so avoid stacking two long silent margins.
fn trim_padding(pcm: &[f32]) -> &[f32] {
    let voiced = |v: &f32| v.abs() > 0.003;
    let Some(start) = pcm.iter().position(voiced) else {
        return pcm;
    };
    let end = pcm.iter().rposition(voiced).unwrap() + 1;
    let margin = RATE as usize * 60 / 1000;
    &pcm[start.saturating_sub(margin)..(end + margin).min(pcm.len())]
}

pub(super) struct Speaker(SyncSender<(String, Output)>);

impl Speaker {
    pub fn start() -> Self {
        let (tx, rx) = sync_channel::<(String, Output)>(1);
        thread::spawn(move || {
            let model = listen::directory()
                .and_then(|dir| load(&dir.join("kokoro")))
                .ok();
            for (text, output) in rx {
                render(model.as_ref(), &text, output);
            }
        });
        Self(tx)
    }

    pub fn speak(&self, text: &str) -> Result<Receiver<Result<Clip>>> {
        if text.trim().trim_end_matches(['。', '.', '！', '!']) == "我在" {
            return Ok(acknowledgement());
        }
        let (tx, rx) = sync_channel(2);
        // sherpa's FFI converts input with CString::new().unwrap().
        self.0
            .send((text.replace('\0', " ").replace("Codex", "扣得克斯"), tx))
            .map_err(|_| anyhow::anyhow!("语音服务已退出"))?;
        Ok(rx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::speech::listen::Listener;
    use sherpa_onnx::LinearResampler;
    use std::time::Instant;

    #[test]
    fn preview_is_a_short_mono_reply() -> Result<()> {
        let wav = include_bytes!("speaker-18.wav");
        assert_eq!(&wav[..4], b"RIFF");
        assert_eq!(&wav[20..24], &[1, 0, 1, 0]); // PCM, mono
        assert_eq!(&wav[24..28], &RATE.to_le_bytes());
        assert_eq!(&wav[34..40], b"\x10\0data");
        let rx = acknowledgement();
        let clip = rx.recv()??;
        assert!(rx.recv().is_err());
        assert_eq!(clip.rate, RATE);
        assert!((RATE as usize / 2..RATE as usize).contains(&clip.samples.len()));
        assert!(audio::level(&clip.samples) > 0.3);
        Ok(())
    }

    #[test]
    fn short_phrases_keep_pauses_and_word_pronunciations() {
        let words = HashMap::from([
            ("我".into(), "我3".into()),
            ("处".into(), "ㄔㄨ4".into()),
            ("处理".into(), "ㄔㄨ2ㄌㄧ3".into()),
        ]);
        let phones = phrasing("我，处理。", &words).unwrap();
        assert_eq!(
            phones[0],
            "我3, ㄔㄨ2ㄌㄧ3."
                .chars()
                .map(|c| c as i32)
                .collect::<Vec<_>>()
        );
        assert!(phrasing("我，处理 2 件。", &words).is_none());
        assert!(phrasing("我，Codex。", &words).is_none());
        assert!(phrasing(&"我，处理。".repeat(10), &words).is_none());
        let mut pcm = vec![0.; RATE as usize];
        pcm[5000] = 0.5;
        pcm[13000] = 0.5;
        assert_eq!(trim_padding(&pcm), &pcm[3560..14441]);
    }

    #[test]
    #[ignore = "需要本地 Kokoro 和 SenseVoice，不联网、不播放"]
    fn speaker_18() -> Result<()> {
        let listener = Listener::new()?;
        let speaker = Speaker::start();
        assert_eq!(SPEAKER, 18);
        for (text, keyword, min_clips) in [
            ("今天下午可能会下雨，出门记得带伞。", "下雨", 1),
            ("Codex 还有 2 个任务在运行。完成后我会通知你。", "通知", 2),
        ] {
            let start = Instant::now();
            let mut pcm = vec![];
            let mut clips = 0;
            for part in speaker.speak(text)? {
                let clip = part?;
                clips += 1;
                assert_eq!(clip.rate, 24_000, "意外退回系统语音");
                assert!(clip.samples.iter().all(|v| v.is_finite()));
                if pcm.is_empty() {
                    println!("首段耗时 {:?}", start.elapsed());
                }
                pcm.extend(clip.samples);
            }
            assert!(clips >= min_clips && pcm.len() > RATE as usize);
            let input = LinearResampler::create(RATE, audio::RATE)
                .unwrap()
                .resample(&pcm, true);
            let result = listener.text(&input)?;
            println!(
                "{text} -> {result} ({:.2} 秒)",
                pcm.len() as f32 / RATE as f32
            );
            assert!(result.contains(keyword));
        }
        Ok(())
    }

    #[test]
    #[ignore = "需要 Windows 中文语音包，不联网、不播放"]
    fn system_fallback() -> Result<()> {
        assert!(load(Path::new("missing-voice-model")).is_err());
        let (tx, rx) = sync_channel(1);
        render(None, "我在。", tx);
        let clip = rx.recv()??;
        assert_eq!(clip.rate, audio::RATE);
        assert!(audio::level(&clip.samples) > 0.);
        Ok(())
    }
}
