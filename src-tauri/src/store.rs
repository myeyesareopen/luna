use anyhow::{bail, ensure, Context, Result};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::{
    path::{Path, PathBuf},
    ptr::{null, null_mut},
    time::SystemTime,
};
use windows_sys::Win32::{Foundation::LocalFree, Security::Cryptography::*};
pub const MODEL: &str = "deepseek-v4.1-flash";
pub const ROUTE_EFFORT: &str = "low";
pub const WORK_EFFORT: &str = "xhigh";

pub fn s(v: &serde_json::Value) -> &str {
    v.as_str().unwrap_or_default()
}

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
    pub session: String,
    pub agent: String,
    pub computer: bool,
    pub legacy: bool,
    pub session_role: String,
    pub session_root: String,
    #[serde(skip)]
    pub pending: Vec<String>,
    #[serde(skip)]
    pub pending_write: bool,
    #[serde(skip)]
    pub pending_read_only: bool,
    pub run_id: String,
    pub model: String,
    pub effort: String,
    pub status: String,
    pub stage: String,
    pub prompts: Vec<String>,
    pub result: String,
    pub progress: Vec<String>,
    pub ts: u64,
    /// Scheduling intent. Actual access is enforced by the DSH process.
    pub write: bool,
    pub read_only: bool,
    pub lookup: Option<crate::activity::Lookup>,
    pub usage: u64,
    pub window: u64,
    pub checkpoint: String,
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
    pub projects: Vec<Project>,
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
    fn import_history(&mut self) {
        // Keep archived messages for display, outside automatic routing and summaries.
        self.forget_context();
        for t in &mut self.tasks {
            // An archived task can only start a fresh session after explicit selection.
            t.legacy = true;
            if t.checkpoint.is_empty() {
                t.checkpoint = format!("{}\n{}", t.title, clip(&t.result, 1500));
            }
            t.session.clear();
            t.agent.clear();
            t.run_id.clear();
            t.model.clear();
            t.effort.clear();
            if t.project.is_empty() || t.root.is_empty() {
                continue;
            }
            if let Some(p) = self.projects.iter_mut().find(|p| p.id == t.project) {
                if !p.roots.contains(&t.root) {
                    p.roots.push(t.root.clone());
                }
            } else {
                self.projects.push(Project {
                    id: t.project.clone(),
                    name: t.name.clone(),
                    roots: vec![t.root.clone()],
                });
            }
        }
        self.prepare();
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
const KEY_FILE: &str = "codimixa.key";

fn environment_key() -> Option<String> {
    std::env::var("CODIMIXA_API_KEY")
        .ok()
        .filter(|v| !v.trim().is_empty())
}

pub fn key_source() -> &'static str {
    if environment_key().is_some() {
        "environment"
    } else if home().join(KEY_FILE).is_file() {
        "local"
    } else {
        "missing"
    }
}

pub fn gateway_key() -> Result<String> {
    if let Some(key) = environment_key() {
        return Ok(key);
    }
    let bytes =
        std::fs::read(home().join(KEY_FILE)).context("请在偏好设置中填写 Codimixa API Key")?;
    let plain = protect(&bytes, false).context("无法读取本机密钥，请在偏好设置重新填写")?;
    String::from_utf8(plain).map_err(|_| anyhow::anyhow!("保存的密钥无效"))
}

pub fn save_gateway_key(key: &str) -> Result<()> {
    ensure!(
        environment_key().is_none(),
        "当前使用 CODIMIXA_API_KEY 环境变量"
    );
    store_key(&home(), key)
}

fn store_key(dir: &Path, key: &str) -> Result<()> {
    use std::io::Write;
    let path = dir.join(KEY_FILE);
    if key.is_empty() {
        if path.is_file() {
            std::fs::remove_file(path)?;
        }
        return Ok(());
    }
    ensure!(
        (8..=4096).contains(&key.len()) && key.bytes().all(|c| c.is_ascii_graphic()),
        "请检查 API Key 是否完整，不能包含空格或换行"
    );
    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    tmp.write_all(&protect(key.as_bytes(), true)?)?;
    tmp.as_file().sync_all()?;
    tmp.persist(path)?;
    Ok(())
}

pub struct Vault {
    db: Connection,
    pub key: String,
}
impl Vault {
    /// Import each encrypted profile separately. Never open the original for writing.
    pub fn local(dir: &Path, selection: Option<&str>) -> Result<(Self, Data, Vec<String>)> {
        std::fs::create_dir_all(dir)?;
        let dest = dir.join("luna-dsh.db");
        let mut db = Connection::open(&dest)?;
        db.execute_batch("PRAGMA secure_delete=ON; CREATE TABLE IF NOT EXISTS profiles(account TEXT PRIMARY KEY, payload BLOB NOT NULL, updated INTEGER NOT NULL);
            CREATE TABLE IF NOT EXISTS local_state(id INTEGER PRIMARY KEY CHECK(id=1), active TEXT NOT NULL);")?;
        let tx = db.transaction()?;
        let current: Option<String> = tx
            .query_row("SELECT active FROM local_state WHERE id=1", [], |r| {
                r.get(0)
            })
            .optional()?;
        let mut active = current.unwrap_or_default();
        if active.is_empty() {
            let old = dir.join("luna.db");
            if old.is_file() {
                let src =
                    Connection::open_with_flags(old, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
                let mut stmt =
                    src.prepare("SELECT payload,updated FROM profiles ORDER BY updated DESC")?;
                let mut rows = stmt.query([])?;
                while let Some(row) = rows.next()? {
                    let bytes: Vec<u8> = row.get(0)?;
                    let mut data: Data = serde_json::from_slice(&protect(&bytes, false)?)?;
                    data.import_history();
                    let raw = serde_json::to_vec(&data)?;
                    let cipher = protect(&raw, true)?;
                    ensure!(protect(&cipher, false)? == raw, "迁移校验失败，原库保留");
                    let key = id();
                    if active.is_empty() {
                        active = key.clone();
                    }
                    tx.execute(
                        "INSERT INTO profiles VALUES (?1,?2,?3)",
                        params![key, cipher, row.get::<_, i64>(1)?],
                    )?;
                }
            }
            if active.is_empty() {
                active = id();
                let bytes = protect(&serde_json::to_vec(&Data::default())?, true)?;
                tx.execute(
                    "INSERT INTO profiles VALUES (?1,?2,?3)",
                    params![active, bytes, now()],
                )?;
            }
        }
        let keys = tx
            .prepare("SELECT account FROM profiles ORDER BY rowid")?
            .query_map([], |r| r.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let key = selection.unwrap_or(&active).to_owned();
        ensure!(
            keys.contains(&key) && uuid::Uuid::parse_str(&key).is_ok(),
            "本地档案不可用"
        );
        let payload: Vec<u8> = tx.query_row(
            "SELECT payload FROM profiles WHERE account=?1",
            [&key],
            |r| r.get(0),
        )?;
        let mut data: Data = serde_json::from_slice(&protect(&payload, false)?)?;
        data.prepare();
        tx.execute("INSERT OR REPLACE INTO local_state VALUES(1,?1)", [&key])?;
        tx.commit()?;
        Ok((Self { db, key }, data, keys))
    }

    #[cfg(test)]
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
    fn separate_migration_is_repeatable_and_keeps_source() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("luna.db");
        for key in ["a", "b"] {
            let (vault, mut data) = Vault::open(&db, key.to_owned()).unwrap();
            let chat = data.active.clone();
            data.msg(&chat, "user", "archive", "", "");
            data.tasks.push(Task {
                title: "title".into(),
                project: key.into(),
                name: key.into(),
                root: "C:/work".into(),
                session: "original".into(),
                status: "running".into(),
                ..Default::default()
            });
            vault.save(&data).unwrap();
        }
        let original = std::fs::read(&db).unwrap();
        let (vault, mut data, keys) = Vault::local(dir.path(), None).unwrap();
        assert_eq!(keys.len(), 2);
        assert!(data.tasks[0].legacy && data.tasks[0].session.is_empty());
        assert_eq!(data.tasks[0].status, "unknown");
        assert!(data.tasks[0].checkpoint.contains("title"));
        assert_eq!(data.chats[0].through, 1);
        assert_eq!(data.chats[0].messages[0].text, "archive");
        assert!(crate::router::candidates(&data, &data.chats[0], "", "").is_empty());
        assert_eq!(data.projects.len(), 1);
        let other = keys.iter().find(|k| **k != vault.key).unwrap();
        data.assistant = "local".into();
        vault.save(&data).unwrap();
        let (_, next, _) = Vault::local(dir.path(), Some(other)).unwrap();
        assert_ne!(data.projects[0].id, next.projects[0].id);
        assert_eq!(
            Vault::local(dir.path(), Some(&vault.key))
                .unwrap()
                .1
                .assistant,
            "local"
        );
        assert_eq!(std::fs::read(db).unwrap(), original);
    }
    #[test]
    fn local_key_is_encrypted_and_removable() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join(KEY_FILE);
        assert!(store_key(root.path(), "a\nb").is_err());
        for sample in ["luna-demo-credential", "replacement-credential"] {
            store_key(root.path(), sample).unwrap();
            let cipher = std::fs::read(&path).unwrap();
            assert!(!cipher.windows(sample.len()).any(|x| x == sample.as_bytes()));
            assert_eq!(protect(&cipher, false).unwrap(), sample.as_bytes());
        }
        store_key(root.path(), "").unwrap();
        assert!(!path.exists());
    }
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
