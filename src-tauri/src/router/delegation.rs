use super::*;
use crate::activity::Lookup;

fn any(s: &str, words: &[&str]) -> bool {
    words.iter().any(|w| s.contains(w))
}

pub fn candidates<'a>(d: &'a Data, c: &Chat, lock: &str, text: &str) -> Vec<&'a Task> {
    if c.private {
        return vec![];
    }
    let mut list: Vec<_> = d
        .tasks
        .iter()
        .filter(|t| {
            !t.private
                && !t.legacy
                && (lock.is_empty() || t.project == lock)
                && (t.chat == c.id || !t.name.is_empty())
        })
        .collect();
    let lower = text.to_lowercase();
    // Prefer the active chat and exact mentions over unrelated recent jobs.
    list.sort_by_key(|t| {
        let named = [t.title.as_str(), t.name.as_str(), t.agent.as_str()]
            .iter()
            .any(|v| !v.is_empty() && lower.contains(&v.to_lowercase()));
        (t.id != c.current_task, !named, t.chat != c.id)
    });
    list.truncate(20);
    list
}

pub fn window_requested(text: &str, decision: &V) -> bool {
    let w = text
        .to_lowercase()
        .replace(' ', "")
        .replace("一个", "")
        .replace('个', "");
    if decision["newWindow"] != true
        && any(
            &w,
            &[
                "如何",
                "怎么",
                "按钮",
                "窗口逻辑",
                "新窗口功能",
                "弹出新窗口",
                "禁止",
                "避免",
                "支持新建",
            ],
        )
    {
        return false;
    }
    if any(
        &w,
        &[
            "不要新",
            "不要重新开",
            "不用重新开",
            "别重新开",
            "不用新",
            "别新",
            "不新开",
            "不另开",
            "无需新",
            "不要另开",
            "不要开新",
            "别开新",
            "不用开新",
            "不要单独开",
            "不想新",
            "不创建新",
            "不要创建新",
            "不需要新",
            "不必新",
        ],
    ) {
        return false;
    }
    if !w.contains("codex")
        && any(
            &w,
            &[
                "浏览器",
                "记事本",
                "chrome",
                "edge",
                "终端",
                "网页",
                "文件夹",
                "资源管理器",
                "应用窗口",
                "软件窗口",
                "弹窗",
                "窗口函数",
            ],
        )
    {
        return false;
    }
    let w = w.replace("codex", "");
    ["窗口", "对话", "聊天", "会话", "thread", "window"]
        .iter()
        .any(|noun| {
            [
                "新开",
                "另开",
                "新建",
                "开新",
                "创建新",
                "打开新",
                "在新",
                "用新",
                "单独开",
                "另起",
            ]
            .iter()
            .any(|verb| w.contains(&format!("{verb}{noun}")))
                || decision["newWindow"] == true
                    && w.contains(noun)
                    && any(&w, &["新", "另", "独立", "new", "separate"])
        })
}

pub fn agent_name(d: &V, title: &str, k: &str) -> String {
    let suggested = s(&d["agentName"]);
    let slug = if !suggested.is_empty()
        && suggested.starts_with(|c: char| c.is_ascii_lowercase())
        && suggested
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
        && !matches!(
            suggested,
            "agent" | "task" | "worker" | "assistant" | "default" | "root"
        ) {
        suggested
    } else if d["action"] == "lookup" {
        "project_progress"
    } else if d["action"] == "computer" {
        "desktop_operation"
    } else if title.contains("翻译") {
        "translate_text"
    } else if title.contains("修复") {
        "fix_code"
    } else if title.contains("报销") {
        "expense_report"
    } else if title.contains("项目") {
        "project_work"
    } else {
        "luna_request"
    };
    format!(
        "{}_{}",
        clip(slug, 32).trim_end_matches(['…', '_']),
        &k[..8]
    )
}

fn same_lookup(a: &Lookup, b: &Lookup) -> bool {
    a.codex == b.codex
        && a.list_projects == b.list_projects
        && (a.terms == b.terms
            || b.use_previous
                && b.terms.len() == 1
                && a.terms.iter().any(|old| {
                    let new = &b.terms[0];
                    old.is_ascii()
                        && old.len() >= 4
                        && (old == new
                            || new
                                .strip_prefix(old)
                                .is_some_and(|rest| rest.starts_with(['-', '_', '.'])))
                }))
}

// A switch with no further request is a selection, never an instruction to
// run the previous prompt again. Match only unique, user-visible names.
pub fn switch_request<'a>(d: &'a Data, c: &Chat, text: &str) -> Option<Result<&'a Task>> {
    let text = text
        .trim_end_matches(['。', '！', '!'])
        .trim_start_matches("请")
        .trim_start_matches("帮我");
    let name = ["切换到", "切回", "切到", "回到"]
        .iter()
        .find_map(|s| text.strip_prefix(s))?
        .trim();
    if c.private || name.contains(['，', ',', '。', '\n']) {
        return None;
    }
    let key = name
        .trim_start_matches("任务")
        .trim_end_matches("任务")
        .trim_matches([' ', '「', '」', '“', '”', '：', ':']);
    let previous = matches!(name, "上一个任务" | "上个任务" | "之前的任务");
    let mut matched = d.tasks.iter().filter(|t| {
        !t.private
            && !t.legacy
            && t.chat == c.id
            && if previous {
                t.id == c.previous_task
            } else {
                !key.is_empty()
                    && [&t.title, &t.agent, &t.name, &t.id]
                        .iter()
                        .any(|v| v.eq_ignore_ascii_case(key) || v.eq_ignore_ascii_case(name))
            }
    });
    match (matched.next(), matched.next()) {
        (Some(t), None) => Some(Ok(t)),
        (None, _) if !name.contains("任务") => None,
        _ => Some(Err(anyhow::anyhow!(
            "没有唯一匹配的任务，请在任务详情中选择“设为当前任务”。"
        ))),
    }
}

pub fn separate_work(text: &str) -> bool {
    any(
        text,
        &[
            "另起任务",
            "新开任务",
            "新建任务",
            "新任务",
            "另一个任务",
            "换个任务",
            "新子代理",
            "换个子代理",
            "不要继续",
            "重新开始",
            "另一个窗口",
            "换个窗口",
            "新需求",
        ],
    ) && !any(
        text,
        &["不要新", "不用新", "别新", "不要另", "不用另", "别另"],
    )
}

// Resolve before progress lookups or recency heuristics. Neither the order
// of the task list nor an unrelated background reply is a selection.
pub fn keep_current(d: &Data, c: &Chat, request: &V, decision: &mut V) -> bool {
    let Some(t) = d.selected_task(c) else {
        return false;
    };
    let action = s(&decision["action"]);
    let text = s(&request["text"]);
    let lock = s(&request["project"]);
    let root = s(&request["root"]);
    if !s(&request["mode"]).is_empty()
        || separate_work(text)
        || window_requested(text, decision)
        || !lock.is_empty() && (lock != t.project || !root.is_empty() && root != t.root)
        || !s(&decision["project"]).is_empty() && decision["project"] != t.project
        || decision["relation"] == "new"
        || decision["relation"] == "switch"
        || !matches!(action, "task" | "computer" | "continue" | "lookup")
        || action == "lookup" && (t.lookup.is_some() || decision["relation"] != "followup")
        || (action == "computer" || decision["computerTask"] == true) && !t.computer
        || t.lookup.is_some() && decision["write"] == true
        || decision["foreground"] == true && t.bound.is_none()
    {
        return false;
    }
    decision["action"] = json!("continue");
    decision["task"] = json!(t.id);
    decision["foreground"] = json!(false);
    decision["reply"] = json!("我接着处理。");
    // The existing worker already has its own context. Don't attach a late
    // reply from another task unless the user specifically referenced it.
    if !handoff::uses_last_answer(c, decision, text)
        || c.messages
            .last()
            .is_some_and(|m| !m.task.is_empty() && m.task != t.id)
    {
        decision["sourceIds"] = json!([]);
    }
    true
}

/// Resolve only data provided in the current routing snapshot. Distinct work,
/// project switches and a request for a separate window all outrank recency.
pub fn route_followup(
    d: &Data,
    c: &Chat,
    ctx: &V,
    request: &V,
    decision: &mut V,
    lookup: Option<&Lookup>,
    window: bool,
) {
    let text = s(&request["text"]);
    let action = s(&decision["action"]).to_owned();
    if c.private || action == "new_project" || !matches!(s(&request["mode"]), "" | "window") {
        return;
    }
    let fresh = window || separate_work(text) || decision["relation"] == "new";
    if fresh {
        if action == "continue"
            || window && !matches!(action.as_str(), "lookup" | "computer" | "task")
        {
            decision["action"] = json!(if decision["computerTask"] == true {
                "computer"
            } else {
                "task"
            });
            decision["task"] = json!("");
        }
        return;
    }
    if !matches!(
        action.as_str(),
        "continue" | "task" | "computer" | "lookup" | "chat"
    ) {
        return;
    }
    // Search/chart replies have no task thread. "刚才的分析" must not
    // accidentally resume an older job just because it has a task id.
    if lookup.is_none()
        && matches!(action.as_str(), "task" | "computer" | "continue")
        && c.messages
            .last()
            .is_some_and(|m| m.task.is_empty() && matches!(m.tag.as_str(), "已联网" | "图表"))
        && handoff::uses_last_answer(c, decision, text)
        && (action != "continue" || s(&decision["task"]).is_empty())
    {
        if action == "continue" {
            decision["action"] = json!(if decision["computerTask"] == true {
                "computer"
            } else {
                "task"
            });
        }
        decision["task"] = json!("");
        return;
    }
    let lock = s(&request["project"]);
    let root = s(&request["root"]);
    let named = s(&decision["project"]);
    let lower = text.to_lowercase();
    let mentioned = ctx["projects"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|p| {
            [s(&p["name"]), s(&p["alias"])]
                .iter()
                .any(|name| !name.is_empty() && lower.contains(&name.to_lowercase()))
        })
        .map(|p| s(&p["id"]))
        .collect::<Vec<_>>();
    let allowed = |t: &&Task| {
        !t.private
            && t.status != "unknown"
            && (t.busy() || !t.session.is_empty())
            && (lock.is_empty() || lock == t.project && (root.is_empty() || root == t.root))
            && (!lock.is_empty()
                || lookup.is_some()
                || ((named.is_empty() || named == t.project)
                    && (mentioned.is_empty() || mentioned.contains(&t.project.as_str()))))
            && ctx["tasks"]
                .as_array()
                .is_some_and(|ts| ts.iter().any(|x| x["id"] == t.id))
    };
    let choices: Vec<_> = d.tasks.iter().filter(allowed).collect();
    let last = c
        .messages
        .iter()
        .skip(c.through)
        .rev()
        .find(|m| !m.task.is_empty())
        .and_then(|m| {
            choices
                .iter()
                .copied()
                .find(|t| t.id == m.task && t.chat == c.id)
        });
    let target = if let Some(q) = lookup {
        choices.iter().copied().find(|t| {
            !t.busy() && t.chat == c.id && t.lookup.as_ref().is_some_and(|old| same_lookup(old, q))
        })
    } else {
        let explicit = any(
            text,
            &[
                "继续刚才",
                "继续上次",
                "继续之前",
                "接着刚才",
                "接着上次",
                "接着做",
                "在此基础上",
                "刚才那个",
                "刚才的",
                "按刚才",
                "上一版",
                "上一个任务",
                "之前那份",
                "还是那个",
                "在原来",
                "再加一",
                "再把",
                "再改",
                "再短一",
                "再简短",
                "再详细",
                "接着修改",
            ],
        ) || matches!(
            text.trim_matches(['。', '！', ' ']),
            "继续" | "接着" | "继续做" | "接着来"
        );
        let selected = choices.iter().copied().find(|t| t.id == decision["task"]);
        let previous = last.filter(|t| explicit || action == "continue" && t.status == "question");
        let found = if action == "continue" || action == "computer" || action == "task" {
            selected.or(previous)
        } else if explicit
            && any(
                text,
                &["继续", "接着", "再把", "再改", "再短", "再简短", "再详细"],
            )
        {
            previous
        } else {
            None
        };
        found.filter(|t| {
            let related = t.chat == c.id
                || action == "continue"
                    && (any(text, &["上次", "之前", "原来的", "上个任务"])
                        || [&t.title, &t.name, &t.agent]
                            .iter()
                            .any(|v| !v.is_empty() && text.contains(v.as_str()))
                        || d.aliases.get(&t.project).is_some_and(|a| text.contains(a)));
            let compatible = match action.as_str() {
                "computer" => t.computer,
                "task" => !t.computer,
                "continue" if decision["computerTask"] == true => t.computer,
                _ => true,
            };
            let read_only_followup = action == "continue" && decision["write"] != true;
            related && compatible && (t.lookup.is_none() || read_only_followup)
        })
    };
    if let Some(t) = target {
        decision["action"] = json!("continue");
        decision["task"] = json!(t.id);
        decision["reply"] = json!(if lookup.is_some() {
            "我再核对一下。"
        } else {
            "我接着处理。"
        });
    } else if action == "continue" {
        // Never allow an invalid target to fall through to execution.
        decision["task"] = json!("");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn example() -> Data {
        let mut d = Data::default();
        d.new_chat(false);
        let chat = d.active.clone();
        d.tasks.push(Task {
            id: "aaa".into(),
            chat: chat.clone(),
            name: "账本".into(),
            title: "修复价格".into(),
            agent: "fix_price".into(),
            project: "a".into(),
            model: "gpt-test".into(),
            session: "worker".into(),
            status: "done".into(),
            ..Default::default()
        });
        d.msg(&chat, "assistant", "价格已修复。", "aaa", "");
        d
    }

    fn resolve(d: &Data, req: V, mut answer: V) -> V {
        let c = &d.chats[0];
        let msg = s(&req["text"]);
        let ctx = context(d, c, &[], s(&req["project"]), msg);
        let window = window_requested(msg, &answer);
        route_followup(d, c, &ctx, &req, &mut answer, None, window);
        answer
    }

    #[test]
    fn late_replies_and_wrong_router_ids_do_not_steal_the_selection() {
        let mut d = example();
        let id = d.active.clone();
        d.tasks.insert(
            0,
            Task {
                id: "bbb".into(),
                chat: id.clone(),
                title: "写周报".into(),
                name: "运营".into(),
                session: "other".into(),
                status: "done".into(),
                ..Default::default()
            },
        );
        d.select_task(&id, "bbb");
        d.select_task(&id, "aaa");
        d.report(&id, "周报完成", "bbb", "运营");
        let c = &d.chats[0];
        let ctx = context(&d, c, &[], "", "继续");
        assert_eq!(ctx["currentTaskId"], "aaa");
        assert_eq!(ctx["tasks"][0]["id"], "aaa");
        assert_eq!(local_decision(&ctx).unwrap()["task"], "aaa");
        for action in ["task", "continue"] {
            let mut answer = json!({"action":action,"task":"bbb","sourceIds":[2]});
            assert!(keep_current(
                &d,
                c,
                &json!({"text":"主要是价格那一列"}),
                &mut answer
            ));
            assert_eq!(answer["task"], "aaa");
            assert_eq!(answer["sourceIds"], json!([]));
        }
        assert_eq!(
            switch_request(&d, c, "切回上一个任务").unwrap().unwrap().id,
            "bbb"
        );
        assert_eq!(
            switch_request(&d, c, "切换到写周报任务")
                .unwrap()
                .unwrap()
                .id,
            "bbb"
        );
        assert!(switch_request(&d, c, "切换到未知任务").unwrap().is_err());
        assert!(switch_request(&d, c, "切换到网页").is_none());
        assert!(!keep_current(
            &d,
            c,
            &json!({"text":"帮我写一封邮件"}),
            &mut json!({"action":"task","relation":"new"})
        ));
        assert!(!keep_current(
            &d,
            c,
            &json!({"text":"新任务，做一份周报"}),
            &mut json!({"action":"continue"})
        ));
        assert!(!keep_current(
            &d,
            c,
            &json!({"text":"继续","project":"x"}),
            &mut json!({"action":"continue"})
        ));
        assert!(!keep_current(
            &d,
            c,
            &json!({"text":"切换到运营并更新周报"}),
            &mut json!({"action":"continue","relation":"switch","task":"bbb"})
        ));
    }

    #[tokio::test]
    #[ignore = "routes synthetic tasks via the local Codex account, does not execute them"]
    async fn live_pinned_task_routing() {
        let mut d = example();
        let id = d.active.clone();
        d.tasks.push(Task {
            id: "bbb".into(),
            chat: id.clone(),
            title: "写周报".into(),
            name: "运营".into(),
            session: "other".into(),
            status: "done".into(),
            ..Default::default()
        });
        d.select_task(&id, "aaa");
        d.msg(&id, "user", "帮我修复账本价格显示问题", "", "");
        d.report(&id, "价格已修复。", "aaa", "账本");
        d.report(&id, "周报已完成。", "bbb", "运营");
        let c = &d.chats[0];
        let (_tx, mut rx) = mpsc::unbounded_channel();
        for (text, follow) in [
            ("小数点后保留两位就行", true),
            ("这个还漏了负数", true),
            ("帮我写一篇关于春天的短文", false),
        ] {
            let ctx = context(&d, c, &[], "", text);
            let mut choice = decide(None, &ctx, &mut rx).await.unwrap();
            assert_eq!(
                keep_current(&d, c, &json!({"text":text}), &mut choice),
                follow,
                "{text} {choice}"
            );
            if follow {
                assert_eq!(choice["task"], "aaa");
            }
        }
    }

    #[test]
    fn related_work_recovers_the_target_even_if_the_model_omits_it() {
        let d = example();
        for action in ["task", "continue"] {
            let r = resolve(
                &d,
                json!({"text":"继续刚才的修复，给这个函数加上校验"}),
                json!({"action":action,"task":""}),
            );
            assert_eq!(r["action"], "continue");
            assert_eq!(r["task"], "aaa");
        }
        let r = resolve(
            &d,
            json!({"text":"帮我写一封邮件"}),
            json!({"action":"task","task":""}),
        );
        assert_eq!(r["action"], "task");
    }

    #[test]
    fn recent_search_does_not_resume_a_stale_task() {
        let mut d = example();
        let id = d.active.clone();
        d.msg(&id, "user", "分析四类资产", "", "");
        d.report(&id, "四类资产对比", "", "已联网");
        for action in ["task", "continue"] {
            let r = resolve(
                &d,
                json!({"text":"把刚才的分析做成一份PPT"}),
                json!({"action":action,"task":"","sourceIds":[2,3]}),
            );
            assert_eq!(r["action"], "task");
            assert_eq!(r["task"], "");
        }
    }

    #[test]
    fn no_cross_project_private_or_wrong_worker_type() {
        let mut d = example();
        let r = resolve(
            &d,
            json!({"text":"继续刚才的修复","project":"b"}),
            json!({"action":"continue","task":"aaa"}),
        );
        assert_eq!(r["task"], "");
        let r = resolve(
            &d,
            json!({"text":"把刚才的文件用记事本打开"}),
            json!({"action":"computer","task":"aaa"}),
        );
        assert_eq!(r["action"], "computer");
        d.new_chat(true);
        assert!(candidates(&d, &d.chats[0], "", "账本").is_empty());
    }

    #[test]
    fn explicit_requests_take_priority() {
        let d = example();
        for text in [
            "请另开一个窗口继续刚才的修复",
            "新开一个 Codex 会话做这件事",
            "用新对话写一个脚本",
        ] {
            assert!(window_requested(text, &json!({})));
            let r = resolve(
                &d,
                json!({"text":text}),
                json!({"action":"continue","task":"aaa"}),
            );
            assert_eq!(r["action"], "task");
            assert_eq!(r["task"], "");
        }
        for text in [
            "不要新开窗口，继续修改",
            "不用重新开窗口，继续之前的翻译",
            "打开浏览器新窗口",
            "怎么在新窗口里打开链接？",
            "创建一个新任务",
        ] {
            assert!(!window_requested(text, &json!({})));
        }
        let r = resolve(
            &d,
            json!({"text":"新建项目周报工具"}),
            json!({"action":"new_project","name":"周报工具"}),
        );
        assert_eq!(r["action"], "new_project");
    }

    #[test]
    fn isolated_lookup_targets() {
        let mut q = Lookup {
            codex: true,
            terms: vec!["minetheasic".into()],
            list_projects: false,
            use_previous: false,
        };
        let mut next = q.clone();
        next.use_previous = true;
        next.terms = vec!["minetheasic-demo".into()];
        assert!(same_lookup(&q, &next));
        q.codex = false;
        assert!(!same_lookup(&q, &next));
        q.codex = true;
        next.terms = vec!["another-project".into()];
        assert!(!same_lookup(&q, &next));
    }

    #[test]
    fn stable_names_and_legacy_data() {
        let id = "f203e8ac123";
        assert_eq!(
            agent_name(&json!({"agentName":"total_bill"}), "账单", id),
            "total_bill_f203e8ac"
        );
        assert_eq!(
            agent_name(&json!({"agentName":"../../bad"}), "翻译周报", id),
            "translate_text_f203e8ac"
        );
        let old: Task = serde_json::from_value(json!({"thread":"old"})).unwrap();
        assert!(old.agent.is_empty() && old.session.is_empty());
        let saved = serde_json::to_value(example()).unwrap();
        let restored: Data = serde_json::from_value(saved).unwrap();
        assert_eq!(restored.tasks[0].agent, "fix_price");
        assert_eq!(restored.tasks[0].session, "worker");
    }
}
