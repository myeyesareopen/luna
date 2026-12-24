//! Consume full persisted turns newest first, retaining a bounded set of evidence
//! for the no-tool summarizer. Do not copy raw transcripts into the Luna database.
use super::evidence::{excerpt, signals, Evidence};
use crate::{codex::Client, store::s};
use serde_json::{json, Value as V};
use std::{collections::HashSet, path::Path};

#[derive(Default)]
struct History {
    ids: HashSet<String>,
    cursors: HashSet<String>,
    timeline: Vec<V>,
    first: Option<V>,
    commands: usize,
    failed: usize,
    changes: usize,
    tools: usize,
    evidence: Evidence,
}

impl History {
    fn page(&mut self, root: &Path, page: &V) -> Result<Option<String>, &'static str> {
        let turns = page["data"].as_array().ok_or("未返回会话轮次")?;
        for t in turns {
            let id = s(&t["id"]);
            if id.is_empty() || t["itemsView"] != "full" || !t["items"].is_array() {
                return Err("某轮未返回完整记录");
            }
            if self.ids.insert(id.to_owned()) {
                self.turn(root, t);
            }
        }
        match &page["nextCursor"] {
            V::Null => Ok(None),
            V::String(c)
                if !turns.is_empty() && !c.is_empty() && self.cursors.insert(c.clone()) =>
            {
                Ok(Some(c.clone()))
            }
            _ => Err("分页异常，历史可能不完整"),
        }
    }

    fn turn(&mut self, root: &Path, t: &V) {
        let latest = self.ids.len() == 1;
        let mut requests = vec![];
        let mut answers = vec![];
        let mut executions = vec![];
        let mut changes = vec![];
        let mut calls = vec![];
        let mut failed = 0;
        let mut commands = 0;
        let count = if latest { 7 } else { 1 };
        let mut last_failure = V::Null;
        let started = t["startedAt"].as_u64().unwrap_or_default();
        let ended = t["completedAt"].as_u64().unwrap_or_default();
        for x in t["items"].as_array().unwrap().iter().rev() {
            let ms = x["completedAtMs"]
                .as_u64()
                .or_else(|| x["startedAtMs"].as_u64())
                .unwrap_or_else(|| ended.max(started).saturating_mul(1000));
            let kind = s(&x["type"]);
            match kind {
                "userMessage" => {
                    for block in x["content"].as_array().into_iter().flatten().rev() {
                        let text = s(&block["text"]);
                        if block["type"] == "text"
                            && requests.len() < if latest { 3 } else { 1 }
                            && !text.starts_with("<environment_context>")
                            && !text.starts_with("# AGENTS.md")
                        {
                            let request = text
                                .split_once("## My request:")
                                .map_or(text, |(_, body)| body);
                            requests.push(excerpt(request, if latest { 500 } else { 160 }));
                        }
                    }
                }
                "agentMessage" | "plan" => {
                    let msg = s(&x["text"]);
                    self.evidence.references(root, root, msg, ms);
                    if answers.len() < if latest { 5 } else { 1 } {
                        answers.push(json!({"时间戳秒":ms/1000,"阶段":x["phase"],"内容":excerpt(msg,if latest {720} else {320})}));
                    }
                }
                "commandExecution" => {
                    self.commands += 1;
                    commands += 1;
                    let command = s(&x["command"]);
                    let output = s(&x["aggregatedOutput"]);
                    let cwd = Path::new(s(&x["cwd"]));
                    let base = if cwd.is_absolute() { cwd } else { root };
                    self.evidence.references(root, base, command, 0);
                    let failure =
                        x["status"] == "failed" || x["exitCode"].as_i64().is_some_and(|c| c != 0);
                    if failure {
                        failed += 1;
                        self.failed += 1;
                    }
                    if executions.len() < count || (failure && last_failure.is_null()) {
                        let signal = signals(output, if latest { 2 } else { 1 });
                        self.evidence.references(root, base, &signal, ms);
                        let detail = json!({"时间戳秒":ms/1000,"动作":operation(command),"状态":x["status"],"退出码":x["exitCode"],"结果摘录":signal});
                        if executions.len() < count {
                            executions.push(detail);
                        } else {
                            last_failure = detail;
                        }
                    }
                }
                "fileChange" => {
                    for change in x["changes"].as_array().into_iter().flatten() {
                        let name = s(&change["path"]);
                        self.changes += 1;
                        self.evidence.file(root, name);
                        if changes.len() < if latest { 10 } else { 3 } {
                            let base = Path::new(name)
                                .file_name()
                                .and_then(|f| f.to_str())
                                .unwrap_or_default();
                            changes.push(json!({"文件":excerpt(base,96),"操作":change["kind"]["type"],"状态":x["status"]}));
                        }
                    }
                }
                "mcpToolCall" | "dynamicToolCall" | "webSearch" | "collabAgentToolCall" => {
                    self.tools += 1;
                    if calls.len() < if latest { 4 } else { 1 } {
                        calls.push(json!({"工具":excerpt(x["tool"].as_str().unwrap_or(kind),60),"状态":x["status"],"错误":x["result"]["isError"]==true || !x["error"].is_null()}));
                    }
                }
                // Omit private reasoning, images, binary data and tool arguments.
                _ => (),
            }
        }
        let mut row = json!({"开始时间戳秒":started,"轮次状态":t["status"],
            "用户要求":requests, "会话答复":answers,"命令数":commands,"失败命令数":failed});
        if ended > 0 {
            row["结束时间戳秒"] = json!(ended);
        }
        if !t["error"].is_null() {
            row["轮次错误"] = json!(excerpt(s(&t["error"]["message"]), 200));
        }
        if !executions.is_empty() {
            row["最近命令"] = json!(executions);
        }
        if !last_failure.is_null() {
            row["曾失败需核对后续重试"] = last_failure;
        }
        if !changes.is_empty() {
            row["文件操作"] = json!(changes);
        }
        if !calls.is_empty() {
            row["其他工具"] = json!(calls);
        }
        if self.timeline.len() < 12 {
            self.timeline.push(row);
        } else {
            self.first = Some(row);
        }
    }

    fn finish(mut self, root: &Path, problem: Option<&str>) -> V {
        if let Some(first) = self.first {
            self.timeline.push(first);
        }
        let total = self.ids.len();
        let mut result = json!({"读取轮次":total,"完整读取":problem.is_none(),
            "全部已读操作统计":{"命令":self.commands,"失败命令":self.failed,"文件操作":self.changes,"其他工具":self.tools},
            "轮次摘录（新到旧）":self.timeline,"本机核验":self.evidence.inspect(root)});
        if total > self.timeline.len() {
            result["省略中间轮次摘录"] = json!(total - self.timeline.len());
        }
        if let Some(reason) = problem {
            result["读取限制"] = json!(reason);
        }
        result
    }
}

fn operation(cmd: &str) -> &'static str {
    let lower = cmd.to_ascii_lowercase();
    for (needle, label) in [
        ("test", "测试相关"),
        (" build", "构建相关"),
        ("git status", "工作区状态"),
        ("get-process", "进程查询"),
        ("get-content", "读取文件"),
        ("python", "Python 命令"),
        ("cargo", "Rust 工具"),
        ("npm", "npm 命令"),
    ] {
        if lower.contains(needle) {
            return label;
        }
    }
    "命令"
}

pub(super) async fn read(client: &mut Client, item: &V, stage: &mut impl FnMut(String)) -> V {
    let mut history = History::default();
    let mut cursor = None;
    let root = Path::new(s(&item["cwd"]));
    stage("正在只读核对完整会话和执行记录".into());
    let problem = loop {
        let Ok(page) = client.turns(s(&item["id"]), cursor.as_deref()).await else {
            break Some("读取会话正文失败，无法据此判断任务完成");
        };
        match history.page(root, &page) {
            Ok(Some(next)) => cursor = Some(next),
            Ok(None) => break None,
            Err(reason) => break Some(reason),
        }
    };
    stage(format!(
        "已读 {} 轮，正在核对项目文件、日志和进程",
        history.ids.len()
    ));
    let root = root.to_owned();
    tokio::task::spawn_blocking(move || history.finish(&root, problem))
        .await
        .unwrap_or_else(|_| json!({"读取限制":"本机核查异常，进度未确认"}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_all_pages_preserve_retries_and_omit_private_material() {
        let root = Path::new("C:/");
        let mut h = History::default();
        let latest = json!({"id":"new","itemsView":"full","status":"interrupted","items":[
            {"type":"userMessage","content":[{"type":"text","text":"run tests\npassword=DO_NOT_SHARE"}]},
            {"type":"reasoning","text":"DO_NOT_SHARE"},
            {"type":"commandExecution","command":"npm test","aggregatedOutput":"1 test failed","exitCode":1},
            {"type":"commandExecution","command":"npm test","aggregatedOutput":"2 tests passed\nBearer DO_NOT_SHARE","exitCode":0},
            {"type":"mcpToolCall","tool":"test","arguments":"DO_NOT_SHARE","status":"completed"}
        ]});
        let p = json!({"data":[latest],"nextCursor":"next"});
        assert_eq!(h.page(root, &p), Ok(Some("next".into())));
        let mut earlier = vec![latest];
        for i in 0..15 {
            earlier.push(
                json!({"id":i.to_string(),"itemsView":"full","status":"completed",
                "items":[{"type":"commandExecution","status":"completed","exitCode":0}]}),
            );
        }
        assert_eq!(
            h.page(root, &json!({"data":earlier,"nextCursor":null})),
            Ok(None)
        );
        let result = h.finish(root, None);
        assert_eq!(result["读取轮次"], 16);
        assert_eq!(result["全部已读操作统计"]["命令"], 17);
        assert_eq!(result["全部已读操作统计"]["失败命令"], 1);
        assert_eq!(result["轮次摘录（新到旧）"][0]["最近命令"][0]["退出码"], 0);
        assert!(result.to_string().contains("2 tests passed"));
        assert!(!result.to_string().contains("DO_NOT_SHARE"));
    }

    #[test]
    fn reject_partial_history_and_cursor_loops() {
        let root = Path::new("C:/");
        let mut h = History::default();
        assert!(h
            .page(
                root,
                &json!({"data":[{"id":"a","itemsView":"summary","items":[]}]})
            )
            .is_err());
        let page = json!({"data":[{"id":"a","itemsView":"full","items":[]}],"nextCursor":"loop"});
        assert!(h.page(root, &page).is_ok());
        let error = h.page(root, &page).unwrap_err();
        let result = h.finish(root, Some(error));
        assert_eq!(result["完整读取"], false);
        assert_eq!(result["读取轮次"], 1);
    }
}
