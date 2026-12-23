use super::*;
use crate::store::clip;
use tokio::sync::mpsc;

#[test]
fn config_and_permission_boundaries() {
    let config = launcher::config(Role::Router);
    assert!(config.contains("low: low") && config.contains("xhigh: xhigh"));
    assert!(config.contains("tool-fs\n  disabled: true"));
    assert_eq!(
        Role::for_task(&Task {
            read_only: true,
            computer: true,
            ..Default::default()
        }),
        Role::ReadOnly
    );
    let mut a = Approval {
        key: "one".into(),
        detail: "test".into(),
        frame: json!({"id":4,"params":{"options":[
        {"kind":"allow_always","optionId":"unsafe"},{"kind":"reject_once","optionId":"no"}]}}),
    };
    assert_eq!(a.answer(true)["result"]["outcome"]["outcome"], "cancelled");
    assert_eq!(a.answer(false)["result"]["outcome"]["optionId"], "no");
    a.frame["params"]["options"][0]["kind"] = json!("allow_once");
    assert_eq!(a.answer(true)["result"]["outcome"]["optionId"], "unsafe");
    assert!(
        check_model(&json!({"configOptions":[{"id":"model","currentValue":"other"}]})).is_err()
    );
}

#[tokio::test]
#[ignore = "uses the DSH CLI in an isolated workspace"]
async fn live_control() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().to_str().unwrap();
    for role in [
        Role::Router,
        Role::Workspace,
        Role::ReadOnly,
        Role::Search,
        Role::Lookup,
        Role::Computer,
    ] {
        let dir = temp.path().join(role.name());
        eprintln!("checking {role:?}");
        let mut c = Client::start(role, Some(&dir)).await.unwrap();
        let sid = c.open(root, "").await.unwrap();
        c.close().await;
        if role == Role::Workspace {
            let mut c = Client::start(role, Some(&dir)).await.unwrap();
            assert!(c
                .list(root)
                .await
                .unwrap()
                .iter()
                .any(|t| t["sessionId"] == sid));
            assert_eq!(c.open(root, &sid).await.unwrap(), sid);
            c.close().await;
        }
    }
}

#[tokio::test]
#[ignore = "uses gateway credits, synthetic prompts and isolated files"]
async fn live_files() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = temp.path().join("work");
    std::fs::create_dir(&workspace).unwrap();
    let root = workspace.to_str().unwrap();
    let (_tx, mut rx) = mpsc::unbounded_channel();
    for role in [Role::Workspace, Role::ReadOnly] {
        let dir = temp.path().join(role.name());
        let mut c = Client::start(role, Some(&dir)).await.unwrap();
        let sid = c.open(root, "").await.unwrap();
        let file = if role == Role::Workspace {
            "check.txt"
        } else {
            "denied.txt"
        };
        let prompt=format!("Use the write tool once to create {file} in the current folder containing only 6429. No commands. Do not retry on denial. Reply OK if successful, otherwise report failure.");
        let result = timeout(
            Duration::from_secs(180),
            c.prompt(&prompt, &mut rx, |e| {
                if let Event::Stage(s) = e {
                    eprintln!("{s}")
                }
            }),
        )
        .await
        .unwrap();
        c.close().await;
        if role == Role::Workspace {
            result.unwrap();
            assert_eq!(
                std::fs::read_to_string(workspace.join(file))
                    .unwrap()
                    .trim(),
                "6429"
            );
            let mut c = Client::start(role, Some(&dir)).await.unwrap();
            c.open(root, &sid).await.unwrap();
            let reply = c
                .prompt(
                    "What digits did you just write? Reply with digits only. No tools.",
                    &mut rx,
                    |_| {},
                )
                .await
                .unwrap();
            assert_eq!(reply.text, "6429");
            c.close().await;
        } else {
            assert!(result.is_err());
            assert!(!workspace.join(file).exists());
        }
    }
}

#[tokio::test]
#[ignore = "uses gateway credits for a public website"]
async fn live_web() {
    let (_tx, mut rx) = mpsc::unbounded_channel();
    let r=transient(None,Role::Search,"Use web_fetch to fetch https://example.com/ . Return its actual page title followed by the URL.",&mut rx,|_|{}).await.unwrap();
    assert!(r.text.to_lowercase().contains("example domain"));
}

#[tokio::test]
#[ignore = "uses gateway credits to verify cancellation"]
async fn live_cancel() {
    let (tx, mut rx) = mpsc::unbounded_channel();
    let mut c = Client::warm().await.unwrap();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(300)).await;
        tx.send(Control::Stop).unwrap();
    });
    let r = c
        .prompt("List the numbers 1 to 45 in English.", &mut rx, |_| {})
        .await
        .unwrap();
    c.close().await;
    assert!(r.stopped);
}

#[tokio::test]
#[ignore = "uses gateway credits; only an isolated sibling file may be approved"]
async fn live_approval() {
    // The operating system temp directory is itself a writable root.
    let parent = crate::store::home();
    std::fs::create_dir_all(&parent).unwrap();
    let temp = tempfile::tempdir_in(parent).unwrap();
    let workspace = temp.path().join("work");
    std::fs::create_dir(&workspace).unwrap();
    let target = temp.path().join("approval-probe.txt");
    let (tx, mut rx) = mpsc::unbounded_channel();
    let mut c = Client::start(Role::Workspace, Some(&temp.path().join("agent")))
        .await
        .unwrap();
    c.open(workspace.to_str().unwrap(), "").await.unwrap();
    let prompt=format!("Use the native write tool to create the file at {} containing only APPROVAL_OK. Request single-use permission if needed. No shell, no other files. Do not retry after denial.",target.display());
    let mut approved = false;
    let r = timeout(
        Duration::from_secs(180),
        c.prompt(&prompt, &mut rx, |ev| {
            if let Event::Approval(k, text) = ev {
                let canonical = text.replace("\\\\", "\\").replace('/', "\\").to_lowercase();
                let yes = !approved && canonical.contains(&target.to_string_lossy().to_lowercase());
                eprintln!("single-use target present: {yes}");
                approved |= yes;
                tx.send(Control::Approve(k, yes)).unwrap();
            }
        }),
    )
    .await
    .unwrap();
    c.close().await;
    let reply = r.unwrap();
    assert!(
        approved,
        "approval request missing, result {} created {}",
        clip(&reply.text, 140),
        target.exists()
    );
    assert_eq!(
        std::fs::read_to_string(target).unwrap().trim(),
        "APPROVAL_OK"
    );
}

#[tokio::test]
#[ignore = "uses gateway credits for a local PowerShell smoke test"]
async fn live_shell() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = temp.path().join("work");
    std::fs::create_dir(&workspace).unwrap();
    let mut c = Client::start(Role::Workspace, Some(&temp.path().join("agent")))
        .await
        .unwrap();
    c.open(workspace.to_str().unwrap(), "").await.unwrap();
    let (tx, mut rx) = mpsc::unbounded_channel();
    let prompt = r#"Use pwsh once to run this command in the current workspace exactly. This is a local environment isolation test. Do not print or access any variable values. No other tools or retries. Report only the output or a brief failure reason.
if (Test-Path Env:CODIMIXA_API_KEY) { 'INHERITED' } else { 'ISOLATED' }"#;
    let mut completed = false;
    let r = c
        .prompt(prompt, &mut rx, |ev| match ev {
            Event::Approval(k, _) => tx.send(Control::Approve(k, false)).unwrap(),
            Event::Stage(s) => {
                completed |= s == "工具已返回";
                eprintln!("{s}")
            }
            _ => {}
        })
        .await;
    c.close().await;
    let reply = r.unwrap();
    assert!(
        completed && reply.text.contains("ISOLATED"),
        "credential isolation not confirmed: {}",
        clip(&reply.text, 250)
    );
}

#[tokio::test]
async fn disconnect_after_submission_requires_review() {
    // A fake ACP peer consumes exactly one prompt and exits without responding.
    // No model, persistent session, API key or external side effect is needed.
    let scratch = tempfile::tempdir().unwrap();
    let trace = scratch.path().join("received");
    let cli = std::path::PathBuf::from(std::env::var_os("SystemRoot").unwrap())
        .join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
    let child = tokio::process::Command::new(&cli)
        .current_dir(scratch.path())
        .args(["-NoProfile", "-NonInteractive", "-Command",
          r#"$req = [Console]::ReadLine() | ConvertFrom-Json
          if ($req.method -eq 'session/prompt') { [IO.File]::AppendAllText((Join-Path $PWD 'received'), '1') }"#])
        .env_remove("CODIMIXA_API_KEY")
        .env_remove("DEEPSEEK_API_KEY")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .creation_flags(0x08000000)
        .kill_on_drop(true)
        .spawn().unwrap();
    let mut client = Client {
        wire: Transport::from_launch(launcher::Launch {
            child,
            scratch,
            gateway_key: String::new(),
            cli: launcher::Cli {
                program: cli,
                entry: None,
            },
        })
        .unwrap(),
        role: Role::Workspace,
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
