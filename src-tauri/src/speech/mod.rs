//! A single worker owns capture and playback. The synthesizer produces PCM
//! in the background. No samples cross the webview boundary.
mod audio;
mod listen;
mod speak;
mod stage;
pub use stage::home as orb_home;

use crate::{
    engine::{self, Feedback},
    foreground::Target,
    store,
};
use anyhow::{bail, ensure, Context, Result};
use audio::{level, synthesize, Mic, Playback};
use listen::{Listener, FRAME};
use serde::Serialize;
use serde_json::json;
use speak::{Clip, Speaker};
use std::{
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering::SeqCst},
        mpsc::{Receiver, RecvTimeoutError},
        Condvar, Mutex,
    },
    thread,
    time::{Duration, Instant},
};
use tauri::{AppHandle as App, Emitter, Manager};

const FOLLOW_UP: Duration = Duration::from_secs(10);
const STEP: Duration = Duration::from_millis(32);

#[derive(Default, Clone, Serialize)]
pub struct Status {
    enabled: bool,
    preview: bool,
    phase: &'static str,
    message: String,
    origin: Option<stage::Origin>,
}

#[derive(Default)]
pub struct Service {
    enabled: AtomicBool,
    preview: AtomicBool,
    generation: AtomicU64,
    status: Mutex<Status>,
    project: Mutex<(String, String)>,
    flight: Mutex<Option<stage::Flight>>,
    landing: Condvar,
}

pub fn enabled(app: &App) -> bool {
    app.state::<Service>().enabled.load(SeqCst)
}

#[tauri::command]
pub fn speech_status(app: App) -> Status {
    let service = app.state::<Service>();
    let mut result = service.status.lock().unwrap().clone();
    result.enabled = service.enabled.load(SeqCst);
    result
}

// Only the synthetic preview records a local diagnostic. Never write transcripts,
// microphone levels or samples. The fields measure what the webview rendered.
#[derive(serde::Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewResult {
    input: f32,
    output: f32,
    thinking_frames: u32,
    focused: bool,
    diameter: f32,
    active_scale: f32,
    listening_drift: f32,
    center_error: f32,
    reduced_motion: bool,
    landing_error: f32,
    size_error: f32,
    speaking_drift: f32,
    peak_scale: f32,
    same_canvas: bool,
    return_frames: u32,
}

#[tauri::command]
pub fn speech_stage(
    app: App,
    window: tauri::WebviewWindow,
    id: u64,
    landed: bool,
    result: Option<PreviewResult>,
) -> Result<(), String> {
    let status = speech_status(app.clone());
    if window.label() != "main" || status.origin.map(|o| o.id) != Some(id) {
        return Ok(());
    }
    if !landed && status.phase != "returning" {
        return stage::ready(&window, id).map_err(|e| e.to_string());
    }
    if landed && status.phase == "returning" {
        stage::landed(&app.state::<Service>(), id);
        if status.preview {
            if let Some(bytes) = result.and_then(|data| serde_json::to_vec_pretty(&data).ok()) {
                let _ = std::fs::write(store::home().join("voice-preview.json"), bytes);
            }
        }
    }
    Ok(())
}

#[tauri::command]
pub fn speech_project(app: App, project: String, root: String) {
    *app.state::<Service>().project.lock().unwrap() = (project, root);
}

#[tauri::command]
pub fn speech_action(app: App, action: &str) -> Result<(), String> {
    let service = app.state::<Service>();
    match action {
        "enable" | "disable" => {
            let on = action == "enable";
            let saved = std::fs::write(
                store::home().join("speech-enabled"),
                if on { "1" } else { "0" },
            );
            if saved.is_err() && on {
                return Err("无法保存语音设置".into());
            }
            service.enabled.store(on, SeqCst);
            if let Some(item) = app.try_state::<tauri::menu::CheckMenuItem<tauri::Wry>>() {
                let _ = item.set_checked(on);
            }
            if saved.is_err() {
                service.generation.fetch_add(1, SeqCst);
                return Err("本次已关麦，无法保存设置".into());
            }
        }
        "preview" | "stop" | "retry" => {}
        _ => return Err("未知语音操作".into()),
    }
    service.preview.store(action == "preview", SeqCst);
    service.generation.fetch_add(1, SeqCst);
    Ok(())
}

pub fn start(app: App) {
    let service = app.state::<Service>();
    service.enabled.store(
        std::fs::read(store::home().join("speech-enabled")).is_ok_and(|v| v == b"1"),
        SeqCst,
    );
    thread::spawn(move || worker(app));
}

fn worker(app: App) {
    let service = app.state::<Service>();
    let mut detector = None;
    loop {
        let mut session = Session {
            app: &app,
            service: &service,
            generation: service.generation.load(SeqCst),
            preview: service.preview.swap(false, SeqCst),
            origin: None,
            target: None,
            chat: String::new(),
        };
        if !session.preview && !enabled(&app) {
            detector = None;
            session.status("off", "麦克风已关闭");
            while session.valid() {
                thread::sleep(Duration::from_millis(100));
            }
            continue;
        }
        let result = session.run(&mut detector);
        if session.origin.is_some() {
            if let Err(ref issue) = result {
                if session.valid() {
                    session.status("error", &issue.to_string());
                    session.pause(Duration::from_millis(2100));
                }
            }
            session.status("returning", "");
            stage::leave(&app);
            session.origin = None;
        }
        if !session.valid() {
            continue;
        }
        if let Err(issue) = result {
            session.status("error", &issue.to_string());
            if !enabled(&app) {
                detector = None;
                while session.valid() {
                    thread::sleep(Duration::from_millis(100));
                }
            } else {
                session.pause(Duration::from_secs(5));
            }
        }
    }
}

struct Session<'a> {
    app: &'a App,
    service: &'a Service,
    generation: u64,
    preview: bool,
    origin: Option<stage::Origin>,
    target: Option<Target>,
    chat: String,
}

impl Session<'_> {
    fn valid(&self) -> bool {
        self.service.generation.load(SeqCst) == self.generation
    }

    fn pause(&self, duration: Duration) -> bool {
        let until = Instant::now() + duration;
        while self.valid() && Instant::now() < until {
            thread::sleep(STEP.min(until.saturating_duration_since(Instant::now())));
        }
        self.valid()
    }

    fn status(&self, phase: &'static str, message: &str) {
        let data = Status {
            enabled: enabled(self.app),
            preview: self.preview,
            phase,
            message: message.into(),
            origin: self.origin,
        };
        *self.service.status.lock().unwrap() = data.clone();
        let _ = self.app.emit("speech-state", data);
    }

    fn volume(&self, value: f32) {
        let _ = self.app.emit_to("main", "speech-level", value);
    }

    fn enter(&mut self) -> Result<()> {
        if !self.preview {
            self.target = Target::current();
        }
        self.chat = engine::current_chat(self.app);
        self.origin = Some(stage::enter(self.app)?);
        self.status("listening", "正在听");
        Ok(())
    }

    fn run(&mut self, detector: &mut Option<Listener>) -> Result<()> {
        if !self.preview && !Mic::available() {
            *detector = None;
            bail!("未检测到麦克风，正在等待连接");
        }
        if detector.is_none() {
            self.status("loading", "正在加载本地语音");
            *detector = Some(Listener::new()?);
        }
        let listener = detector.as_mut().unwrap();
        listener.reset();
        if !self.valid() {
            return Ok(());
        }
        if self.preview {
            return self.demo(listener);
        }

        let mut speaker = None;
        // A microphone is owned only by capture(). It is physically dropped before
        // submitting, waiting or playing a reply. New streams have no echo backlog.
        while self.valid() {
            let Some(text) = self.capture(listener)? else {
                return Ok(());
            };
            if !self.valid() {
                return Ok(());
            }
            match command(&text) {
                Command::End => return Ok(()),
                Command::Mute => {
                    let _ = speech_action(self.app.clone(), "disable");
                    return Ok(());
                }
                Command::Message => {}
            }
            // Load in parallel with Codex, then reuse the model for follow-ups.
            let voice = speaker.get_or_insert_with(Speaker::start);
            let Some(reply) = self.ask(text)? else {
                return Ok(());
            };
            if !self.valid() || engine::current_chat(self.app) != self.chat {
                return Ok(());
            }
            self.play(voice.speak(&spoken(&reply))?)?;
            if !self.pause(Duration::from_millis(380))
                || engine::current_chat(self.app) != self.chat
            {
                return Ok(());
            }
            listener.reset();
        }
        Ok(())
    }

    fn capture(&mut self, listener: &mut Listener) -> Result<Option<String>> {
        let mut mic = Mic::open()?;
        let mut first = self.origin.is_none();
        if first {
            self.status("armed", "说“露娜”即可唤醒");
        } else {
            self.status("follow", "可以继续说");
        }
        let mut deadline = Instant::now() + FOLLOW_UP;
        let mut buffer = Vec::new();
        let mut talking = false;
        while self.valid() {
            mic.read(&mut buffer)?;
            let n = buffer.len() / FRAME * FRAME;
            for frame in buffer[..n].chunks_exact(FRAME) {
                if !self.valid() {
                    return Ok(None);
                }
                if self.origin.is_none() {
                    if !listener.wake(frame) {
                        continue;
                    }
                    self.enter()?;
                    deadline = Instant::now() + FOLLOW_UP;
                } else {
                    listener.feed(frame);
                }
                self.volume(level(frame));
                if !talking && listener.talking() {
                    self.status("listening", "正在听");
                    talking = true;
                }
                if let Some(segment) = listener.segment() {
                    ensure!(
                        segment.len() < 25 * audio::RATE as usize,
                        "语音过长，请分段说，这次没有发送"
                    );
                    self.status("thinking", "正在思考");
                    self.volume(0.);
                    let raw = listener.text(&segment)?;
                    let Some(content) = transcript(&raw, first) else {
                        // Require independent ASR confirmation of a short wake word.
                        return Ok(None);
                    };
                    if !content.is_empty() {
                        return Ok(Some(content));
                    }
                    // A standalone wake word must not create an empty Codex turn.
                    // Keep the open stream and buffered samples for the next phrase.
                    first = false;
                    talking = false;
                    deadline = Instant::now() + FOLLOW_UP;
                    self.status("follow", "我在");
                }
                if !listener.talking() && Instant::now() > deadline {
                    return Ok(None);
                }
            }
            buffer.drain(..n);
        }
        Ok(None)
    }

    fn ask(&self, text: String) -> Result<Option<String>> {
        let (project, root) = self.service.project.lock().unwrap().clone();
        let v = json!({"text":text,"project":project,"root":root});
        if !self.valid() || self.preview || !enabled(self.app) {
            return Ok(None);
        }
        let rx = engine::submit(self.app.clone(), v, Some((&self.chat, self.target.clone())))?;
        let start = Instant::now();
        let mut job: Option<String> = None;
        while self.valid() && self.chat == engine::current_chat(self.app) {
            if start.elapsed() >= Duration::from_secs(90) {
                return Ok(Some("还在处理，稍后请在对话里查看结果。".into()));
            }
            if let Some(ref id) = job {
                if let Some(reply) = engine::spoken_job(self.app, id) {
                    return Ok(Some(reply));
                }
                self.pause(Duration::from_millis(200));
            } else {
                match rx.recv_timeout(Duration::from_millis(80)) {
                    Ok(Feedback::Say(reply)) => return Ok(Some(reply)),
                    Ok(Feedback::Job(id)) => job = Some(id),
                    Err(RecvTimeoutError::Disconnected) => bail!("回复已中断"),
                    Err(RecvTimeoutError::Timeout) => (),
                }
            }
        }
        Ok(None)
    }

    fn play(&self, clips: Receiver<Result<Clip>>) -> Result<()> {
        let active =
            || self.valid() && (self.preview || self.chat == engine::current_chat(self.app));
        let mut started = false;
        while active() {
            let clip = match clips.recv_timeout(STEP) {
                Ok(clip) => clip.context("无法合成语音，请检查本地模型和中文语音包")?,
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => {
                    ensure!(started, "未生成语音");
                    break;
                }
            };
            if !active() {
                break;
            }
            let out = Playback::start(&clip.samples, clip.rate)
                .context("无法播放，请检查默认输出设备")?;
            if !started {
                let caption = if clip.rate == audio::RATE {
                    "正在回答（系统语音）"
                } else {
                    "正在回答"
                };
                self.status("speaking", caption);
                started = true;
            }
            while active() {
                let Some(value) = out.meter()? else { break };
                self.volume(value);
                thread::sleep(STEP);
            }
            self.volume(0.);
        }
        Ok(())
    }

    // Isolated from both Mic and submit, even when wake-word listening is enabled.
    fn demo(&mut self, listener: &mut Listener) -> Result<()> {
        self.status("loading", "正在准备语音预览");
        let mut input = vec![0.; 6400];
        input.extend(synthesize("露娜帮我看一下今天的天气")?);
        input.extend(vec![0.; 24000]);
        for frame in input.chunks_exact(FRAME) {
            if !self.valid() {
                return Ok(());
            }
            if self.origin.is_none() {
                if !listener.wake(frame) {
                    continue;
                }
                self.enter()?;
            } else {
                listener.feed(frame);
            }
            self.volume(level(frame));
            if let Some(segment) = listener.segment() {
                self.status("thinking", "正在思考");
                let text = listener.text(&segment)?;
                ensure!(
                    transcript(&text, true).is_some_and(|s| s.contains("天气")),
                    "本地转写自检未通过"
                );
                if !self.pause(Duration::from_millis(1500)) {
                    return Ok(());
                }
                self.play(speak::acknowledgement())?;
                if !self.valid() {
                    return Ok(());
                }
                self.status("follow", "自检完成");
                self.pause(Duration::from_secs(2));
                return Ok(());
            }
            thread::sleep(STEP);
        }
        bail!("唤醒或断句自检未通过")
    }
}

fn transcript(raw: &str, first: bool) -> Option<String> {
    let punctuation = |c: char| c.is_whitespace() || "，,。.!！?？、：:~～".contains(c);
    let text = raw.trim_matches(punctuation);
    for name in [
        "露娜", "路娜", "鹿娜", "露那", "路那", "露纳", "路纳", "卢娜", "卢纳", "鲁娜", "luna",
        "lunna", "lu娜", "lu na",
    ] {
        if text
            .get(..name.len())
            .is_some_and(|s| s.eq_ignore_ascii_case(name))
        {
            return Some(text[name.len()..].trim_start_matches(punctuation).into());
        }
    }
    (!first).then(|| text.to_string())
}

#[derive(Debug, PartialEq)]
enum Command {
    End,
    Mute,
    Message,
}

fn command(text: &str) -> Command {
    match text {
        "结束对话" | "退出对话" | "结束语音" | "退出语音" | "再见" | "先这样" | "不用了"
        | "退下吧" => Command::End,
        "关闭麦克风" | "关麦" | "停止监听" => Command::Mute,
        _ => Command::Message,
    }
}

fn spoken(text: &str) -> String {
    let mut plain = String::new();
    for line in text.lines() {
        if line.trim_start().starts_with("```") {
            break;
        }
        for word in line.split_whitespace() {
            let word = word.split("http").next().unwrap_or_default();
            plain.push_str(&word.replace(['`', '*', '#', '[', ']', '(', ')'], " "));
            plain.push(' ');
        }
        if plain.chars().count() > 220 {
            break;
        }
    }
    if plain.trim().is_empty() {
        return "请在对话里查看完整内容。".into();
    }
    if plain.chars().count() > 220 || text.contains("```") {
        return format!(
            "{}。完整内容请在对话里查看。",
            store::clip(plain.trim(), 200)
        );
    }
    plain.trim().into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_commands_work_after_wake_or_during_follow_up() {
        for (utterance, first) in [
            ("露娜，帮我看看这个。", true),
            ("翻译当前窗口的英文", false),
        ] {
            let text = transcript(utterance, first).unwrap();
            let decision = crate::router::focus_decision(&json!({"message":text})).unwrap();
            assert!(crate::router::uses_foreground(&text, &decision));
        }
    }

    #[test]
    fn wake_confirmation_and_follow_up() {
        assert_eq!(
            transcript("露娜，帮我查一下。", true).as_deref(),
            Some("帮我查一下")
        );
        assert_eq!(transcript("LUNA! ", true).as_deref(), Some(""));
        assert_eq!(transcript("周末呢？", false).as_deref(), Some("周末呢"));
        assert_eq!(transcript("路上很堵", true), None);
        assert_eq!(transcript("别喊露娜", true), None);
        assert_eq!(transcript("嗯", true), None);
    }

    #[test]
    fn only_exact_local_controls_end_or_mute() {
        assert_eq!(command("关闭麦克风"), Command::Mute);
        assert_eq!(command("结束对话"), Command::End);
        assert_eq!(command("再见"), Command::End);
        assert_eq!(command("怎样关闭麦克风"), Command::Message);
        assert_eq!(command("停止这个任务"), Command::Message);
    }

    #[test]
    fn volume_tracks_pcm_and_respects_silence() {
        assert_eq!(level(&[]), 0.);
        assert_eq!(level(&[0.; FRAME]), 0.);
        assert!(level(&[0.01; FRAME]) < level(&[-0.2; FRAME]));
        assert_eq!(level(&[-1.; FRAME]), 1.);
    }

    #[test]
    fn concise_speech_preserves_text_outside_audio() {
        assert_eq!(spoken("我在。"), "我在。");
        assert!(!spoken("参考 [文档](https://example.test/secret)").contains("secret"));
        assert!(spoken(&"回答".repeat(300)).chars().count() < 230);
    }
}
