use super::{Event, Reply, Role};
use crate::store::{clip, id, s};
use anyhow::{bail, ensure, Result};
use serde_json::{json, Value as V};
use std::collections::HashMap;

pub(super) struct Approval {
    pub key: String,
    pub request: V,
    pub detail: String,
    accept: Option<V>,
    decline: V,
}

impl Approval {
    pub fn from_frame(frame: &V, role: Role, files: &HashMap<String, String>) -> Option<Self> {
        let p = &frame["params"];
        let reason = s(&p["reason"]);
        let (detail, accept, decline) = match s(&frame["method"]) {
            "item/commandExecution/requestApproval" => {
                let command = s(&p["command"]);
                let extra = &p["additionalPermissions"];
                let detail = format!(
                    "请求执行命令\n{command}\n工作目录  {}\n{reason}\n{}",
                    s(&p["cwd"]),
                    if extra.is_null() {
                        String::new()
                    } else {
                        extra.to_string()
                    }
                );
                let can_accept = p["availableDecisions"]
                    .as_array()
                    .is_none_or(|a| a.iter().any(|d| d == "accept"));
                (
                    detail,
                    (role == Role::Workspace && !command.is_empty() && can_accept)
                        .then(|| json!({"decision":"accept"})),
                    json!({"decision":"decline"}),
                )
            }
            "item/fileChange/requestApproval" => {
                let target = files
                    .get(s(&p["itemId"]))
                    .map(String::as_str)
                    .unwrap_or_default();
                let root = s(&p["grantRoot"]);
                (
                    format!("请求修改文件\n{target}\n{root}\n{reason}"),
                    (role == Role::Workspace && (!target.is_empty() || !root.is_empty()))
                        .then(|| json!({"decision":"accept"})),
                    json!({"decision":"decline"}),
                )
            }
            "item/permissions/requestApproval" => {
                // Luna only offers single-action approvals. Never silently grant a broader scope.
                (
                    "请求扩大权限范围".into(),
                    None,
                    json!({"permissions":{},"scope":"turn"}),
                )
            }
            "mcpServer/elicitation/request" => {
                let msg = s(&p["message"]);
                let schema = &p["requestedSchema"];
                let simple = p["mode"] == "form"
                    && schema["properties"]
                        .as_object()
                        .is_some_and(|o| o.is_empty())
                    && !msg.is_empty();
                let yes = (role == Role::Computer && p["serverName"] == "cua_repl" && simple)
                    .then(|| json!({"action":"accept","content":{}}));
                (
                    format!("请求操作电脑\n{msg}"),
                    yes,
                    json!({"action":"decline","content":null}),
                )
            }
            _ => return None,
        };
        Some(Self {
            key: id(),
            request: frame["id"].clone(),
            detail,
            accept,
            decline,
        })
    }
    pub fn allowed(&self) -> bool {
        self.accept.is_some()
    }
    pub fn show(&self, notify: &mut impl FnMut(Event)) {
        notify(Event::Approval(self.key.clone(), self.detail.clone()))
    }
    pub fn answer(self, yes: bool) -> V {
        let result = if yes {
            self.accept.unwrap_or(self.decline)
        } else {
            self.decline
        };
        json!({"id":self.request,"result":result})
    }
}

#[derive(Default)]
pub(super) struct Output {
    pub window_bound: bool,
    text: String,
    searched: bool,
    operated: bool,
    pub denied: bool,
    pub files: HashMap<String, String>,
}

impl Output {
    pub fn update(&mut self, method: &str, p: &V, notify: &mut impl FnMut(Event)) {
        let item = &p["item"];
        let kind = s(&item["type"]);
        match method {
            "thread/tokenUsage/updated" => {
                let u = &p["tokenUsage"];
                notify(Event::Usage(
                    u["last"]["totalTokens"].as_u64().unwrap_or_default(),
                    u["modelContextWindow"].as_u64().unwrap_or_default(),
                ));
            }
            "item/agentMessage/delta" => notify(Event::Delta(s(&p["delta"]).into())),
            "item/started" => {
                let stage = match kind {
                    "commandExecution" => "正在执行命令",
                    "fileChange" => {
                        let names = item["changes"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .map(|f| s(&f["path"]))
                            .collect::<Vec<_>>()
                            .join("\n");
                        self.files.insert(s(&item["id"]).into(), names);
                        "正在修改文件"
                    }
                    "mcpToolCall" => "正在调用工具",
                    "webSearch" => "正在搜索网页",
                    "contextCompaction" => "正在整理上下文",
                    "reasoning" => "正在分析",
                    "agentMessage" => "正在回复",
                    _ => return,
                };
                notify(Event::Stage(stage.into()))
            }
            "item/completed" => match kind {
                "agentMessage" if item["phase"] == "commentary" => {
                    notify(Event::Stage(clip(s(&item["text"]), 160)))
                }
                "agentMessage" => self.text = s(&item["text"]).to_owned(),
                "webSearch" if item["status"] != "failed" => self.searched = true,
                "mcpToolCall"
                    if item["server"] == "cua_repl"
                        && item["tool"] == "js"
                        && item["status"] == "completed"
                        && item["result"]["isError"] != true =>
                {
                    self.operated = true
                }
                "commandExecution" => {
                    if let Some(n) = item["exitCode"].as_i64() {
                        notify(Event::Stage(format!("命令结束 · 退出码 {n}")))
                    }
                }
                "fileChange" => notify(Event::Stage(format!(
                    "文件变更 · {} 项",
                    item["changes"].as_array().map(Vec::len).unwrap_or_default()
                ))),
                _ => {}
            },
            "error" if p["willRetry"] == true => notify(Event::Stage("Codex 正在重试连接".into())),
            _ => {}
        }
    }

    pub fn finish(mut self, turn: &V, role: Role) -> Result<Reply> {
        match s(&turn["status"]) {
            "interrupted" => {
                return Ok(Reply {
                    stopped: true,
                    ..Default::default()
                })
            }
            "completed" => {}
            _ => bail!(
                "Codex 未能完成本轮任务，{}",
                clip(s(&turn["error"]["message"]), 500)
            ),
        }
        if self.text.is_empty() || self.window_bound && role == Role::Computer && !self.operated {
            if let Some(items) = turn["items"].as_array() {
                for item in items {
                    self.update("item/completed", &json!({"item":item}), &mut |_| {});
                }
            }
        }
        let text = self.text.trim();
        ensure!(
            !self.denied,
            "操作未获授权，未确认完成。{}",
            clip(text, 1000)
        );
        ensure!(!text.is_empty(), "Codex 未返回最终答复，请核对任务记录");
        if role == Role::Search {
            ensure!(
                self.searched && (text.contains("https://") || text.contains("http://")),
                "未收到 Codex 实时搜索记录或结果来源，无法核实。"
            );
        }
        if role == Role::Computer {
            ensure!(
                !self.window_bound || self.operated,
                super::ComputerUnavailable::NoObservation
            );
            ensure!(
                self.operated || text.starts_with("【等你确认】"),
                "未收到成功的 Codex 电脑操作记录。{}",
                clip(text, 320)
            );
        }
        Ok(Reply {
            text: text.to_owned(),
            stopped: false,
        })
    }
}
