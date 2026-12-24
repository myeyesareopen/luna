//! Only inspect artifacts explicitly referenced by the matched thread. No shell,
//! directory search, executable arguments, or paths supplied by the summary model.
use crate::store::{clip, now};
use regex::Regex;
use serde_json::{json, Value as V};
use std::{
    fs::{self, File},
    io::{Read, Seek, SeekFrom},
    os::windows::fs::MetadataExt,
    path::{Component, Path, PathBuf},
    sync::LazyLock,
    time::UNIX_EPOCH,
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, FILETIME},
    System::Threading::{
        GetProcessTimes, OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
    },
};

static SENSITIVE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
    r#"(?i)authorization|bearer\s|cookie|api[_-]?key|password|passwd|secret|credential|access[_-]?token|refresh[_-]?token|token["']?\s*[:=]|private.key|sk-[a-z0-9_-]{10}|gh[pousr]_|eyJ[\w-]{15,}\.|凭据|令牌|密钥|密码|[a-z0-9+/=_-]{60,}|https?://\S+[?@]"#
).unwrap()
});

pub(super) fn excerpt(text: &str, limit: usize) -> String {
    let mut result = String::new();
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        if line.len() > 4096 || SENSITIVE.is_match(line) || line.contains('\0') {
            continue;
        }
        if !result.is_empty() {
            result.push('\n');
        }
        result.push_str(line);
        if result.len() > limit * 4 {
            break;
        }
    }
    clip(&result, limit)
}

static PROGRESS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
    r"(?i)进度|训练|更新|完成|测试|通过|失败|错误|警告|中断|停止|运行|进程|结果|状态|耗时|评分|准确率|保存|剩余|开始|结束|退出|阻塞|速度|\d+\s*(/|%|of)\s*\d*|\b(?:epoch|step|iter|iteration|loss|acc|accuracy|elapsed|eta|progress|passed|failed|fail|tests?|errors?|warning|completed|success|finished|training|running|stopped|exit|status|done|processed|built|saved|verified|timeout|fatal|exception|score|pid)\b"
).unwrap()
});

pub(super) fn signals(text: &str, count: usize) -> String {
    let mut rows: Vec<_> = text
        .lines()
        .rev()
        .filter(|l| {
            l.len() <= 1024 && PROGRESS.is_match(l) && !SENSITIVE.is_match(l) && !l.contains('\0')
        })
        .map(|l| clip(l.trim(), 240))
        .take(count)
        .collect();
    rows.reverse();
    rows.join("\n")
}

static PID: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)(?:(?-u:\bpid\b)|process\s*id|进程号|进程\s*id)[^\d\r\n]{0,12}([0-9]{2,9})(?-u:\b)",
    )
    .unwrap()
});
// Capture quoted paths (including spaces), Markdown links, and bare command arguments.
static LOG: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
    r#"(?i)(?:["'(\x60]([^"'\x60()\r\n<>|]+\.(?:log|out|jsonl?|csv))["')\x60]|((?:[a-z]:)?[\w./\\-]+\.(?:log|out|jsonl?|csv))\b)"#
).unwrap()
});

#[derive(Default)]
pub(super) struct Evidence {
    files: Vec<PathBuf>,
    logs: Vec<PathBuf>,
    pids: Vec<(u32, u64)>,
}

fn log_allowed(path: &Path) -> bool {
    let name = path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase();
    if name.ends_with(".log") || name.ends_with(".out") {
        return true;
    }
    [
        "progress", "status", "metrics", "results", "train", "training", "summary", "events",
    ]
    .iter()
    .any(|key| name.split(['.', '-', '_']).any(|s| s == *key))
        && matches!(name.rsplit('.').next(), Some("json" | "jsonl" | "csv"))
}

fn safe_root(root: &Path) -> bool {
    // Don't probe network/namespace paths, a whole volume, or the user's home.
    if !matches!(root.components().next(),Some(Component::Prefix(p)) if matches!(p.kind(),std::path::Prefix::Disk(_)))
        || !root.is_absolute()
        || root.file_name().is_none()
    {
        return false;
    }
    if root.components().any(|c|matches!(c,Component::ParentDir) ||
        matches!(c,Component::Normal(n) if matches!(n.to_string_lossy().to_ascii_lowercase().as_str(),
            ".codex"|".ssh"|".aws"|".gnupg"|".git"))) {
        return false;
    }
    for key in [
        "USERPROFILE",
        "SystemRoot",
        "ProgramFiles",
        "ProgramData",
        "LOCALAPPDATA",
        "APPDATA",
    ] {
        if std::env::var_os(key).is_some_and(|p| root.as_os_str().eq_ignore_ascii_case(&p)) {
            return false;
        }
    }
    true
}

fn safe_relative(path: &Path) -> bool {
    path.components().all(|c| {
        let Component::Normal(name) = c else {
            return false;
        };
        let lower = name.to_string_lossy().to_ascii_lowercase();
        !lower.starts_with('.')
            && !lower.ends_with(['.', ' '])
            && !lower.contains(':')
            && !matches!(
                lower.as_str(),
                "appdata" | "node_modules" | "windows" | "users" | "auth.json" | "credentials.json"
            )
            && !lower.ends_with(".key")
            && !lower.ends_with(".pem")
            && !SENSITIVE.is_match(&lower)
    })
}

fn distinct(list: &mut Vec<PathBuf>, file: PathBuf, limit: usize) {
    if list.len() < limit && !list.contains(&file) {
        list.push(file);
    }
}

impl Evidence {
    // Called newest first. Collect paths here, then check only a small bounded set on disk.
    pub fn file(&mut self, root: &Path, file: &str) {
        if !file.is_empty() {
            if let Some(path) = relative(root, root, file) {
                distinct(&mut self.files, path, 10)
            }
        }
    }

    pub fn references(&mut self, root: &Path, base: &Path, text: &str, when: u64) {
        if when != 0 && self.pids.len() < 6 {
            for caps in PID.captures_iter(text).take(6) {
                if let Ok(pid) = caps[1].parse::<u32>() {
                    if self.pids.len() < 6 && pid > 4 && !self.pids.iter().any(|v| v.0 == pid) {
                        self.pids.push((pid, when));
                    }
                }
            }
        }
        if self.logs.len() >= 12 {
            return;
        }
        for caps in LOG.captures_iter(text).take(24) {
            let raw = caps.get(1).or_else(|| caps.get(2)).unwrap().as_str();
            if raw.len() > 1024 {
                continue;
            }
            if let Some(path) = relative(root, base, raw) {
                if log_allowed(&path) {
                    distinct(&mut self.logs, path, 12);
                }
            }
        }
    }

    pub fn inspect(self, root: &Path) -> V {
        let processes: Vec<_> = self
            .pids
            .into_iter()
            .filter_map(|(pid, when)| process(pid, when))
            .collect();
        let mut data = json!({"核查时间戳秒":now()/1000,"会话提及且启动时间相符的存活进程":processes,
            "说明":"仅核实会话提及的进程号和路径。找不到或无权限不代表任务已停止。"});
        if !safe_root(root) || !root.is_dir() {
            data["文件核查"] = json!("项目目录不可用或范围过大，仅参考会话和进程证据");
            return data;
        }
        let mut logs: Vec<_> = self
            .logs
            .iter()
            .filter_map(|p| stat(root, p, true))
            .collect();
        logs.sort_by_key(|r| std::cmp::Reverse(r["修改时间戳秒"].as_u64()));
        logs.truncate(5);
        data["当前日志"] = json!(logs);
        data["会话变更文件的现状"] = json!(self
            .files
            .iter()
            .map(|p| stat(root, p, false)
                .unwrap_or_else(|| json!({"路径":p,"状态":"未找到或不可访问"})))
            .collect::<Vec<_>>());
        data
    }
}

fn relative(root: &Path, base: &Path, raw: &str) -> Option<PathBuf> {
    let s = if raw.starts_with('/') && raw.as_bytes().get(2) == Some(&b':') {
        &raw[1..]
    } else {
        raw
    };
    let joined = base.join(s);
    // Lexically normalize a command's relative path before any filesystem access.
    let mut result = PathBuf::new();
    for part in joined.strip_prefix(root).ok()?.components() {
        match part {
            Component::Normal(name) => result.push(name),
            Component::CurDir => (),
            Component::ParentDir if result.pop() => (),
            _ => return None,
        }
    }
    (!result.as_os_str().is_empty() && safe_relative(&result)).then_some(result)
}

fn stat(root: &Path, rel: &Path, log: bool) -> Option<V> {
    let mut path = root.to_path_buf();
    for component in rel.components() {
        path.push(component);
        // Reject reparse points (including junctions and cloud placeholders).
        if fs::symlink_metadata(&path).ok()?.file_attributes() & 0x400 != 0 {
            return None;
        }
    }
    if !path
        .canonicalize()
        .ok()?
        .starts_with(root.canonicalize().ok()?)
    {
        return None;
    }
    let m = fs::metadata(&path).ok()?;
    if !m.is_file() {
        return None;
    }
    let modified = m
        .modified()
        .ok()?
        .duration_since(UNIX_EPOCH)
        .ok()?
        .as_secs();
    let age = (now() / 1000).saturating_sub(modified);
    let mut entry = json!({"路径":rel,"字节":m.len(),"修改时间戳秒":modified,"距核查秒":age});
    if log {
        entry["末尾进展"] = json!(read_tail(&path).unwrap_or_default());
        if age > 900 {
            entry["时效"] = json!("超过 15 分钟未更新，只能证明历史状态");
        }
    }
    Some(entry)
}

fn read_tail(path: &Path) -> Option<String> {
    let mut file = File::open(path).ok()?;
    let size = file.metadata().ok()?.len();
    let offset = size.saturating_sub(8192);
    file.seek(SeekFrom::Start(offset)).ok()?;
    let mut buf = vec![];
    file.take(8192).read_to_end(&mut buf).ok()?;
    if buf.contains(&0) {
        return None;
    }
    let text = String::from_utf8_lossy(&buf);
    let tail = if offset > 0 {
        text.split_once('\n')?.1
    } else {
        &text
    };
    Some(signals(tail, 5))
}

fn process(pid: u32, observed_ms: u64) -> Option<V> {
    // SAFETY: the handle is opened for limited queries only, all buffers live
    // through the calls, and the handle is closed before any early return.
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            return None;
        }
        let mut times = [FILETIME::default(); 4];
        let [start, end, kernel, user] = &mut times;
        let mut path = [0u16; 1024];
        let mut len = path.len() as u32;
        let ok = GetProcessTimes(handle, start, end, kernel, user) != 0
            && QueryFullProcessImageNameW(handle, 0, path.as_mut_ptr(), &mut len) != 0;
        CloseHandle(handle);
        let ticks = |t: &FILETIME| (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime);
        if !ok || ticks(end) != 0 {
            return None;
        }
        let ms = (ticks(start) / 10000).checked_sub(11644473600000)?;
        if ms > observed_ms {
            return None;
        } // PID was reused.
        let name = String::from_utf16_lossy(&path[..len as usize]);
        Some(
            json!({"PID":pid,"程序":Path::new(&name).file_name()?.to_str()?,
            "启动时间戳秒":ms/1000,"累计CPU秒":(ticks(kernel)+ticks(user))/10000000}),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_referenced_local_log_tails_and_valid_pids() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        let dir = root.join("工作 目录");
        fs::create_dir(&dir).unwrap();
        let log = dir.join("run.log");
        fs::write(
            &log,
            format!(
                "old progress\n{}\n训练 C 576 / 1024\nAPI_KEY=never-show status\n",
                "a".repeat(9000)
            ),
        )
        .unwrap();
        fs::write(dir.join("unrelated.log"), "测试通过 unrelated").unwrap();
        let mut evidence = Evidence::default();
        let pid = std::process::id();
        let message = format!(
            "PID 仍为 {pid}。[日志](/{})",
            log.display().to_string().replace('\\', "/")
        );
        evidence.references(root, root, &message, now());
        let data = evidence.inspect(root);
        assert_eq!(data["会话提及且启动时间相符的存活进程"][0]["PID"], pid);
        assert_eq!(data["当前日志"][0]["末尾进展"], "训练 C 576 / 1024");
        assert!(!data.to_string().contains("unrelated"));
        assert!(!data.to_string().contains("never-show"));
        assert!(process(pid, 1).is_none());
        File::options()
            .write(true)
            .open(&log)
            .unwrap()
            .set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(3600))
            .unwrap();
        let entry = stat(root, log.strip_prefix(root).unwrap(), true).unwrap();
        assert!(entry["时效"].is_string());
    }

    #[test]
    fn paths_stay_under_project_even_when_command_working_dir_is_nested() {
        let root = Path::new("D:/demo");
        let nested = root.join("src/train");
        assert_eq!(
            relative(root, &nested, "../../work/run.log").unwrap(),
            Path::new("work/run.log")
        );
        for name in [
            "D:/other/run.log",
            "../../../external.log",
            "//host/share/test.log",
            "status.log:stream",
            "../.env",
            "..\\.codex\\config.toml",
            "api_key.log",
        ] {
            assert!(relative(root, &nested, name).is_none(), "{name}");
        }
        assert!(!safe_root(Path::new("C:/")));
        assert!(!safe_root(Path::new("//server/share/path")));
        assert!(!log_allowed(Path::new("unrelated.json")));
    }
}
