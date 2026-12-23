//! DSH ACP v1. One connection owns one in-flight prompt. Continue by resuming
//! its persistent root in the same profile, never by replaying the old prompt.
mod events;
mod launcher;
mod transport;
use crate::store::{id, s, Task, MODEL, ROUTE_EFFORT, WORK_EFFORT};
use anyhow::{ensure, Context, Result};
pub use launcher::{clean_transient, physical};
use serde_json::{json, Value as V};
use std::{collections::VecDeque, path::Path, time::Duration};
use tokio::{
    sync::mpsc::UnboundedReceiver as Rx,
    time::{timeout, Instant},
};
use transport::Transport;

#[derive(Debug)]
pub struct Uncertain;
impl std::fmt::Display for Uncertain {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("任务是否已执行尚不确定，请先核对记录")
    }
}

pub enum Control {
    Stop,
    Approve(String, bool),
}
pub enum Event {
    Stage(String),
    Delta(String),
    Approval(String, String),
    Resolved,
    Usage(u64, u64),
}
#[derive(Default)]
pub struct Reply {
    pub text: String,
    pub stopped: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Router,
    Workspace,
    ReadOnly,
    Lookup,
    Search,
    Computer,
}
impl Role {
    pub fn for_task(t: &Task) -> Self {
        if t.lookup.is_some() {
            Self::Lookup
        } else if t.restricted() {
            Self::ReadOnly
        } else if t.computer {
            Self::Computer
        } else {
            Self::Workspace
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Router => "router",
            Self::Workspace => "workspace",
            Self::ReadOnly => "read-only",
            Self::Lookup => "lookup",
            Self::Search => "search",
            Self::Computer => "computer",
        }
    }
    fn mode(self) -> &'static str {
        if matches!(self, Self::Workspace | Self::Computer) {
            "workspace-write"
        } else {
            "read-only"
        }
    }
    fn effort(self) -> &'static str {
        if self == Self::Router {
            ROUTE_EFFORT
        } else {
            WORK_EFFORT
        }
    }
}

pub struct Client {
    wire: Transport,
    role: Role,
    session: String,
}

fn option<'a>(v: &'a V, name: &str) -> Result<&'a V> {
    v["configOptions"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|x| x["id"] == name)
        .with_context(|| format!("DSH 未提供 {name}，请检查 CLI 版本"))
}
fn check_model(v: &V) -> Result<()> {
    let model = s(&option(v, "model")?["currentValue"]);
    ensure!(
        serde_json::from_str::<V>(model).ok() == Some(json!(["codimixa", MODEL])),
        "DSH 模型与 Codimixa / {MODEL} 不匹配，未派工"
    );
    Ok(())
}

struct Approval {
    key: String,
    frame: V,
    detail: String,
}
impl Approval {
    fn show(&self, notify: &mut impl FnMut(Event)) {
        notify(Event::Approval(self.key.clone(), self.detail.clone()))
    }
    fn answer(&self, yes: bool) -> V {
        let kind = if yes { "allow_once" } else { "reject_once" };
        let choice = self.frame["params"]["options"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|o| o["kind"] == kind && o["optionId"].is_string());
        let outcome = match choice {
            Some(o) => json!({"outcome":"selected","optionId":o["optionId"]}),
            None => json!({"outcome":"cancelled"}),
        };
        json!({"id":self.frame["id"],"result":{"outcome":outcome}})
    }
}

impl Client {
    pub async fn connect(role: Role, profile: Option<&str>) -> Result<Self> {
        let dir = profile.map(|p| launcher::folder(p, role)).transpose()?;
        Self::start(role, dir.as_deref()).await
    }
    async fn start(role: Role, dir: Option<&Path>) -> Result<Self> {
        let mut wire = Transport::spawn(role, dir)?;
        let r = wire
            .call(
                "initialize",
                json!({"protocolVersion":1,"clientCapabilities":{},
            "clientInfo":{"name":"luna_desktop","version":env!("CARGO_PKG_VERSION")}}),
            )
            .await?;
        let caps = &r["agentCapabilities"]["sessionCapabilities"];
        ensure!(
            r["protocolVersion"] == 1
                && r["agentInfo"]["name"] == "deepseek-harness-acp"
                && ["list", "resume", "close"]
                    .iter()
                    .all(|k| caps[k].is_object()),
            "当前 DSH CLI 不支持所需的 ACP v1 会话能力"
        );
        Ok(Self {
            wire,
            role,
            session: String::new(),
        })
    }
    pub async fn warm() -> Result<Self> {
        let mut client = Self::connect(Role::Router, None).await?;
        client.open("", "").await?;
        Ok(client)
    }
    pub async fn open(&mut self, root: &str, session: &str) -> Result<String> {
        ensure!(self.session.is_empty(), "会话已打开");
        let cwd = if root.is_empty() {
            self.wire
                .launch
                .scratch
                .path()
                .join("empty")
                .to_string_lossy()
                .to_string()
        } else {
            physical(root)?
        };
        let mcp = if self.role == Role::Computer {
            let sandbox = self.wire.launch.scratch.path().join("computer");
            json!([{"name":"computer","command":self.wire.launch.cli.program,"args":self.wire.launch.cli.args("cua-mcp"),
                "env":[{"name":"DSH_HOME","value":sandbox},{"name":"DSH_CUA_WORKSPACE","value":cwd}]}])
        } else {
            json!([])
        };
        let opts = json!({"cwd":cwd,"mcpServers":mcp});
        let config = if session.is_empty() {
            let v = self.wire.call("session/new", opts).await?;
            self.session = s(&v["sessionId"]).into();
            ensure!(!self.session.is_empty(), "DSH 未返回会话标识");
            v
        } else {
            let mut opts = opts;
            opts["sessionId"] = json!(session);
            let v = self
                .wire
                .call("session/resume", opts)
                .await
                .context("无法恢复原 DSH 会话，未重发任务")?;
            self.session = session.into();
            v
        };
        check_model(&config)?;
        let level = self.role.effort();
        let effort = option(&config, "reasoning_effort")?;
        ensure!(
            effort["options"]
                .as_array()
                .is_some_and(|o| o.iter().any(|x| x["value"] == level)),
            "DSH 未提供指定档位 {level}"
        );
        let verified = self
            .wire
            .call(
                "session/set_config_option",
                json!({"sessionId":self.session,"configId":"reasoning_effort","value":level}),
            )
            .await?;
        check_model(&verified)?;
        ensure!(
            option(&verified, "reasoning_effort")?["currentValue"] == level,
            "DSH 未应用指定档位 {level}"
        );
        Ok(self.session.clone())
    }
    pub async fn list(&mut self, root: &str) -> Result<Vec<V>> {
        let mut params = json!({"cwd":physical(root)?});
        let mut items = Vec::new();
        for _ in 0..20 {
            let page = self.wire.call("session/list", params.clone()).await?;
            items.extend_from_slice(page["sessions"].as_array().context("无法读取 DSH 记录")?);
            let Some(cursor) = page["nextCursor"].as_str() else {
                break;
            };
            params["cursor"] = json!(cursor);
        }
        Ok(items)
    }
    pub async fn close(mut self) {
        if !self.session.is_empty() {
            let _ = timeout(
                Duration::from_secs(8),
                self.wire
                    .call("session/close", json!({"sessionId":self.session})),
            )
            .await;
        }
        self.wire.shutdown().await
    }
    pub async fn prompt(
        &mut self,
        text: &str,
        rx: &mut Rx<Control>,
        mut notify: impl FnMut(Event),
    ) -> Result<Reply> {
        ensure!(!self.session.is_empty(), "DSH 会话尚未准备好");
        if matches!(rx.try_recv(), Ok(Control::Stop)) {
            return Ok(Reply {
                stopped: true,
                ..Default::default()
            });
        }
        let request = self
            .wire
            .request(
                "session/prompt",
                json!({"sessionId":self.session,"prompt":[{"type":"text","text":text}]}),
            )
            .await
            .context(Uncertain)?;
        let mut output = events::Output::default();
        let mut pending = VecDeque::<Approval>::new();
        let mut cancelling = false;
        let mut deadline = Instant::now() + Duration::from_secs(900);
        loop {
            let f = tokio::select! {
                c=rx.recv(),if !cancelling=> {
                    match c {
                        Some(Control::Approve(key,yes))=>{
                            if pending.front().is_some_and(|a|a.key==key){
                                let a=pending.pop_front().unwrap();
                                output.denied|=!yes;
                                self.wire.send(a.answer(yes)).await.context(Uncertain)?;
                                notify(Event::Resolved);
                                if let Some(next)=pending.front(){next.show(&mut notify)}
                                deadline=Instant::now()+Duration::from_secs(900);
                            }
                        }
                        Some(Control::Stop)|None=>{
                            cancelling=true;
                            deadline=Instant::now()+Duration::from_secs(20);
                            self.wire.send(json!({"method":"session/cancel","params":{"sessionId":self.session}})).await.context(Uncertain)?;
                            for a in pending.drain(..){self.wire.reject(&a.frame).await?;}
                        }
                    }
                    continue;
                }
                r=self.wire.read()=>r.context(Uncertain)?,
                _=tokio::time::sleep_until(deadline),if pending.is_empty()=>return Err(anyhow::anyhow!("DSH 响应超时")).context(Uncertain),
            };
            if f["method"].is_null() && f["id"] == request {
                let r = transport::response(f).context(Uncertain)?;
                return output.finish(s(&r["stopReason"]), self.role);
            }
            if !cancelling {
                deadline = Instant::now() + Duration::from_secs(900);
            }
            if f["params"]["sessionId"] != self.session {
                if !f["id"].is_null() && !f["method"].is_null() {
                    self.wire.reject(&f).await?
                }
                continue;
            }
            match s(&f["method"]) {
                "session/update" => output.update(&f["params"]["update"], &mut notify),
                "session/request_permission" if !f["id"].is_null() => {
                    let detail = output
                        .describe(&f["params"]["toolCall"])
                        .unwrap_or_default();
                    let a = Approval {
                        detail,
                        key: id(),
                        frame: f,
                    };
                    if cancelling || self.role.mode() == "read-only" || a.detail.is_empty() {
                        output.denied = true;
                        self.wire.send(a.answer(false)).await.context(Uncertain)?;
                        notify(Event::Stage("已拒绝越权操作".into()));
                    } else {
                        if pending.is_empty() {
                            a.show(&mut notify);
                        }
                        pending.push_back(a);
                    }
                }
                _ if !f["id"].is_null() && !f["method"].is_null() => self.wire.reject(&f).await?,
                _ => {}
            }
        }
    }
}

pub async fn transient(
    client: Option<Client>,
    role: Role,
    text: &str,
    rx: &mut Rx<Control>,
    notify: impl FnMut(Event),
) -> Result<Reply> {
    let mut c = match client {
        Some(client) => client,
        None => {
            let mut c = Client::connect(role, None).await?;
            c.open("", "").await?;
            c
        }
    };
    let r = c.prompt(text, rx, notify).await;
    c.close().await;
    let reply = r?;
    ensure!(!reply.stopped, "已停止");
    Ok(reply)
}

#[cfg(test)]
mod tests;
