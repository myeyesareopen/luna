use super::*;
use std::{
    os::windows::process::CommandExt,
    process::{Child, Command},
    ptr::null_mut,
    thread::sleep,
};
use windows_sys::core::w;

#[test]
fn new_wake_and_late_result_do_not_replace_the_task_window() {
    use crate::store::{BoundWindow, Data, Task};
    let a = Target {
        hwnd: 1,
        title: "DeepSeek 开放平台".into(),
        ..Default::default()
    };
    let b = Target {
        hwnd: 2,
        title: "另一份报告".into(),
        ..Default::default()
    };
    let mut d = Data::default();
    d.new_chat(false);
    let chat = d.active.clone();
    for (id, window) in [("A", &a), ("B", &b)] {
        d.tasks.push(Task {
            id: id.into(),
            chat: chat.clone(),
            computer: true,
            bound: Some(BoundWindow {
                inspect: true,
                target: Some(window.clone()),
            }),
            ..Default::default()
        });
    }
    d.select_task(&chat, "A");
    d.report(&chat, "任务 B 已完成", "B", "其他任务");
    assert_eq!(d.display_window(&d.chats[0], Some(&b)), Some(&a));
    assert_eq!(d.task_window(&d.chats[0]), Some(&a));
    assert_eq!(d.display_window(&d.chats[0], None), Some(&a));
    d.select_task(&chat, "B");
    assert_eq!(d.display_window(&d.chats[0], Some(&a)), Some(&b));
    d.select_task(&chat, "A");
    assert_eq!(d.task_window(&d.chats[0]), Some(&a));
    let restored: Data = serde_json::from_value(serde_json::to_value(&d).unwrap()).unwrap();
    assert_eq!(restored.display_window(&restored.chats[0], Some(&b)), None);
}

#[test]
fn focus_fallback_requires_a_recent_transition_and_is_consumed_once() {
    let mut focus = Focus {
        previous: Some((7, 42)),
        ..Default::default()
    };
    assert_eq!(focus.take_previous(), None);
    focus.entered = Some(Instant::now() - Duration::from_secs(4));
    assert_eq!(focus.take_previous(), None);
    focus.entered = Some(Instant::now());
    assert_eq!(focus.take_previous(), Some((7, 42)));
    assert_eq!(focus.take_previous(), None);
}

#[test]
fn ignores_own_windows_desktop_and_dead_handles() {
    unsafe {
        assert!(Target::identify(null_mut()).is_none());
        assert!(Target::identify(GetDesktopWindow()).is_none());
        assert!(Target::identify(GetShellWindow()).is_none());
    }
}

// The integration fixture has its own process because the production guard
// must never accept Luna's own windows. No other window is captured.
unsafe extern "system" fn report_proc(
    hwnd: HWND,
    message: u32,
    w: WPARAM,
    l: LPARAM,
    _: usize,
    label: usize,
) -> LRESULT {
    if message == WM_COMMAND && matches!(w, 42 | 43) {
        SetWindowTextW(
            label as HWND,
            if w == 43 {
                w!("Last 7 days - Tokens by API key\r\nOrchid: 8150     Jasmine: 4330")
            } else {
                w!("Search Console - Query: azalea - Clicks: 3871")
            },
        );
        ShowWindow(l as HWND, SW_HIDE);
        return 0;
    }
    DefSubclassProc(hwnd, message, w, l)
}

#[test]
#[ignore = "helper for the interactive synthetic window test"]
fn fixture() {
    let Ok(title) = std::env::var("LUNA_FIXTURE_TITLE") else {
        return;
    };
    let usage = title.starts_with("Demo Usage");
    let search_json = title.starts_with("JSON Sample");
    let title: Vec<_> = title.encode_utf16().chain([0]).collect();
    unsafe {
        let hwnd = CreateWindowExW(
            0,
            w!("#32770"),
            title.as_ptr(),
            WS_OVERLAPPEDWINDOW | WS_VISIBLE,
            80,
            80,
            540,
            210,
            null_mut(),
            null_mut(),
            null_mut(),
            null_mut(),
        );
        assert!(!hwnd.is_null());
        let label = CreateWindowExW(
            0,
            w!("STATIC"),
            if search_json {
                w!("{\"query\":\"OpenAI\",\"results\":[\r\n{\"title\":\"OpenAI API Docs\"},{\"title\":\"Banana bread recipe\"}]}")
            } else if usage {
                w!("Usage report - Last 7 days - Tokens: 12480")
            } else {
                w!("Search Console - Project ORCHID   -   Total: 7492")
            },
            WS_VISIBLE | WS_CHILD,
            32,
            54,
            435,
            44,
            hwnd,
            null_mut(),
            null_mut(),
            null_mut(),
        );
        assert!(SetWindowSubclass(hwnd, Some(report_proc), 2, label as usize) != 0);
        if !search_json {
            CreateWindowExW(
                0,
                w!("BUTTON"),
                if usage {
                    w!("Usage by API key")
                } else {
                    w!("Query details")
                },
                WS_VISIBLE | WS_CHILD,
                32,
                99,
                164,
                36,
                hwnd,
                if usage { 43 as _ } else { 42 as _ },
                null_mut(),
                null_mut(),
            );
        }
        SetForegroundWindow(hwnd);
        let mut msg = MSG::default();
        while IsWindow(hwnd) != 0 && GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

struct Fixture(Child);
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[tokio::test]
#[ignore = "interactive desktop; LUNA_TEST_VISION=1 reads two synthetic pages, LUNA_TEST_WINDOW_PAGES=1 probes Computer Use and denies approvals"]
async fn wake_before_activation() -> Result<()> {
    let usage = std::env::var("LUNA_TEST_WINDOW_USAGE").as_deref() == Ok("1");
    let search_json = std::env::var("LUNA_TEST_WINDOW_JSON").as_deref() == Ok("1");
    let title = format!(
        "{} {}",
        if search_json {
            "JSON Sample"
        } else if usage {
            "Demo Usage"
        } else {
            "Search Console Demo"
        },
        crate::store::id()
    );
    let child = Fixture(
        Command::new(std::env::current_exe()?)
            .args(["--ignored", "--exact", "foreground::tests::fixture"])
            .env("LUNA_FIXTURE_TITLE", &title)
            .creation_flags(0x08000000)
            .spawn()?,
    );
    let start = Instant::now();
    let wide: Vec<_> = title.encode_utf16().chain([0]).collect();
    let target = loop {
        let handle = unsafe { FindWindowW(null_mut(), wide.as_ptr()) };
        if let Some(t) =
            Target::identify(handle).filter(|t| t.pid == child.0.id() && t.title == title)
        {
            break t;
        }
        ensure!(start.elapsed() < Duration::from_secs(5), "未找到测试窗口");
        sleep(Duration::from_millis(50));
    };
    sleep(Duration::from_millis(300));
    let inner = unsafe { GetWindow(target.hwnd as HWND, GW_CHILD) };
    assert!(!inner.is_null());
    assert_eq!(Target::identify(inner).as_ref(), Some(&target));
    let active = Target::current().as_ref() == Some(&target);
    eprintln!("测试窗口取得前台焦点 {active}");
    // Voice saves the target before showing its overlay. Simulate the native
    // activation sequence of an orb click, then cover the entire fixture.
    let overlay = unsafe {
        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST,
            w!("#32770"),
            w!("Other window"),
            WS_POPUP,
            60,
            60,
            590,
            260,
            null_mut(),
            null_mut(),
            null_mut(),
            null_mut(),
        );
        watch_orb(hwnd)?;
        if active {
            SendMessageW(hwnd, WM_MOUSEACTIVATE, hwnd as usize, 1);
        }
        ShowWindow(hwnd, SW_SHOW);
        SetForegroundWindow(hwnd);
        if !active {
            SendMessageW(
                hwnd,
                WM_ACTIVATE,
                WA_CLICKACTIVE as usize,
                target.hwnd as isize,
            );
        }
        assert!(Target::identify(hwnd).is_none());
        hwnd
    };
    let clicked = panel_wake(true).context("小球未记录原窗口")?;
    assert_eq!(clicked, target);
    assert_eq!(
        Target::named(&title.to_lowercase()),
        NamedWindow::Found(target.clone())
    );
    if unsafe { GetForegroundWindow() } == overlay {
        assert_eq!(Target::for_page_request().as_ref(), Some(&target));
    }
    let mut focus = Focus::default();
    focus.observe(inner);
    focus.observe(overlay);
    assert_eq!(focus.take_previous(), Some((target.hwnd, target.pid)));
    assert_eq!(focus.take_previous(), None);
    assert_eq!(Target::from_focus(focus.previous), Some(target.clone()));
    assert!(Target::from_focus(Some((target.hwnd, 0))).is_none());
    assert!(clicked.computer_target().contains(&title));
    let mut changed = target.clone();
    changed.title.push_str("different tab");
    assert!(changed.verify().is_err());
    let image = clicked.image().await?;
    assert!(image.starts_with("data:image/png;base64,"));
    unsafe {
        DestroyWindow(overlay);
    }
    if search_json {
        let (_tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let reply = crate::engine::read_window(
            "帮我看下这个json返回的搜索数据是否精准",
            None,
            image,
            crate::codex::WindowMode::View,
            &mut rx,
        )
        .await?;
        let answer = reply.text.to_lowercase();
        assert!(
            answer.contains("openai") && (answer.contains("banana") || answer.contains("香蕉")),
            "{}",
            reply.text
        );
        eprintln!("{}", reply.text);
        return Ok(());
    }
    // A follow-up may use a different worker after the first capture's
    // apartment has been released. Exercise this even without a model.
    let hwnd = target.hwnd;
    std::thread::spawn(move || capture::window(hwnd))
        .join()
        .unwrap()?;
    target.image().await?;
    if usage || std::env::var("LUNA_TEST_WINDOW_PAGES").as_deref() == Ok("1") {
        use crate::codex::{Client, Control, Event, Role, WindowMode};
        let root = tempfile::tempdir()?;
        let mut session = String::new();
        let questions: &[&str] = if usage {
            &[
                "看下这个页面，帮我分析下最近用量",
                "token消耗，主要是不同apikey分别消耗了多少",
            ]
        } else {
            &["帮我分析下这个网站的console数据"]
        };
        let mut answer = String::new();
        for (index, question) in questions.iter().enumerate() {
            let frame = if index == 0 {
                image.clone()
            } else {
                target.image().await?
            };
            let mut client = Client::connect(Role::Computer).await?;
            client.use_window(WindowMode::Inspect);
            let id = client.open(root.path().to_str().unwrap(), &session).await?;
            assert!(session.is_empty() || session == id);
            session = id;
            target.verify()?;
            let prompt = format!("{}\n测试范围仅限标题为 {} 的独立本地测试窗口，可以在这个原生窗口内查看和导航，不接触任何其他窗口或真实网站。\n用户本轮要求\n{question}", target.computer_target(), title);
            let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
            let reply = tokio::time::timeout(
                Duration::from_secs(130),
                client.prompt_with_image(&prompt, Some(frame), &mut rx, |event| match event {
                    Event::Approval(k, _) => {
                        let _ = tx.send(Control::Approve(k, false));
                    }
                    Event::Stage(s) if s == "正在调用工具" => eprintln!("{s}"),
                    _ => (),
                }),
            )
            .await?;
            client.close().await;
            answer = reply?.text.to_lowercase().replace(',', "");
            target.verify()?;
            eprintln!("已核实原窗口和原会话，第 {} 轮结束", index + 1);
        }
        unsafe {
            let button = GetDlgItem(target.hwnd as HWND, if usage { 43 } else { 42 });
            assert!(!button.is_null());
            assert_eq!(IsWindowVisible(button), 0, "没有打开明细。{answer}");
        }
        let expected: &[&str] = if usage {
            &["orchid", "8150", "jasmine", "4330"]
        } else {
            &["azalea", "3871"]
        };
        assert!(
            expected.iter().all(|word| answer.contains(word)),
            "{answer}"
        );
        eprintln!("电脑操作已打开并读取测试明细");
    }
    if std::env::var("LUNA_TEST_VISION").as_deref() == Ok("1") {
        // Exercise the fixture itself, separately from any Computer Use calls.
        // Never send input to the user's active window.
        target.verify()?;
        unsafe {
            let button = GetDlgItem(target.hwnd as HWND, 42);
            assert!(!button.is_null());
            if IsWindowVisible(button) != 0 {
                SendMessageW(button, BM_CLICK, 0, 0);
            }
            assert_eq!(IsWindowVisible(button), 0);
        }
        sleep(Duration::from_millis(300));
        let details = target.image().await?;
        let (_tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let reply = crate::engine::read_window(
            "读出窗口里的项目名称和总数。",
            None,
            image,
            crate::codex::WindowMode::View,
            &mut rx,
        )
        .await?;
        assert!(
            reply.text.to_uppercase().contains("ORCHID")
                && reply.text.replace(',', "").contains("7492"),
            "{}",
            reply.text
        );
        let reply = crate::engine::read_window(
            "帮我分析下这个网站的console数据，读出当前搜索词和点击数。",
            None,
            details,
            crate::codex::WindowMode::CurrentFrame,
            &mut rx,
        )
        .await?;
        assert!(
            reply.text.to_lowercase().contains("azalea")
                && reply.text.replace(',', "").contains("3871"),
            "{}",
            reply.text
        );
        eprintln!("已核实两页独立截图的项目名、总数、搜索词和点击数");
    }
    drop(child);
    assert!(target.verify().is_err());
    assert!(Target::from_focus(focus.previous).is_none());
    Ok(())
}
