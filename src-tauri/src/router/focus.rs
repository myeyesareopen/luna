use super::*;
use regex::Regex;
use std::sync::LazyLock;

// Only inspect the screen for a request about the user's own visible target.
// In particular, "how do I analyse this website?" and pasted URLs are not
// authorisation to control a browser.
fn analysis_request(text: &str) -> bool {
    static ANALYSIS: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?ix)^(?:请|麻烦|能不能|可以|帮我|给我|你|再|先|直接|帮忙|\s)*
            (?:看看|看一下|看下|分析|检查|对比|解读|查看|评估|诊断|总结|研究|了解|解答|核对|查一下|查下)
            (?:一下|下|一下子)?\s*(?:我(?:现在|正在)?打开的|当前(?:打开的|的)?|这个|这张|这份|该|眼前的|屏幕上的)
            (?:网站|站点|控制台|后台|网页|页面|报表|仪表盘|看板|数据面板|窗口|浏览器|标签页|应用|系统|店铺|软件)
            [^。！!？?\n:：]{0,100}[。！!？?]?$",
        ).unwrap()
    });
    ANALYSIS.is_match(text)
        && ![
            "代码",
            "教程",
            "怎么操作",
            "怎么分析",
            "如何分析",
            "需要什么",
            "打开另",
            "写个",
            "写一",
            "制作",
            "生成",
            "做成",
            "导出",
            "整理成",
            "保存",
            "发给",
            "修改",
            "填写",
            "删除",
            "提交",
            "粘贴",
            "上文",
            "上一条",
            "上面的回答",
        ]
        .iter()
        .any(|term| text.contains(term))
}

// A response shown in another app is often described by its format, without
// the word "window". Match inspection requests, not pasted data or tutorials.
fn json_view(text: &str) -> bool {
    static JSON: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?ix)^(?:请|帮我|麻烦你?|能不能|再|你|\s)*
          (?:看看|看|查看|分析|核对|检查|评估|判断|解读)(?:一下|下)?\s*
          (?:这个|这份|这段|当前的?|屏幕上的?)\s*json\s*
          (?:返回|里面|里的|响应|结果|数据|内容|中的|显示|是否|有没有|准确|对不对)
          [^{}\[\]\n:：。！？?!]{0,80}[。！？?!]?$",
        )
        .unwrap()
    });
    JSON.is_match(text)
        && ![
            "上面", "刚才", "聊天", "粘贴", "如何", "怎么", "生成", "做成", "导出", "保存", "修改",
            "提交", "点击",
        ]
        .iter()
        .any(|w| text.contains(w))
}

// A hidden card is not permission to inspect a dashboard on an ambiguous
// follow-up. Require an explicit request to read the visible page again.
pub fn page_request(text: &str) -> bool {
    static READ: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?ix)^(?:(?:请|帮我|麻烦你?|再|重新|继续|你|直接|给我|先|\s)*
        (?:查看|看看|看|读|读取|检查|分析|总结|解释|翻译|识别|提取|定位|关联)(?:一下|下)?\s*
        (?:这个|这张|此|现在的|当前的?|外面的|刚才的|前台的?|屏幕上的?)?
        (?:页面|网页|窗口|屏幕|画面|标签页|界面|这页)(?:的?(?:内容|数据|文字|英文|报错|用量))?|
        (?:please\s+)?(?:look\s+at|read|check|inspect|analy[sz]e|summarize)\s+
        (?:this|the\s+current)\s+(?:screen|window|page|tab))(?:吧|吗)?[。！？!?]?$",
        )
        .unwrap()
    });
    !screen_excluded(text) && (analysis_request(text) || READ.is_match(text) || json_view(text))
}

pub fn screen_excluded(text: &str) -> bool {
    static EXCLUDED: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?ix)(?:别|不要|不许|禁止|无需|不用|不能|不允许)\s*(?:再|去|直接)?
            (?:截[图屏]|录屏|(?:看|读|获取|访问|查看|使用|分析|处理|截取)(?:取)?(?:我的|这个|当前|关联的?)?(?:屏幕|窗口|画面|页面|截图|桌面))|
            \b(?:don't|do\s+not|never)\s+(?:screenshot|(?:read|view|access|capture|inspect|use|look\s+at)\s+(?:my|this|the|current)?\s*(?:screen|window|desktop))\b",
        ).unwrap()
    });
    EXCLUDED.is_match(text)
}

pub fn screen_only(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    [
        "只看当前",
        "只看这一屏",
        "只看画面",
        "只看截图",
        "只看屏幕",
        "只读屏",
        "仅看",
        "仅根据截图",
        "不要点击",
        "不要点",
        "别点",
        "不要翻页",
        "别翻页",
        "不要操作",
        "不要滚动",
        "别操作",
        "不操作",
        "不要切换",
        "screenshot only",
        "visible only",
        "don't click",
        "do not click",
        "don't scroll",
        "do not scroll",
    ]
    .iter()
    .any(|term| lower.contains(term))
}

pub fn needs_pages(text: &str) -> bool {
    static PAGES: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?ix)网站|站点|控制台|后台|报表|效果报告|仪表盘|看板|多页|翻页|下一页|所有页面|
            搜索数据|搜索效果|流量|明细|趋势|查询词|关键词|用量|消耗|账单|token|console|dashboard|website|across\s+pages|analytics",
        ).unwrap()
    });
    PAGES.is_match(text) && !screen_only(text) && !json_view(text)
}

// Match a dashboard locally. Do not send an unrelated window title to the
// router, or attach a screenshot based solely on a model's classification.
pub fn usage_dashboard(title: &str) -> bool {
    static DASHBOARD: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
        r"(?ix)开放平台|开发者平台|用量|使用情况|费用中心|账单|计费|用量统计|API\s*(?:平台|控制台)|
        \b(?:usage|billing|api\s+platform|developer\s+console)\b"
    ).unwrap()
    });
    DASHBOARD.is_match(title)
}

pub fn usage_request(text: &str) -> bool {
    static QUERY: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
        r"(?ix)^(?:请|麻烦|你|帮我|给我|再|先|我想|我要|查|看看|看|查看|分析|核对|统计|对比|一下|下|\s)*
        (?:最近|过去|近|这|本|上|今天|昨天|这几|的|[0-9一两三四五六七八九十]+|天|日|周|个?月|年|\s)*
        (?:用量|使用量|消耗量|费用|账单|调用量|调用次数|tokens?\s*(?:的)?(?:用量|消耗|使用|开销|费用|花费)|
        (?:不同|每个|各个?|按)?\s*api\s*[-_]?\s*keys?\s*(?:的)?(?:用量|消耗|使用|分别|各自|花费))
        (?:[，,、\s]|情况|明细|趋势|分布|变化|如何|是多少|多少|怎么样|是|主要|看|不同|各自|分别|各个?|每个|按|的|
        api\s*[-_]?\s*keys?|密钥|模型|每天|按天|消耗|使用|花费|用了|了|多少|tokens?|用量|拆分|统计|一下|呢|吧|只看当前画面|不要点击|不要操作)*[？?。！!]?$"
    ).unwrap()
    });
    QUERY.is_match(text.trim()) && !screen_excluded(text)
}

// Only eligible for a target already selected by the user.
pub fn window_detail(text: &str) -> bool {
    static SCOPE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?ix)^(?:我说的是|我是指|指的是|我要看|看一下|再看|看看|只看|是|看|就|那|按|主要看)?\s*
            (?:搜索数据|搜索效果|搜索表现|搜索流量|搜索词|自然搜索|查询词|关键词|关键字|页面数据|效果报告|
            控制台日志|浏览器控制台|错误日志|点击率|展示次数|点击次数|平均排名|流量趋势|按页面|按查询词|
            近[0-9一两三四七十]+[天周月]|(?:google\s*)?search\s*console|search\s*(?:data|performance)|
            queries|pages|browser\s*console|api\s*[-_]?\s*keys?|密钥|模型|天|日期|每天|费用|token数)
            (?:的|那一项|那部分|吧|呢|分开|拆分|统计|细分|分别统计)?[。！？!?]?$",
        ).unwrap()
    });
    SCOPE.is_match(text.trim()) || usage_request(text)
}

// Keep short, common wake commands independent of unrelated recent jobs.
// Only whole utterances qualify. A quoted example or a question about how
// the feature works should go through normal intent classification.
pub fn focus_decision(ctx: &V) -> Option<V> {
    if ctx["private"] == true {
        return None;
    }
    let request = s(&ctx["message"]);
    if screen_excluded(request) {
        return None;
    }
    // A JSON response already present in the conversation takes precedence.
    if json_view(request) {
        if let Some(history) = ctx["history"].as_array() {
            if let Some(item) = history.iter().rev().take(2).find(|m| {
                let body = s(&m["text"]);
                body.contains("```json")
                    || body.contains('{') && body.contains('"') && body.contains(':')
            }) {
                return Some(json!({"action":"task","language":"zh","foreground":false,
                    "relation":"new","write":false,"title":request,"sourceIds":[item["id"]]}));
            }
        }
    }
    let analyse = page_request(request);
    if analyse && needs_pages(request) {
        return Some(
            json!({"action":"computer","language":"zh","foreground":true,"inspect":true,
            "title":request,"readOnly":false,"write":false,"sourceIds":[],
            "reply":"我先查看关联窗口，再核对相关页面。"}),
        );
    }
    static DIRECT: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?x)^请?(?:帮我|给我|麻烦你)?
            (?:看看|看一下|看下|读一下|解释|翻译|总结|分析|概括|提取|识别|处理)(?:一下|下)?
            (?:这个|这个报错|这是什么|这个页面|这页|
                (?:这个|当前|刚才的|前台|最前面的|我打开的|现在的)
                (?:窗口|界面|网页|页面|标签页|屏幕)(?:上|里|中)?的?
                (?:内容|文字|英文|报错|错误|信息|数据)?|
                屏幕上(?:的|这个)(?:内容|文字|报错|错误)|
                我选中的(?:内容|文字|文本)
            )(?:吧|吗)?$",
        )
        .unwrap()
    });
    let text = s(&ctx["message"]).trim_end_matches(['。', '！', '？', '?', '!']);
    if !DIRECT.is_match(text) && !analyse {
        return None;
    }
    let mut choice = json!({"action":"task","language":"zh","foreground":true,"title":text,
        "readOnly":false,"write":false,"sourceIds":[]});
    if json_view(request) && ctx["hasTaskWindow"] == true {
        choice["relation"] = json!("followup");
    }
    Some(choice)
}

// A model decision alone must not cause disclosure of the user's screen.
// Require a reference in the current message, independent of history.
pub fn uses_foreground(message: &str, choice: &V) -> bool {
    if choice["foreground"] != true || !matches!(s(&choice["action"]), "task" | "computer") {
        return false;
    }
    static POINTER: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?ix)窗口|屏幕|画面|前台|选中|选区|眼前|正在看|当前|现在打开|刚才打开|我(?:正在)?打开的|
            该(?:网站|站点|页面|网页|报表|后台|应用|系统|店铺|控制台|仪表盘|看板|数据面板|浏览器|标签页|软件)|
            这(?:个|张|份|页|段|篇|款|家|里|是什么)|此页|此处|标签页|弹窗|对话框|對話框|螢幕|視窗|畫面|
            \b(window|screen|foreground|this|here|visible|selected|current|selection|on-?screen)\b|
            ウィンドウ|この|選択中|表示中|화면|창|이\s*(페이지|문서|내용)|
            \b(fenêtre|écran|cette|ce|sélection|fenster|bildschirm|dies\w*|markiert\w*|
                ventana|pantalla|est[ae]|seleccionad\w*|janela|tela|ess[ae]|selecionad\w*)\b"
        ).unwrap()
    });
    (POINTER.is_match(message) && !screen_excluded(message)) || page_request(message)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_requests_do_not_need_a_preexisting_card() {
        for text in [
            "看下这个页面，帮我分析下最近用量",
            "重新查看当前页面",
            "查看页面",
            "帮我看看这个窗口",
        ] {
            let choice = focus_decision(&json!({"message":text,"hasWindow":false})).unwrap();
            assert!(page_request(text), "{text}");
            assert!(uses_foreground(text, &choice), "{text}");
            assert!(focus_decision(&json!({"message":text,"private":true})).is_none());
        }
    }

    #[test]
    fn usage_and_console_clarifications_reuse_the_selected_worker() {
        for (question, detail) in [
            ("帮我分析下这个网站的console数据", "搜索数据"),
            (
                "帮我分析下最近用量",
                "token消耗，主要是不同apikey分别消耗了多少",
            ),
        ] {
            let mut d = Data::default();
            d.new_chat(false);
            let chat = d.active.clone();
            d.tasks.push(Task {
                id: "report".into(),
                chat: chat.clone(),
                computer: true,
                prompts: vec![question.into()],
                session: "original".into(),
                bound: Some(BoundWindow {
                    inspect: true,
                    target: Some(Default::default()),
                }),
                ..Default::default()
            });
            d.select_task(&chat, "report");
            d.msg(
                &chat,
                "assistant",
                "11 条任务，9 条已结束",
                "unrelated",
                "任务",
            );
            assert!(window_detail(detail), "{detail}");
            let mut choice = json!({"action":"computer","foreground":true,"relation":"followup"});
            assert!(keep_current(
                &d,
                &d.chats[0],
                &json!({"text":detail}),
                &mut choice
            ));
            assert_eq!(choice["action"], "continue");
            assert_eq!(choice["task"], "report");
            assert_eq!(choice["sourceIds"], json!([]));
        }
    }

    #[test]
    fn omitted_usage_subject_needs_a_matching_dashboard() {
        assert!(usage_dashboard("DeepSeek 开放平台 - Google Chrome"));
        assert!(!usage_dashboard("未命名 - 记事本"));
        for text in [
            "帮我分析下最近用量",
            "token消耗，主要是不同apikey分别消耗了多少",
            "分析一下近7天的 Token 用量",
            "帮我统计本月费用",
            "看看最近的调用次数",
        ] {
            assert!(usage_request(text), "{text}");
        }
        for text in [
            "告诉我怎么分析最近用量",
            "最近用量是指什么",
            "不要看我的屏幕",
            "帮我分析下最近用量，不要截图",
            "分析上面那段用量",
            "帮我分析下最近 Luna 的任务用量",
            "Codex 的任务进度",
            "请发给我 API Key",
        ] {
            assert!(!usage_request(text), "{text}");
        }
    }

    #[test]
    fn scope_is_not_blanket_approval() {
        for request in [
            "分析这个网站的搜索数据",
            "看看这个后台的流量趋势",
            "帮我分析一下这份报表的明细",
            "分析我正在打开的网站的搜索数据",
        ] {
            let d = focus_decision(&json!({"message":request, "hasWindow":true})).unwrap();
            assert_eq!(d["action"], "computer");
            assert!(uses_foreground(request, &d));
        }
        for request in [
            "怎么分析这个网站的console数据",
            "帮我分析这个网站的代码",
            "帮我分析这个网站：https://example.org",
            "别看当前窗口",
            "分析这个网站，写个PPT",
            "帮我分析下面的对话",
            "写一篇文章介绍这个网站",
            "搜索数据",
        ] {
            assert!(
                focus_decision(&json!({"message":request, "hasWindow":true})).is_none(),
                "{request}"
            );
        }
        assert!(!needs_pages("看这个网站，只看当前页面，不要翻页"));
        for request in [
            "分析这个网站的 Console，不要截图",
            "别看当前窗口",
            "不要读取我的屏幕",
            "Do not inspect this window",
        ] {
            assert!(focus_decision(&json!({"message":request, "hasWindow":true})).is_none());
            assert!(!uses_foreground(
                request,
                &json!({"action":"computer","foreground":true})
            ));
        }
        assert!(focus_decision(
            &json!({"message":"帮我分析这个网站的console数据", "hasWindow":true,"private":true})
        )
        .is_none());
    }

    #[tokio::test]
    #[ignore = "uses local Codex for routing synthetic prompts only, no window is captured"]
    async fn live_foreground_routing() {
        let (_tx, mut rx) = mpsc::unbounded_channel();
        for (text, action, focused) in [
            (
                "帮我分析一下屏幕上的这个报错是什么原因，给我三个解决办法",
                "task",
                true,
            ),
            ("帮我点一下当前窗口右上角的保存按钮", "computer", true),
            ("把当前窗口能看到的数据做成一份 Excel 文件", "task", true),
            ("怎么在 Windows 里切换前台窗口？", "task", false),
        ] {
            let mut ctx = context(&Data::default(), &Chat::default(), &[], "", text);
            ctx["hasWindow"] = json!(true);
            let decision = decide(None, &ctx, &mut rx).await.unwrap();
            assert_eq!(decision["action"], action, "{text} {decision}");
            assert_eq!(
                uses_foreground(text, &decision),
                focused,
                "{text} {decision}"
            );
            if action == "task" {
                assert_eq!(
                    decision["write"],
                    text.contains("Excel"),
                    "{text} {decision}"
                );
            } else {
                assert_eq!(decision["readOnly"], false);
            }
        }
    }

    #[test]
    fn short_wake_requests_read_only_the_window() {
        for text in [
            "帮我看看这个",
            "翻译当前窗口的英文。",
            "总结一下这个页面",
            "解释屏幕上的报错",
            "读一下我选中的内容",
        ] {
            let ctx = json!({"message":text, "history":[{"text":"上次的项目"}]});
            let choice = focus_decision(&ctx).unwrap();
            assert!(uses_foreground(text, &choice), "{text}");
            assert_eq!(choice["action"], "task");
            assert_eq!(choice["write"], false);
            assert_eq!(choice["sourceIds"], json!([]));
            assert!(focus_decision(&json!({"message":text, "private":true})).is_none());
        }
    }

    #[test]
    fn ordinary_requests_cannot_attach_a_window_from_history() {
        for text in [
            "你好",
            "把上面的回答做成PPT",
            "打开记事本",
            "分析 BTC",
            "查一下明天的天气",
        ] {
            assert!(focus_decision(&json!({"message":text})).is_none());
            assert!(!uses_foreground(
                text,
                &json!({"action":"task","foreground":true})
            ));
        }
        for text in [
            "不要看我的屏幕",
            "怎样读取当前窗口？",
            "翻译这段话：hello",
            "点击当前窗口的保存按钮",
        ] {
            assert!(focus_decision(&json!({"message":text})).is_none());
            assert!(!uses_foreground(text, &json!({"action":"task"})));
        }
        assert!(uses_foreground(
            "Click Save in this window",
            &json!({"action":"computer","foreground":true})
        ));
        assert!(!uses_foreground(
            "当前窗口",
            &json!({"action":"continue","foreground":true})
        ));
    }
}
