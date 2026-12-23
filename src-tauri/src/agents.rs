//! Codex v2 subagents only accept work via their parent. The parent sees a
//! fixed dispatch request. The worker pulls this turn's assignment after we
//! validate the actual spawn/interaction event and the native thread metadata.
use super::*;

pub const DISPATCH_SOURCE: &str = "luna_dispatch";
const TOOL: &str = "luna_assignment";

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_different_agent_and_model() {
        let mut t = Task {
            agent: "prices".into(),
            model: SOL.into(),
            effort: "xhigh".into(),
            ..Default::default()
        };
        let mut e = json!({"agentPath":"/root/prices","agentThreadId":"a","kind":"started","model":SOL,"reasoningEffort":"xhigh"});
        assert_eq!(check_activity(&t, &e).unwrap(), "a");
        e["model"] = json!(TERRA);
        assert!(check_activity(&t, &e).is_err());
        t.thread = "a".into();
        e["kind"] = json!("interacted");
        e["agentThreadId"] = json!("b");
        assert!(check_activity(&t, &e).is_err());
        e["agentThreadId"] = json!("a");
        e["agentPath"] = json!("/root/another");
        assert!(check_activity(&t, &e).is_err());
        assert!(command(&t).contains("followup_task"));
    }

    #[tokio::test]
    #[ignore]
    async fn live_full_access_outside_project() {
        let p = Rpc::connect()
            .await
            .unwrap()
            .projects()
            .await
            .unwrap()
            .into_iter()
            .find(|p| p.name == "assistant")
            .unwrap();
        let mut t = Task {
            agent: format!("access_check_{}", &id()[..6]),
            title: "Luna 跨目录读写验证".into(),
            model: SOL.into(),
            effort: "xhigh".into(),
            project: p.id,
            root: p.roots[0].clone(),
            write: true,
            ..Default::default()
        };
        let dir = PathBuf::from(env::var_os("LOCALAPPDATA").unwrap());
        assert!(!dir
            .canonicalize()
            .unwrap()
            .starts_with(Path::new(&t.root).canonicalize().unwrap()));
        let path = dir.join(format!("luna-access-{}.txt", id()));
        assert!(!path.try_exists().unwrap());
        let nonce = id();
        let (_tx, mut rx) = mpsc::unbounded_channel();
        for (request, expected) in [
            (
                format!("新建该文件，精确写入 ASCII 字符串 {nonce}，不要换行。"),
                nonce.clone(),
            ),
            (
                "读回该文件，在原文末尾追加 -next，不要换行。".to_owned(),
                format!("{nonce}-next"),
            ),
        ] {
            t.prompts.push(format!(
                "本机权限测试，只允许用命令操作这个文件「{}」。{request}完成后简短回复。",
                path.display()
            ));
            let mut r = Rpc::connect().await.unwrap();
            let mut ids = None;
            let result = r
                .run_agent(
                    &t,
                    "执行用户明确要求的临时文件读写测试，禁止操作其他文件或修改权限。",
                    &mut rx,
                    |ev| {
                        if let Event::Agent { parent, thread } = ev {
                            ids = Some((parent, thread));
                        }
                    },
                )
                .await
                .unwrap();
            let (parent, thread) = ids.unwrap();
            assert!(!thread.is_empty());
            if !t.thread.is_empty() {
                assert_eq!(t.thread, thread);
                assert_eq!(t.parent, parent);
            }
            t.thread = thread;
            t.parent = parent;
            assert_eq!(
                std::fs::read_to_string(&path).ok().as_deref(),
                Some(expected.as_str()),
                "{}",
                result.text
            );
        }
        std::fs::remove_file(path).unwrap();
        // Codex can archive the worker together with its dispatch thread.
        let mut r = Rpc::connect().await.unwrap();
        let info = r
            .call("thread/read", json!({"threadId":t.thread}))
            .await
            .unwrap();
        let child = &info["thread"];
        check_child(&t, &t.parent, &t.thread, child).unwrap();
        let archived = Path::new(s(&child["path"]))
            .ancestors()
            .any(|p| p.ends_with("archived_sessions"));
        if !archived {
            r.call("thread/archive", json!({"threadId":t.thread}))
                .await
                .unwrap();
        }
    }

    #[tokio::test]
    #[ignore]
    async fn live_agent() {
        let mut r = Rpc::connect().await.unwrap();
        let p = r
            .projects()
            .await
            .unwrap()
            .into_iter()
            .find(|p| p.name == "assistant")
            .unwrap();
        let mut t = Task {
            agent: format!("bill_total_{}", &id()[..6]),
            title: "聚餐账单核算".into(),
            model: SOL.into(),
            effort: "xhigh".into(),
            project: p.id,
            root: p.roots[0].clone(),
            ..Default::default()
        };
        let (_tx, mut rx) = mpsc::unbounded_channel();
        let mut first = String::new();
        for (i, (request, want)) in [
            ("请只回复一个数字 8273。", "8273"),
            ("记得上一轮的数吗？加 2，只给最终数字。", "8275"),
            ("请只回复 TERRA_OK。", "TERRA_OK"),
        ]
        .iter()
        .enumerate()
        {
            if i == 2 {
                t.agent = format!("desktop_check_{}", &id()[..6]);
                t.title = "桌面状态检查".into();
                t.thread.clear();
                t.model = TERRA.into();
                t.effort = "high".into();
            }
            t.write = i > 0;
            t.read_only = i == 0;
            t.prompts.push(request.to_string());
            let mut r = Rpc::connect().await.unwrap();
            let mut ids = Vec::new();
            let reply = r
                .run_agent(
                    &t,
                    "只答题，禁止调用其他工具或访问任何文件。",
                    &mut rx,
                    |e| {
                        if let Event::Agent { parent, thread } = e {
                            println!("parent={parent} worker={thread}");
                            ids.push((parent, thread))
                        }
                    },
                )
                .await
                .unwrap();
            let (parent, worker) = ids.pop().unwrap();
            assert!(!worker.is_empty());
            if i == 0 {
                first = worker.clone()
            } else {
                assert_eq!(parent, t.parent);
                assert_eq!(worker == first, i == 1)
            }
            t.parent = parent;
            t.thread = worker;
            println!("{} {} {}", t.model, t.effort, reply.text);
            assert!(reply.text.contains(want));
            let info = r
                .call("thread/read", json!({"threadId":t.thread}))
                .await
                .unwrap();
            assert_eq!(info["thread"]["name"], t.title);
            if i > 0 {
                let _ = r.call("thread/archive", json!({"threadId":t.thread})).await;
            }
        }
    }
}
const RULES: &str = r#"Luna uses native subagents. Follow the rule for your own role.
PARENT (/root) ONLY: perform exactly the requested spawn_agent or followup_task call. Use the exact target, settings and message. Never call any other tool, wait, send additional messages, do the work, or interpret previous turns as requests. Reply OK immediately after the call.
WORKER (any subagent under /root): on each assignment call luna_assignment first, once, to receive the actual request. Follow its Luna instructions and complete the request yourself. Do not delegate further or contact other agents. If the assignment tool is unavailable, stop and say it is unavailable."#;

fn spec() -> V {
    json!({"type":"function","name":TOOL,"description":"Worker only. Retrieve your current Luna assignment and task instructions. No arguments.",
           "inputSchema":{"type":"object","properties":{},"additionalProperties":false}})
}

fn command(t: &Task) -> String {
    let msg = "You are the worker. First call luna_assignment() now. Complete only the assignment it returns and give the final answer directly.";
    if t.thread.is_empty() {
        format!(
            r#"Call spawn_agent once with task_name="{}", model="{}", reasoning_effort="{}", fork_turns="none", message="{msg}". Reply OK without waiting."#,
            t.agent, t.model, t.effort
        )
    } else {
        format!(
            r#"Call followup_task once with target="{}", message="{msg}". Reply OK without waiting."#,
            t.agent
        )
    }
}

fn check_activity(t: &Task, item: &V) -> Result<String> {
    let tid = s(&item["agentThreadId"]);
    ensure!(
        !tid.is_empty() && item["agentPath"] == format!("/root/{}", t.agent),
        "子代理名称不符，未下发任务"
    );
    if t.thread.is_empty() {
        ensure!(
            item["kind"] == "started"
                && item["model"] == t.model
                && item["reasoningEffort"] == t.effort,
            "子代理模型或推理等级不符，未下发任务"
        );
    } else {
        ensure!(
            item["kind"] == "interacted" && tid == t.thread,
            "未接回原子代理，未下发任务"
        );
    }
    Ok(tid.to_owned())
}

fn check_child(t: &Task, parent: &str, tid: &str, child: &V) -> Result<()> {
    ensure!(
        child["id"] == tid
            && child["parentThreadId"] == parent
            && child["source"]["subAgent"]["thread_spawn"]["agent_path"]
                == format!("/root/{}", t.agent),
        "子代理身份与原任务不符"
    );
    ensure!(
        child["model"] == t.model && child["reasoningEffort"] == t.effort,
        "子代理模型或推理等级不符，未下发任务"
    );
    ensure!(
        same_path(&t.root, s(&child["cwd"]))
            && (child["projectId"].is_null() || child["projectId"] == t.project),
        "子代理的工作目录或项目不符"
    );
    Ok(())
}

impl Rpc {
    async fn manager(&mut self, t: &Task) -> Result<String> {
        let mut params = task_params(t, LUNA, "low");
        params["config"]["features.multi_agent_v2"] = json!(true);
        params["config"]["features.multi_agent_v2_dynamic_tools"] = json!(true);
        params["developerInstructions"] = json!(RULES);
        let r = if t.parent.is_empty() {
            ensure!(t.thread.is_empty(), "缺少原子代理的调度记录");
            params["projectId"] = json!(t.project);
            params["threadSource"] = json!(DISPATCH_SOURCE);
            params["dynamicTools"] = json!([spec()]);
            self.call("thread/start", params).await?
        } else {
            let info = self
                .call("thread/read", json!({"threadId":t.parent}))
                .await?;
            let old = &info["thread"];
            ensure!(
                old["id"] == t.parent
                    && old["projectId"] == t.project
                    && same_path(s(&old["cwd"]), &t.root)
                    && old["status"]["type"] != "active"
                    && old["parentThreadId"].is_null()
                    && old["threadSource"] == DISPATCH_SOURCE
                    && old["originator"] == "luna_desktop",
                "原调度会话不可用，请核对任务"
            );
            params["threadId"] = json!(t.parent);
            params["excludeTurns"] = json!(true);
            match self.call("thread/resume", params.clone()).await {
                Err(e) if e.to_string().contains("is archived") => {
                    self.call("thread/unarchive", json!({"threadId":t.parent}))
                        .await?;
                    self.call("thread/resume", params).await?
                }
                r => r?,
            }
        };
        check_config(t, &r, LUNA)?;
        let id = s(&r["thread"]["id"]);
        ensure!(
            !id.is_empty()
                && (t.parent.is_empty() || t.parent == id)
                && r["thread"]["projectId"] == t.project,
            "调度项目不匹配"
        );
        if t.parent.is_empty() {
            self.call(
                "thread/name/set",
                json!({"threadId":id,"name":"Luna · 子代理调度"}),
            )
            .await?;
        }
        Ok(id.to_owned())
    }

    pub async fn run_agent(
        &mut self,
        t: &Task,
        instructions: &str,
        rx: &mut mpsc::UnboundedReceiver<Control>,
        mut notify: impl FnMut(Event),
    ) -> Result<Reply> {
        ensure!(
            !t.agent.is_empty()
                && matches!(t.model.as_str(), SOL | TERRA)
                && (t.lookup.is_none() || (!t.write && t.model == SOL)),
            "子代理任务参数不匹配"
        );
        notify(Event::Stage(
            if t.thread.is_empty() {
                "正在分派子代理"
            } else {
                "正在接回原子代理"
            }
            .into(),
        ));
        let parent = self.manager(t).await?;
        notify(Event::Agent {
            parent: parent.clone(),
            thread: t.thread.clone(),
        });
        let result = self
            .dispatch_agent(t, &parent, instructions, rx, &mut notify)
            .await;
        // Only this application's dedicated dispatch thread is archived. An
        // ordinary user window is never opened, renamed or archived here.
        if self
            .call("thread/archive", json!({"threadId":parent}))
            .await
            .is_err()
        {
            notify(Event::Stage("调度会话暂未归档".into()));
        }
        result
    }

    async fn dispatch_agent(
        &mut self,
        t: &Task,
        parent: &str,
        instructions: &str,
        rx: &mut mpsc::UnboundedReceiver<Control>,
        notify: &mut impl FnMut(Event),
    ) -> Result<Reply> {
        if !t.thread.is_empty() {
            let info = self
                .call("thread/read", json!({"threadId":t.thread}))
                .await?;
            check_child(t, parent, &t.thread, &info["thread"])?;
            ensure!(
                info["thread"]["status"]["type"] != "active",
                "原子代理仍在执行"
            );
            let mut params = task_params(t, &t.model, &t.effort);
            params["threadId"] = json!(t.thread);
            params["excludeTurns"] = json!(true);
            let r = self.call("thread/resume", params).await?;
            check_config(t, &r, &t.model)?;
            check_child(t, parent, &t.thread, &r["thread"])?;
        }
        ensure!(!matches!(rx.try_recv(), Ok(Control::Stop)), "已停止");
        self.buf.clear();
        let mut params = turn_params(LUNA, "low", &command(t));
        params["threadId"] = json!(parent);
        let r = self.call("turn/start", params).await?;
        let root_turn = s(&r["turn"]["id"]);
        ensure!(!root_turn.is_empty(), "未收到调度轮次");
        let mut tid = String::new();
        let mut turn = String::new();
        let deadline = tokio::time::Instant::now() + Duration::from_secs(100);
        loop {
            let v = if let Some(v) = self.buf.pop_front() {
                v
            } else {
                tokio::select! {
                    v=tokio::time::timeout_at(deadline,self.read())=>v.context("子代理接单超时，未下发任务")??,
                    Some(ctrl)=rx.recv()=>{
                        if matches!(ctrl,Control::Stop) {
                            let (id,round)=if turn.is_empty(){(parent,root_turn)}else{(tid.as_str(),turn.as_str())};
                            let _=self.call("turn/interrupt",json!({"threadId":id,"turnId":round})).await;
                            bail!("已停止")
                        }
                        continue
                    }
                }
            };
            let p = &v["params"];
            let m = s(&v["method"]);
            if !v["id"].is_null() {
                if m == "item/tool/call"
                    && p["tool"] == TOOL
                    && !tid.is_empty()
                    && !turn.is_empty()
                    && p["threadId"] == tid
                    && p["turnId"] == turn
                {
                    let info = self.call("thread/read", json!({"threadId":tid})).await?;
                    check_child(t, parent, &tid, &info["thread"])?;
                    if t.thread.is_empty() {
                        self.call("thread/name/set", json!({"threadId":tid,"name":t.title}))
                            .await?;
                    }
                    notify(Event::Agent {
                        parent: parent.into(),
                        thread: tid.clone(),
                    });
                    notify(Event::Start(turn.clone()));
                    let mut assignment = json!({"instructions":instructions,"request":t.prompts.last(),"task":t.title});
                    if !t.checkpoint.is_empty()
                        && t.window > 0
                        && t.usage >= t.window.saturating_mul(3) / 4
                    {
                        assignment["previousCheckpoint"] = json!(&t.checkpoint);
                    }
                    if let Some(q) = &t.lookup {
                        notify(Event::Stage("正在核对项目和会话记录".into()));
                        assignment["lookupRules"] = json!(activity::GUIDE.replace(
                            "首先调用 luna_project_activity 查询所指平台的项目和会话。",
                            "已为本轮只读查询了指定平台。使用下列最新索引，忽略旧进度。"
                        ));
                        assignment["records"] = q.read(self, &tid).await;
                        self.checked_activity = true;
                    }
                    if matches!(rx.try_recv(), Ok(Control::Stop)) {
                        let _ = self
                            .call("turn/interrupt", json!({"threadId":tid,"turnId":turn}))
                            .await;
                        bail!("已停止")
                    }
                    self.send(json!({"id":v["id"],"result":{"success":true,"contentItems":[{"type":"inputText","text":assignment.to_string()}]}})).await?;
                    return self.monitor(&tid, turn, false, rx, notify).await;
                }
                self.fail_req(&v["id"]).await?;
                continue;
            }
            if p["threadId"] == parent {
                let item = &p["item"];
                if m == "item/completed"
                    && p["turnId"] == root_turn
                    && item["type"] == "subAgentActivity"
                    && matches!(s(&item["kind"]), "started" | "interacted")
                {
                    tid = check_activity(t, item)?;
                }
                if m == "turn/completed" && p["turn"]["id"] == root_turn && tid.is_empty() {
                    bail!(
                        "未能调用指定子代理，未执行任务。{}",
                        clip(s(&p["turn"]["error"]["message"]), 160)
                    )
                }
            } else if !tid.is_empty() && p["threadId"] == tid {
                if m == "turn/started" {
                    turn = s(&p["turn"]["id"]).into()
                }
                if m == "turn/completed" {
                    bail!("子代理未领取本次任务，未执行。请重试。")
                }
            }
        }
    }
}
