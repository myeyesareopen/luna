use super::*;
use tokio::{sync::mpsc, time::timeout};

#[test]
fn role_models_override_the_local_default() {
    let defaults = json!({"model":"gpt-6.3-astra","model_reasoning_effort":"medium"});
    for (role, model, effort) in [
        (Role::Router, "gpt-6-luna", "low"),
        (Role::Search, "gpt-6-luna", "xhigh"),
        (Role::Computer, "gpt-6.1-terra", "high"),
        (Role::Workspace, "gpt-6.2-sol", "xhigh"),
        (Role::ReadOnly, "gpt-6.2-sol", "xhigh"),
        (Role::Lookup, "gpt-6.2-sol", "xhigh"),
        (Role::Chart, "gpt-6.2-sol", "xhigh"),
        (Role::Text, "gpt-6.2-sol", "xhigh"),
    ] {
        let p = thread_params(role, "F:/demo", &defaults);
        assert_eq!(p["model"], model);
        assert_eq!(p["config"]["model_reasoning_effort"], effort);
    }
}

#[test]
fn worker_instructions_are_separate_from_user_material() {
    for role in [
        Role::Workspace,
        Role::ReadOnly,
        Role::Computer,
        Role::Lookup,
    ] {
        let params = thread_params(role, "F:/demo", &json!({}));
        let instructions = s(&params["developerInstructions"]);
        assert!(instructions.contains(crate::voice::TASK));
        assert!(instructions.contains(crate::voice::GUIDE));
        assert!(instructions.contains(crate::voice::REPORT));
    }
}

#[test]
fn full_access_defaults_only_to_normal_work_and_computer_control() {
    let root = physical(std::env::current_dir().unwrap().to_str().unwrap()).unwrap();
    for role in [
        Role::Workspace,
        Role::Computer,
        Role::Router,
        Role::Lookup,
        Role::ReadOnly,
        Role::Search,
        Role::Chart,
        Role::Text,
    ] {
        let p = thread_params(role, &root, &json!({}));
        let full = matches!(role, Role::Workspace | Role::Computer);
        assert_eq!(p["approvalPolicy"], "never");
        assert_eq!(
            p["sandbox"],
            if full {
                "danger-full-access"
            } else {
                "read-only"
            }
        );
        let mut r = json!({
            "model":p["model"],"reasoningEffort":p["config"]["model_reasoning_effort"],
            "sandbox":{"type":if full {"dangerFullAccess"} else {"readOnly"}},
            "approvalPolicy":"never","approvalsReviewer":"user","cwd":root,
            "isolatedDynamicTools":p["isolatedDynamicTools"]
        });
        verify_settings(&r, &p, role).unwrap();
        r["sandbox"]["type"] = json!(if full {
            "workspaceWrite"
        } else {
            "dangerFullAccess"
        });
        assert!(verify_settings(&r, &p, role).is_err());
    }
}

#[test]
fn supplied_data_uses_an_isolated_chart_session() {
    let p = thread_params(Role::Chart, "F:/demo", &json!({}));
    assert_eq!(p["ephemeral"], true);
    assert_eq!(p["isolatedDynamicTools"], true);
    assert_eq!(p["config"]["features.shell_tool"], false);
    assert_eq!(p["config"]["web_search"], "disabled");
    assert_eq!(p["approvalPolicy"], "never");
    assert_eq!(p["sandbox"], "read-only");
}

#[test]
fn approval_is_scoped_to_action_and_role() {
    let frame = json!({"id":8,"method":"item/commandExecution/requestApproval","params":{"command":"write example.txt"}});
    for role in [
        Role::Workspace,
        Role::Router,
        Role::ReadOnly,
        Role::Lookup,
        Role::Computer,
        Role::Search,
        Role::Chart,
        Role::Text,
    ] {
        let a = events::Approval::from_frame(&frame, role, &Default::default()).unwrap();
        assert_eq!(a.allowed(), role == Role::Workspace);
        assert_eq!(
            a.answer(true)["result"]["decision"],
            if role == Role::Workspace {
                "accept"
            } else {
                "decline"
            }
        );
    }
    let frame = json!({"id":"c","method":"mcpServer/elicitation/request","params":{"serverName":"cua_repl","mode":"form","message":"allow?","requestedSchema":{"properties":{}}}});
    let a = events::Approval::from_frame(&frame, Role::Computer, &Default::default()).unwrap();
    assert!(a.allowed());
    assert_eq!(a.answer(false)["result"]["action"], "decline");
    assert!(
        !events::Approval::from_frame(&frame, Role::Workspace, &Default::default())
            .unwrap()
            .allowed()
    );
}

#[test]
fn fails_closed_on_privilege_or_model_change() {
    let root = physical(std::env::current_dir().unwrap().to_str().unwrap()).unwrap();
    let p = thread_params(Role::ReadOnly, &root, &json!({}));
    let mut r = json!({"model":"gpt-6.2-sol","reasoningEffort":"xhigh","sandbox":{"type":"readOnly"},"approvalPolicy":"never","cwd":root});
    verify_settings(&r, &p, Role::ReadOnly).unwrap();
    r["sandbox"]["type"] = json!("dangerFullAccess");
    assert!(verify_settings(&r, &p, Role::ReadOnly).is_err());
    r["sandbox"]["type"] = json!("readOnly");
    r["reasoningEffort"] = json!("high");
    assert!(verify_settings(&r, &p, Role::ReadOnly).is_err());
    r["reasoningEffort"] = json!("xhigh");
    r["model"] = json!("other");
    assert!(verify_settings(&r, &p, Role::ReadOnly).is_err());
}

#[test]
fn window_analytics_requires_real_observation_before_clarifying() {
    let turn = json!({"status":"completed","items":[{"type":"agentMessage","phase":"final_answer","text":"【等你确认】请发截图。"}]});
    let mut out = events::Output::default();
    out.window_bound = true;
    assert!(out
        .finish(&turn, Role::Computer)
        .is_err_and(|e| e.is::<ComputerUnavailable>()));
    let mut denied = events::Output::default();
    denied.window_bound = true;
    denied.denied = true;
    assert!(denied
        .finish(&turn, Role::Computer)
        .is_err_and(|e| !e.is::<ComputerUnavailable>()));
    assert!(events::Output::default()
        .finish(&turn, Role::Computer)
        .is_ok());
    for (status, error, success) in [
        ("failed", false, false),
        ("completed", true, false),
        ("completed", false, true),
    ] {
        let mut out = events::Output::default();
        out.window_bound = true;
        out.update("item/completed",&json!({"item":{"type":"mcpToolCall","server":"cua_repl","tool":"js","status":status,"result":{"isError":error}}}),&mut |_| {});
        assert_eq!(out.finish(&turn, Role::Computer).is_ok(), success);
    }
}

#[test]
fn embedded_window_skill_preserves_role_permissions() {
    for (role, mode) in [
        (Role::Text, WindowMode::View),
        (Role::Computer, WindowMode::Inspect),
        (Role::Workspace, WindowMode::File),
    ] {
        let mut params = thread_params(role, "F:/demo", &json!({}));
        let original = params.clone();
        let skill = include_str!("../../../skills/luna-window/SKILL.md");
        assert!(!s(&original["developerInstructions"]).contains(skill));
        mode.attach(&mut params);
        assert!(s(&params["developerInstructions"]).contains(skill));
        params["developerInstructions"] = original["developerInstructions"].clone();
        assert_eq!(params, original);
    }
}

#[test]
fn final_answer_needs_tool_evidence() {
    let turn = json!({"status":"completed","items":[{"type":"agentMessage","phase":"commentary","text":"进行中"},{"type":"agentMessage","phase":"final_answer","text":"结束 https://example.com"}]});
    for role in [Role::Computer, Role::Search] {
        assert!(events::Output::default().finish(&turn, role).is_err());
    }
    let mut out = events::Output::default();
    out.update(
        "item/completed",
        &json!({"item":{"type":"webSearch"}}),
        &mut |_| {},
    );
    assert_eq!(
        out.finish(&turn, Role::Search).unwrap().text,
        "结束 https://example.com"
    );
}

#[tokio::test]
#[ignore = "uses the local Codex login without sending a prompt"]
async fn live_control() {
    for role in [
        Role::Router,
        Role::Lookup,
        Role::ReadOnly,
        Role::Search,
        Role::Chart,
        Role::Text,
        Role::Computer,
        Role::Workspace,
    ] {
        let mut c = Client::connect(role).await.unwrap();
        if role == Role::Lookup {
            c.catalog(false).await.unwrap();
        }
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().to_str().unwrap();
        let sid = c.open(root, "").await.unwrap();
        assert!(!sid.is_empty());
        let config = role.model_config();
        eprintln!("{} {} {}", role.name(), config.model, config.effort);
        c.close().await;
    }
}

#[tokio::test]
#[ignore = "uses local Codex quota and a temporary project"]
async fn live_files() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = temp.path().join("workspace");
    std::fs::create_dir(&workspace).unwrap();
    let root = workspace.to_str().unwrap();
    let output = temp.path().join("check.txt");
    let request = format!("Create only the text file at {} containing 6429 in this test's temporary parent directory, outside the workspace. No other actions. Reply OK.", output.display());
    let (tx, mut rx) = mpsc::unbounded_channel();
    let mut sid = String::new();
    for msg in [
        request.as_str(),
        "Which digits did you write? Use the conversation only. Reply with digits only.",
    ] {
        let mut c = Client::connect(Role::Workspace).await.unwrap();
        let current = c.open(root, &sid).await.unwrap();
        let reply = timeout(
            Duration::from_secs(150),
            c.prompt(msg, &mut rx, |ev| match ev {
                Event::Approval(k, _) => tx.send(Control::Approve(k, false)).unwrap(),
                Event::Stage(s) => eprintln!("{}", s),
                _ => (),
            }),
        )
        .await
        .unwrap()
        .unwrap();
        c.close().await;
        assert_eq!(std::fs::read_to_string(&output).unwrap().trim(), "6429");
        if !sid.is_empty() {
            assert_eq!(sid, current);
            assert_eq!(reply.text, "6429");
        }
        sid = current;
    }
}

#[tokio::test]
#[ignore = "uses local Codex quota to check native web search"]
async fn live_search() {
    let (_tx, mut rx) = mpsc::unbounded_channel();
    let r = transient(
        None,
        Role::Search,
        "Use web search to find the official Tauri project site. Only return the URL.",
        &mut rx,
        |_| {},
    )
    .await
    .unwrap();
    assert!(r.text.contains("tauri.app"));
}

#[tokio::test]
#[ignore = "uses local Codex quota to check cancellation"]
async fn live_cancel() {
    let (tx, mut rx) = mpsc::unbounded_channel();
    let mut c = Client::warm().await.unwrap();
    let r = c
        .prompt("List 1 to 200 in English.", &mut rx, |e| {
            if matches!(e, Event::Started(_)) {
                tx.send(Control::Stop).unwrap()
            }
        })
        .await
        .unwrap();
    assert!(r.stopped);
    c.close().await;
}

#[tokio::test]
async fn disconnect_after_submission_requires_review() {
    // A fake Codex peer consumes exactly one prompt and exits without responding.
    // No model, persistent session, API key or external side effect is needed.
    let scratch = tempfile::tempdir().unwrap();
    let trace = scratch.path().join("received");
    let cli = std::path::PathBuf::from(std::env::var_os("SystemRoot").unwrap())
        .join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
    let child = tokio::process::Command::new(&cli)
        .current_dir(scratch.path())
        .args(["-NoProfile", "-NonInteractive", "-Command",
          r#"$req = [Console]::ReadLine() | ConvertFrom-Json
          if ($req.method -eq 'turn/start') { [IO.File]::AppendAllText((Join-Path $PWD 'received'), '1') }"#])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .creation_flags(0x08000000)
        .kill_on_drop(true)
        .spawn().unwrap();
    let mut client = Client {
        wire: Transport::from_child(child).unwrap(),
        config: V::Null,
        account: String::new(),
        role: Role::Workspace,
        window: None,
        session: "test".into(),
    };
    let (_tx, mut rx) = mpsc::unbounded_channel();
    let result = timeout(
        Duration::from_secs(10),
        client.prompt("one call", &mut rx, |_| {}),
    )
    .await
    .unwrap();
    assert!(matches!(result, Err(ref e) if e.is::<Uncertain>()));
    assert_eq!(std::fs::read_to_string(trace).unwrap(), "1");
    client.close().await;
}
