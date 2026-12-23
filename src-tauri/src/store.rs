use anyhow::{bail, Context, Result};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::{
    path::{Path, PathBuf},
    ptr::{null, null_mut},
    time::SystemTime,
};
use windows_sys::Win32::{Foundation::LocalFree, Security::Cryptography::*};
pub const LUNA: &str = "gpt-6-luna";
pub const SOL: &str = "gpt-6.2-sol";
pub const TERRA: &str = "gpt-6.1-terra";
pub fn id() -> String {
    uuid::Uuid::new_v4().simple().to_string()
}
pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}
pub fn clip(s: &str, n: usize) -> String {
    let mut it = s.chars();
    let mut r: String = it.by_ref().take(n).collect();
    if it.next().is_some() {
        r.push('…')
    }
    r
}

#[derive(Clone, Serialize, Deserialize, Default, Debug)]
#[serde(default)]
pub struct Project {
    pub id: String,
    pub name: String,
    pub roots: Vec<String>,
}
#[derive(Clone, Serialize, Deserialize, Default, Debug)]
#[serde(default)]
pub struct Message {
    pub role: String,
    pub text: String,
    pub task: String,
    pub tag: String,
    pub ts: u64,
}
#[derive(Clone, Serialize, Deserialize, Default, Debug)]
#[serde(default)]
pub struct Chat {
    pub id: String,
    pub title: String,
    pub messages: Vec<Message>,
    pub summary: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub pending_details: String,
    pub through: usize,
    pub private: bool,
}
#[derive(Clone, Serialize, Deserialize, Default, Debug)]
pub struct Memory {
    pub id: String,
    pub scope: String,
    pub text: String,
    pub ts: u64,
}
#[derive(Clone, Serialize, Deserialize, Default, Debug)]
#[serde(default)]
pub struct Task {
    pub id: String,
    pub chat: String,
    pub title: String,
    pub project: String,
    pub name: String,
    pub root: String,
    pub thread: String,
    /// Nonempty only for a native Codex worker. Empty for imported/legacy windows.
    pub agent: String,
    pub parent: String,
    #[serde(skip)]
    pub pending: Vec<String>,
    #[serde(skip)]
    pub pending_write: bool,
    #[serde(skip)]
    pub pending_read_only: bool,
    pub turn: String,
    pub model: String,
    pub effort: String,
    pub status: String,
    pub stage: String,
    pub prompts: Vec<String>,
    pub result: String,
    pub progress: Vec<String>,
    pub ts: u64,
    /// Scheduling intent, independent of the Codex sandbox.
    pub write: bool,
    pub read_only: bool,
    pub lookup: Option<crate::activity::Lookup>,
    pub usage: u64,
    pub window: u64,
    pub checkpoint: String,
    pub actual: String,
    pub private: bool,
    #[serde(skip_deserializing)]
    pub approval: Option<(String, String)>,
    #[serde(skip_deserializing)]
    pub partial: String,
}
impl Task {
    pub fn restricted(&self) -> bool {
        self.read_only || self.lookup.is_some()
    }

    pub fn busy(&self) -> bool {
        matches!(
            self.status.as_str(),
            "queued" | "running" | "waiting" | "stopping"
        )
    }
    pub fn log(&mut self, s: &str) {
        self.stage = clip(s, 180);
        if self.progress.last() != Some(&self.stage) {
            self.progress.push(self.stage.clone());
            if self.progress.len() > 32 {
                self.progress.remove(0);
            }
        }
    }
}
#[derive(Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Data {
    pub chats: Vec<Chat>,
    pub tasks: Vec<Task>,
    pub memories: Vec<Memory>,
    pub active: String,
    pub assistant: String,
    pub aliases: std::collections::BTreeMap<String, String>,
}
impl Data {
    pub fn new_chat(&mut self, private: bool) {
        self.active = id();
        self.chats.insert(
            0,
            Chat {
                id: self.active.clone(),
                title: if private { "临时聊天" } else { "新对话" }.into(),
                private,
                ..Default::default()
            },
        )
    }
    pub fn task(&mut self, k: &str) -> Result<&mut Task> {
        self.tasks
            .iter_mut()
            .find(|t| t.id == k)
            .context("没有找到任务")
    }
    pub fn msg(&mut self, chat: &str, role: &str, text: &str, task: &str, tag: &str) {
        if let Some(c) = self.chats.iter_mut().find(|c| c.id == chat) {
            c.pending_details.clear();
            if c.messages.is_empty() && role == "user" && !c.private {
                c.title = clip(text, 22)
            }
            c.messages.push(Message {
                role: role.into(),
                text: text.into(),
                task: task.into(),
                tag: tag.into(),
                ts: now(),
            })
        }
    }
    pub fn report(&mut self, chat: &str, text: &str, task: &str, tag: &str) {
        let (brief, details) = crate::voice::report(text);
        if let Some(c) = self.chats.iter_mut().find(|c| c.id == chat) {
            // Replace only our own pending notice, never an intervening message.
            if let Some(last) = c.messages.last_mut().filter(|m| {
                !task.is_empty() && m.task == task && m.role == "assistant" && m.tag == "查询中"
            }) {
                last.text = brief;
                last.tag = tag.into();
                last.ts = now();
            } else {
                c.messages.push(Message {
                    role: "assistant".into(),
                    text: brief,
                    task: task.into(),
                    tag: tag.into(),
                    ts: now(),
                });
            }
            c.pending_details = details.to_owned();
        }
    }
    pub fn forget_context(&mut self) {
        for c in &mut self.chats {
            c.summary.clear();
            c.pending_details.clear();
            c.through = c.messages.len();
        }
    }
    pub fn prepare(&mut self) {
        if !self.chats.iter().any(|c| c.id == self.active) {
            self.new_chat(false)
        }
        for t in &mut self.tasks {
            if t.busy() {
                t.status = "unknown".into();
                t.log("上次连接中断，请核对执行记录，任务不会自动重发。")
            }
        }
    }
}
pub fn home() -> PathBuf {
    PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap()).join("Luna")
}
fn protect(input: &[u8], encode: bool) -> Result<Vec<u8>> {
    let src = CRYPT_INTEGER_BLOB {
        cbData: input.len().try_into()?,
        pbData: input.as_ptr() as _,
    };
    let mut out = CRYPT_INTEGER_BLOB::default();
    // DPAPI allocates its output with LocalAlloc. Only copy it on success and always free the allocation.
    unsafe {
        let ok = if encode {
            CryptProtectData(
                &src,
                null(),
                null(),
                null_mut(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        } else {
            CryptUnprotectData(
                &src,
                null_mut(),
                null(),
                null_mut(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        };
        if ok == 0 {
            bail!(
                "Windows 本地数据保护失败，原始数据未覆盖。{}",
                std::io::Error::last_os_error()
            )
        }
        let bytes = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        LocalFree(out.pbData as _);
        Ok(bytes)
    }
}
pub struct Vault {
    db: Connection,
    pub key: String,
}
impl Vault {
    pub fn open(path: &Path, key: String) -> Result<(Self, Data)> {
        let db = Connection::open(path)?;
        db.execute_batch("PRAGMA secure_delete=ON; CREATE TABLE IF NOT EXISTS profiles(account TEXT PRIMARY KEY, payload BLOB NOT NULL, updated INTEGER NOT NULL);")?;
        let buf: Option<Vec<u8>> = db
            .query_row(
                "SELECT payload FROM profiles WHERE account=?1",
                [&key],
                |r| r.get(0),
            )
            .optional()?;
        let mut d: Data = match buf {
            Some(b) => serde_json::from_slice(&protect(&b, false)?)?,
            None => Data::default(),
        };
        d.prepare();
        Ok((Self { db, key }, d))
    }
    pub fn save(&self, d: &Data) -> Result<()> {
        let mut data = d.clone();
        data.chats.retain(|c| !c.private);
        data.tasks.retain(|t| !t.private);
        for t in &mut data.tasks {
            t.partial.clear();
            t.approval = None;
        }
        if !data.chats.iter().any(|c| c.id == data.active) {
            data.active = data.chats.first().map(|c| c.id.clone()).unwrap_or_default();
        }
        let bytes = protect(&serde_json::to_vec(&data)?, true)?;
        self.db.execute(
            "INSERT OR REPLACE INTO profiles VALUES (?1,?2,?3)",
            params![self.key, bytes, now()],
        )?;
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn private_data() {
        let path = std::env::temp_dir().join(id());
        let (v, mut d) = Vault::open(&path, "a".into()).unwrap();
        let c = d.active.clone();
        d.msg(&c, "user", "luna-canary-123", "", "");
        d.new_chat(true);
        let p = d.active.clone();
        d.msg(&p, "user", "temporary", "", "");
        v.save(&d).unwrap();
        drop(v);
        assert!(
            !String::from_utf8_lossy(&std::fs::read(&path).unwrap()).contains("luna-canary-123")
        );
        let (_, r) = Vault::open(&path, "a".into()).unwrap();
        assert_eq!(r.chats.len(), 1);
        assert_eq!(r.chats[0].messages[0].text, "luna-canary-123");
        let (_, other) = Vault::open(&path, "b".into()).unwrap();
        assert!(other.chats[0].messages.is_empty());
        std::fs::remove_file(path).unwrap();
    }
}
