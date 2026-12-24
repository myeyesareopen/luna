//! Resolve the router's references against the same pre-submit chat snapshot.
//! Only previews go to the router. A new worker receives the selected originals.
use super::*;

fn recent(c: &Chat) -> &[Message] {
    let start = c.through.max(c.messages.len().saturating_sub(12));
    c.messages.get(start..).unwrap_or_default()
}

pub(super) fn previews(c: &Chat) -> Vec<V> {
    recent(c)
        .iter()
        .enumerate()
        .map(|(i, m)| json!({"id":i+1, "role":m.role, "tag":m.tag, "text":clip(&m.text,550)}))
        .collect()
}

fn is_material(m: &Message) -> bool {
    matches!(m.role.as_str(), "user" | "assistant")
        && !m.text.trim().is_empty()
        && !matches!(
            m.tag.as_str(),
            "新任务"
                | "继续任务"
                | "查询中"
                | "电脑操作"
                | "提示"
                | "个人记忆"
                | "项目记忆"
                | "记忆"
        )
}

// A direct reference is still useful if the router omits sourceIds.
// Avoid treating quantities like "10 页以上" as pointers.
fn refers_to_chat(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    [
        "以上内容",
        "以上的内容",
        "以上数据",
        "以上分析",
        "以上对话",
        "上述",
        "上文",
        "前文",
        "上一轮",
        "上轮对话",
        "上一条",
        "上条回复",
        "刚才的分析",
        "刚才的回答",
        "刚才的内容",
        "上面的内容",
        "上面的数据",
        "上面的分析",
        "上面那段",
        "the above",
        "previous answer",
        "previous response",
    ]
    .iter()
    .any(|word| lower.contains(word))
}

fn source_ids(decision: &V) -> &[V] {
    decision["sourceIds"].as_array().map_or(&[], Vec::as_slice)
}

fn fallback(decision: &V, text: &str) -> bool {
    if text.contains('\n') || !source_ids(decision).is_empty() {
        return false;
    }
    // Explicit modes bypass the router. Keep the existing shorthand there.
    refers_to_chat(text)
        || decision.get("sourceIds").is_none()
            && [
                "刚才",
                "之前",
                "前面",
                "上面",
                "这个方案",
                "按你",
                "按此",
                "按那个",
                "照着",
            ]
            .iter()
            .any(|w| text.contains(w))
}

pub(super) fn uses_last_answer(c: &Chat, decision: &V, text: &str) -> bool {
    let history = recent(c);
    history.last().is_some_and(|m| m.role == "assistant")
        && (source_ids(decision).contains(&json!(history.len())) || fallback(decision, text))
}

pub fn task_material(c: &Chat, decision: &V, text: &str) -> Result<Option<V>, &'static str> {
    if c.private {
        return Ok(None);
    }
    let history = recent(c);
    let ids = source_ids(decision);
    if ids.is_empty() && !fallback(decision, text) {
        return Ok(None);
    }
    // Pair only the latest question and answer. Other tasks can finish in
    // between, so never copy a range of unselected replies.
    let question = history.iter().rposition(|m| m.role == "user");
    let answer = history
        .len()
        .checked_sub(1)
        .filter(|&i| history[i].role == "assistant");
    let pair = ids.is_empty()
        || ids.len() == 1
            && (uses_last_answer(c, decision, text)
                || refers_to_chat(text) && question.is_some_and(|i| ids[0] == i + 1));
    let mut material = json!({});
    if ids.contains(&json!(0)) && !c.summary.is_empty() {
        material["earlierSummary"] = json!(c.summary);
    }
    let mut messages = vec![];
    for (i, m) in history.iter().enumerate() {
        let selected =
            ids.contains(&json!(i + 1)) || pair && (Some(i) == question || Some(i) == answer);
        if !selected || !is_material(m) {
            continue;
        }
        let mut item = json!({"role":m.role, "text":m.text});
        if i + 1 == history.len() && m.role == "assistant" && !c.pending_details.is_empty() {
            item["details"] = json!(c.pending_details);
        }
        messages.push(item);
    }
    if !messages.is_empty() {
        material["messages"] = V::Array(messages);
    }
    if material == json!({}) {
        return Err("当前对话里找不到要引用的内容，请把原文发给我。");
    }
    // Keep tables, charts and their citations intact. Never silently cut a
    // source in the middle to fit the task input budget.
    if material.to_string().len() > 90_000 {
        return Err("引用的内容太长，请指定要处理的部分。");
    }
    Ok(Some(material))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn example() -> Data {
        let mut d = Data::default();
        d.new_chat(false);
        let id = d.active.clone();
        d.msg(&id, "user", "无关旧话题", "", "");
        d.msg(&id, "assistant", "旧结果", "old", "旧项目");
        d.msg(&id, "user", "面向新员工，沿用这份入职清单", "", "");
        d.msg(&id, "assistant", "我来整理。", "t", "新任务");
        d.report(
            &id,
            "清单正文\n【详情】\n[附表](<C:/入职.xlsx>)",
            "t",
            "项目",
        );
        d
    }

    #[test]
    fn selected_originals_are_ordered_and_include_details_but_not_notices() {
        let d = example();
        let chat = &d.chats[0];
        let decision = json!({"sourceIds":[5,4,3,5]});
        let data = task_material(chat, &decision, "Make slides")
            .unwrap()
            .unwrap();
        let messages = data["messages"].as_array().unwrap();
        assert_eq!(messages.len(), 2);
        assert_eq!(messages[0]["text"], chat.messages[2].text);
        assert_eq!(messages[1]["text"], chat.messages[4].text);
        assert_eq!(messages[1]["details"], "[附表](<C:/入职.xlsx>)");
        assert!(!data.to_string().contains("旧"));
    }

    #[test]
    fn independent_requests_and_forgotten_or_private_history_stay_isolated() {
        let mut d = example();
        let request = "总结上一轮对话";
        for text in ["写一份 10 页以上的演示文稿", "下午三点之前写份报告"] {
            assert!(task_material(&d.chats[0], &json!({"sourceIds":[]}), text)
                .unwrap()
                .is_none());
        }
        d.forget_context();
        assert!(task_material(&d.chats[0], &json!({}), request).is_err());
        d.msg(&d.active.clone(), "assistant", "新回复", "", "");
        let data = task_material(&d.chats[0], &json!({}), request)
            .unwrap()
            .unwrap();
        assert_eq!(
            data["messages"],
            json!([{"role":"assistant","text":"新回复"}])
        );
        d.chats[0].private = true;
        assert!(
            task_material(&d.chats[0], &json!({"sourceIds":[1]}), request)
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn summary_and_nonadjacent_material_are_opt_in() {
        let mut d = example();
        d.chats[0].summary = "之前决定用中文".into();
        let chat = &d.chats[0];
        let selected = task_material(chat, &json!({"sourceIds":[0,1,3]}), "合并两项要求")
            .unwrap()
            .unwrap();
        assert_eq!(selected["earlierSummary"], chat.summary);
        assert_eq!(selected["messages"].as_array().unwrap().len(), 2);
        assert!(!selected.to_string().contains("附表"));
        let last = task_material(chat, &json!({}), "按上述清单做表格")
            .unwrap()
            .unwrap();
        assert!(last.get("earlierSummary").is_none());
    }

    #[test]
    fn a_background_completion_does_not_replace_selected_material() {
        let mut d = example();
        d.report(&d.active.clone(), "无关文件", "other", "其他项目");
        let data = task_material(
            &d.chats[0],
            &json!({"sourceIds":[3,5]}),
            "把以上内容做成PPT",
        )
        .unwrap()
        .unwrap();
        assert!(data.to_string().contains("清单正文"));
        assert!(!data.to_string().contains("无关文件"));
    }

    #[test]
    fn oversized_material_is_never_silently_truncated() {
        let mut d = example();
        d.chats[0].messages.last_mut().unwrap().text = "表".repeat(31_000);
        assert!(task_material(&d.chats[0], &json!({}), "把以上内容做成PPT").is_err());
    }
}
