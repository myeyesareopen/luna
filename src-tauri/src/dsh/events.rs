use super::{Event, Reply, Role};
use crate::store::{clip, s};
use anyhow::{bail, ensure, Result};
use serde_json::Value as V;
use std::collections::HashMap;

#[derive(Default)]
struct Tool {
    title: String,
    status: String,
    kind: String,
    input: String,
}

#[derive(Default)]
pub(super) struct Output {
    text: String,
    tools: HashMap<String, Tool>,
    pub denied: bool,
    separated: bool,
    last_tool_failed: bool,
}

impl Output {
    // ACP permission requests often carry only the ID of an earlier tool_call.
    pub fn describe(&self, call: &V) -> Option<String> {
        let id = call["toolCallId"].as_str().filter(|x| !x.is_empty())?;
        let t = self.tools.get(id)?;
        if matches!(t.status.as_str(), "completed" | "failed")
            || t.title.is_empty()
            || t.input.is_empty()
        {
            return None;
        }
        Some(format!("{}\n{}", t.title, t.input))
    }

    pub fn update(&mut self, u: &V, notify: &mut impl FnMut(Event)) {
        match s(&u["sessionUpdate"]) {
            "agent_message_chunk" if u["content"]["type"] == "text" => {
                let mut chunk = s(&u["content"]["text"]).to_owned();
                if self.separated && !self.text.is_empty() {
                    chunk.insert(0, '\n');
                }
                self.separated = false;
                self.text.push_str(&chunk);
                notify(Event::Delta(chunk))
            }
            "usage_update" => notify(Event::Usage(
                u["used"].as_u64().unwrap_or(0),
                u["size"].as_u64().unwrap_or(0),
            )),
            "tool_call" | "tool_call_update" => {
                self.separated = true;
                let t = self
                    .tools
                    .entry(s(&u["toolCallId"]).to_owned())
                    .or_default();
                if let Some(title) = u["title"].as_str() {
                    t.title = title.to_lowercase();
                }
                if let Some(kind) = u["kind"].as_str() {
                    t.kind = kind.to_string();
                }
                if let Some(status) = u["status"].as_str() {
                    t.status = status.to_string();
                }
                if let Some(fields) = u["rawInput"].as_object() {
                    t.input = fields
                        .iter()
                        .map(|(key, value)| {
                            let value = if let Some(s) = value.as_str() {
                                s.to_owned()
                            } else {
                                value.to_string()
                            };
                            let shown = if key == "content" {
                                clip(&value, 450)
                            } else {
                                value
                            };
                            format!("{key} · {shown}")
                        })
                        .collect::<Vec<_>>()
                        .join("\n");
                }
                if matches!(t.status.as_str(), "failed" | "completed") {
                    self.last_tool_failed = t.status == "failed";
                    t.input.clear();
                }
                let label = match t.status.as_str() {
                    "failed" => "工具执行失败",
                    "completed" => "工具已返回",
                    _ if t.kind == "search" || t.title.contains("web_search") => "正在搜索网页",
                    _ if t.kind == "edit" || t.title.contains("write") => "正在修改文件",
                    _ if t.kind == "execute" || t.title.contains("pwsh") => "正在执行命令",
                    _ => "正在调用工具",
                };
                notify(Event::Stage(label.into()));
            }
            // Thought and provider metadata never enter the transcript or TTS.
            _ => {}
        }
    }

    pub fn finish(self, reason: &str, role: Role) -> Result<Reply> {
        if reason == "cancelled" {
            return Ok(Reply {
                stopped: true,
                ..Default::default()
            });
        }
        ensure!(
            reason == "end_turn",
            "DSH 本轮未正常结束（{reason}），请核对记录"
        );
        let text = self.text.trim().to_owned();
        let completed = self.tools.values().any(|t| t.status == "completed");
        let blocked = self.denied || self.last_tool_failed;
        if role == Role::Search && !completed {
            bail!("没有成功的联网工具记录。请核对 DSH 搜索凭据 DEEPSEEK_API_KEY 或提供可直接读取的公开网址。")
        }
        if role == Role::Search && !text.contains("https://") && !text.contains("http://") {
            bail!("未收到可核对的网页来源，请重试。")
        }
        if role == Role::Computer && !completed && !text.starts_with("【等你确认】") {
            bail!("没有收到电脑操作工具的成功记录，请检查 DSH Computer Use。")
        }
        if blocked {
            bail!("操作受阻，未确认完成。{}", clip(&text, 1000))
        }
        ensure!(!text.is_empty(), "DSH 未返回可显示的答复");
        Ok(Reply {
            text,
            stopped: false,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn approval_details_come_from_the_matching_active_call() {
        let mut out = Output::default();
        let call = json!({"toolCallId":"a"});
        assert!(out.describe(&call).is_none());
        out.update(&json!({"sessionUpdate":"tool_call","toolCallId":"a","title":"write","rawInput":{"file_path":"F:/test.txt"},"status":"in_progress"}),&mut |_|{});
        assert!(out.describe(&call).unwrap().contains("F:/test.txt"));
        assert!(out.describe(&json!({"toolCallId":"b"})).is_none());
        out.update(
            &json!({"sessionUpdate":"tool_call_update","toolCallId":"a","status":"completed"}),
            &mut |_| {},
        );
        assert!(out.describe(&call).is_none());
    }
    #[test]
    fn end_turn_is_not_proof_of_success() {
        let mut out = Output::default();
        for update in [
            json!({"sessionUpdate":"agent_thought_chunk","content":{"type":"text","text":"hidden"}}),
            json!({"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"OK"}}),
            json!({"sessionUpdate":"tool_call","toolCallId":"earlier","status":"completed"}),
            json!({"sessionUpdate":"tool_call","toolCallId":"a","status":"failed"}),
        ] {
            out.update(&update, &mut |_| {});
        }
        assert_eq!(out.text, "OK");
        assert!(out.finish("end_turn", Role::Workspace).is_err());
        assert!(
            Output::default()
                .finish("cancelled", Role::ReadOnly)
                .unwrap()
                .stopped
        );
        assert!(Output::default().finish("end_turn", Role::Search).is_err());
    }
}
