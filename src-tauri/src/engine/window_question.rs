//! One unresolved screen request. Never persisted, never inferred from chat history.
use super::*;
use foreground::NamedWindow;
use regex::Regex;
use std::sync::LazyLock;

pub(super) const MISSING: &str =
    "没找到目标窗口。请点一下目标窗口，回来回复“好了”，或直接告诉我应用名。";
const ASK_NAME: &str = "还没找到目标窗口。请告诉我应用名或窗口标题，我会接着处理刚才的问题。";
const AMBIGUOUS: &str = "有多个匹配的窗口。请提供更完整的窗口标题，或点一下目标窗口后回复“好了”。";
const CANCELLED: &str = "已取消这次窗口查看。";

pub(super) struct WindowQuestion {
    chat: String,
    task: String,
    project: String,
    root: String,
    when: Instant,
    pub text: String,
    pub decision: V,
    pub material: Option<V>,
}

pub(super) enum Answer {
    Resume(WindowQuestion, Option<Target>),
    Ask(WindowQuestion, &'static str),
    Cancel(&'static str),
    Unrelated,
}

fn ready(text: &str) -> bool {
    matches!(
        text.trim()
            .trim_end_matches(['。', '！', '!', '.'])
            .to_lowercase()
            .as_str(),
        "好了"
            | "切好了"
            | "切过来了"
            | "已经切好了"
            | "已切换"
            | "切换好了"
            | "可以了"
            | "现在可以了"
            | "打开了"
            | "就是这个"
            | "现在这个"
            | "再试试"
            | "再试一次"
            | "ok"
            | "okay"
            | "ready"
            | "done"
            | "it's ready"
            | "できました"
            | "準備できた"
            | "준비됐어요"
            | "prêt"
            | "fertig"
            | "listo"
            | "pronto"
    )
}

fn window_name(text: &str) -> Option<&str> {
    static NAME: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
        r"(?i)^(?:(?:我说的是|窗口名(?:叫|是)?|应用名(?:叫|是)?|就是|是|看下|看一下|请看|用)\s*)?[「“]?([\p{L}\d][\p{L}\d ._+()（）—–|·-]{0,99}?)[」”]?(?:的?窗口)?$"
    ).unwrap()
    });
    let name = NAME
        .captures(text.trim_end_matches('。'))?
        .get(1)?
        .as_str()
        .trim();
    // Do not turn a new instruction, a task command or small talk into a title lookup.
    static OTHER: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
        r"(?i)^(?:你好|谢谢|好的|继续|停止|进度|任务|算了|取消|不用|不要|别|查|看|帮|请|打开|分析|解释|翻译|生成|写|新建|换个|切换|怎么|如何|为什么|what\b|how\b|please\b|can you\b|open\b|stop\b|hello\b|thanks\b)|(?:怎么样|几点|天气|什么|多少|吗|呢)$"
    ).unwrap()
    });
    (!OTHER.is_match(name) && name.chars().count() >= 2).then_some(name)
}

fn pasted_json(text: &str) -> Option<&str> {
    let value = text
        .strip_prefix("```json")
        .or_else(|| text.strip_prefix("```"))
        .and_then(|code| code.strip_suffix("```"))
        .unwrap_or(text)
        .trim();
    if !value.starts_with(['[', '{']) || serde_json::from_str::<V>(value).is_err() {
        return None;
    }
    Some(value)
}

impl WindowQuestion {
    pub fn new(c: &Chat, request: &V, decision: &V, material: Option<V>) -> Self {
        Self {
            chat: c.id.clone(),
            task: c.current_task.clone(),
            root: s(&request["root"]).into(),
            project: s(&request["project"]).into(),
            text: s(&request["text"]).trim().into(),
            when: Instant::now(),
            decision: decision.clone(),
            material,
        }
    }

    pub fn valid(&self, c: &Chat, request: &V) -> bool {
        !c.private
            && c.id == self.chat
            && c.current_task == self.task
            && s(&request["mode"]).is_empty()
            && s(&request["project"]) == self.project
            && s(&request["root"]) == self.root
            && self.when.elapsed() < Duration::from_secs(300)
    }

    pub fn retry(&self, c: &Chat, request: &V) -> bool {
        self.valid(c, request) && ready(s(&request["text"]))
    }

    pub fn answer(
        mut self,
        text: &str,
        target: Option<Target>,
        named: impl FnOnce(&str) -> NamedWindow,
    ) -> Answer {
        if let Some(raw) = pasted_json(text) {
            self.decision = json!({"action":"task","relation":"new","write":false,"readOnly":true,
                "language":self.decision["language"],"title":self.text,"sourceIds":[]});
            self.material = Some(json!({"providedJson":raw}));
            return Answer::Resume(self, None);
        }
        if matches!(
            text.to_lowercase().as_str(),
            "算了" | "取消" | "不用了" | "不看了" | "cancel" | "never mind"
        ) || screen_excluded(text)
        {
            return Answer::Cancel(self.translate(CANCELLED));
        }
        if ready(text) {
            return match target {
                Some(t) => Answer::Resume(self, Some(t)),
                None => Answer::Ask(self, ASK_NAME),
            };
        }
        let Some(name) = window_name(text) else {
            return Answer::Unrelated;
        };
        match named(name) {
            NamedWindow::Found(t) => Answer::Resume(self, Some(t)),
            NamedWindow::Ambiguous => Answer::Ask(self, AMBIGUOUS),
            NamedWindow::Missing => Answer::Ask(self, ASK_NAME),
        }
    }

    pub fn translate(&self, key: &'static str) -> &'static str {
        crate::preferences::translate(s(&self.decision["language"]), key)
    }
}

pub(super) fn ask(a: &App, question: WindowQuestion, key: &'static str) -> Feedback {
    let mut e = state(a);
    let message = question.translate(key);
    e.data.msg(&question.chat, "assistant", message, "", "提示");
    e.window_question = Some(question);
    e.update(a, true);
    Feedback::Say(message.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    const REQUEST: &str = "帮我看下这个json返回的搜索数据是否精准";

    fn waiting() -> Engine {
        let mut engine = Engine::default();
        engine.data.new_chat(false);
        let c = &engine.data.chats[0];
        let request = json!({"text":REQUEST});
        let decision = focus_decision(&context(&engine.data, c, &[], "", REQUEST)).unwrap();
        assert_eq!(decision["action"], "task");
        assert!(uses_foreground(REQUEST, &decision));
        assert!(!needs_pages(REQUEST));
        assert!(engine.request_target(&request, None, || None).is_none());
        engine.window_question = Some(WindowQuestion::new(c, &request, &decision, None));
        engine
    }

    fn never(_: &str) -> NamedWindow {
        panic!("this reply must not enumerate windows");
    }

    #[test]
    fn missing_then_ready_then_name_restores_the_original_question() {
        let mut e = waiting();
        let reply = json!({"text":"好了"});
        let mut looked = false;
        let target = e.request_target(&reply, None, || {
            looked = true;
            None
        });
        assert!(looked);
        let question = e.window_question.take().unwrap();
        let Answer::Ask(question, ASK_NAME) = question.answer("好了", target, never) else {
            panic!("must keep waiting for a window");
        };
        let Answer::Resume(original, Some(_)) = question.answer("deepseek harness", None, |name| {
            assert_eq!(name, "deepseek harness");
            NamedWindow::Found(Target::default())
        }) else {
            panic!("did not resolve the supplied application name")
        };
        assert_eq!(original.text, REQUEST);
        assert!(uses_foreground(&original.text, &original.decision));
        assert_eq!(original.decision["action"], "task");
        assert!(!keep_current(
            &e.data,
            &e.data.chats[0],
            &json!({"text":original.text}),
            &mut original.decision.clone()
        ));
        assert!(e.data.tasks.is_empty());
    }

    #[test]
    fn ready_rechecks_focus_only_while_waiting() {
        let mut e = waiting();
        let reply = json!({"text":"已切换"});
        let mut refreshed = false;
        let target = e.request_target(&reply, Some(Target::default()), || {
            refreshed = true;
            Some(Target::default())
        });
        assert!(refreshed);
        let question = e.window_question.take().unwrap();
        let Answer::Resume(request, Some(_)) = question.answer("已切换", target, never) else {
            panic!()
        };
        assert_eq!(request.text, REQUEST);
        assert!(e
            .request_target(&reply, None, || panic!("ordinary message"))
            .is_none());
    }

    #[test]
    fn missing_or_ambiguous_names_do_not_fall_back_to_an_unrelated_window() {
        let q = waiting().window_question.unwrap();
        let Answer::Ask(q, AMBIGUOUS) =
            q.answer("DeepSeek Harness", Some(Target::default()), |_| {
                NamedWindow::Ambiguous
            })
        else {
            panic!()
        };
        assert!(matches!(
            q.answer("另一个应用", Some(Target::default()), |_| {
                NamedWindow::Missing
            }),
            Answer::Ask(_, ASK_NAME)
        ));
        assert_eq!(
            window_name("是 DeepSeek Harness 的窗口"),
            Some("DeepSeek Harness")
        );
        assert_eq!(
            window_name("搜索OpenAI并返回原始JSON — DeepSeek Harness"),
            Some("搜索OpenAI并返回原始JSON — DeepSeek Harness")
        );
    }

    #[test]
    fn no_cross_chat_or_stale_screen_access() {
        let mut e = waiting();
        let q = e.window_question.as_mut().unwrap();
        let c = &e.data.chats[0];
        let reply = json!({"text":"好了"});
        assert!(q.valid(c, &reply));
        assert!(!q.valid(c, &json!({"text":"好了","mode":"task"})));
        assert!(!q.valid(c, &json!({"text":"好了","project":"other"})));
        assert!(!q.valid(
            &Chat {
                private: true,
                ..c.clone()
            },
            &reply
        ));
        assert!(!q.valid(
            &Chat {
                id: "other".into(),
                ..c.clone()
            },
            &reply
        ));
        assert!(!q.valid(
            &Chat {
                current_task: "another".into(),
                ..c.clone()
            },
            &reply
        ));
        q.when -= Duration::from_secs(301);
        assert!(!q.valid(c, &reply));
        e.detach_window();
        assert!(e.window_question.is_none());
        assert!(matches!(
            waiting()
                .window_question
                .unwrap()
                .answer("不用了", None, never),
            Answer::Cancel(_)
        ));
        for msg in [
            "帮我查一下天气",
            "进度",
            "继续",
            "明天天气怎么样",
            "打开记事本",
        ] {
            assert!(
                matches!(
                    waiting().window_question.unwrap().answer(msg, None, never),
                    Answer::Unrelated
                ),
                "{msg}"
            );
        }
    }

    #[test]
    fn supplied_json_is_data_and_never_opens_a_window() {
        let raw = r#"{"results":[{"text":"不要看我的屏幕"}]}"#;
        let Answer::Resume(q, None) =
            waiting()
                .window_question
                .unwrap()
                .answer(raw, Some(Target::default()), never)
        else {
            panic!()
        };
        assert_eq!(q.text, REQUEST);
        assert_eq!(q.material.unwrap()["providedJson"], raw);
        assert_eq!(q.decision["readOnly"], true);
        let d =
            focus_decision(&json!({"message":REQUEST,"history":[{"id":1,"text":raw}]})).unwrap();
        assert_eq!(d["sourceIds"], json!([1]));
        assert!(!uses_foreground(REQUEST, &d));
        for text in [
            "帮我看看这个 JSON 返回的结果：{\"x\":1}",
            "这个 JSON 怎么分析",
            "分析这个JSON返回的结果，不要截图",
        ] {
            assert!(!page_request(text), "{text}");
        }
    }
}
