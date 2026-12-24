//! Resolve only a window name supplied as a direct answer to Luna's question.
//! No window list, title or pixels leave this process during matching.
use super::*;

#[derive(Debug, PartialEq, Eq)]
pub enum NamedWindow {
    Missing,
    Ambiguous,
    Found(Target),
}

fn normalize(value: &str) -> String {
    value
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

fn rank(t: &Target, name: &str) -> u8 {
    let title = normalize(&t.title);
    let app = normalize(&t.app);
    if title == name || app == name || app.strip_suffix(".exe") == Some(name) {
        2
    } else if name.chars().count() >= 2
        && title.match_indices(name).any(|(start, _)| {
            let before = title[..start].chars().next_back();
            let after = title[start + name.len()..].chars().next();
            let word = |c: char| c.is_alphanumeric() || c == '_';
            !before.is_some_and(word) && !after.is_some_and(word)
        })
    {
        1
    } else {
        0
    }
}

fn choose(name: &str, candidates: impl Iterator<Item = Target>) -> NamedWindow {
    let name = normalize(name);
    let mut best = 0;
    let mut result = NamedWindow::Missing;
    if name.is_empty() {
        return result;
    }
    for candidate in candidates {
        let score = rank(&candidate, &name);
        if score > best {
            result = NamedWindow::Found(candidate);
            best = score;
        } else if score > 0 && score == best {
            result = NamedWindow::Ambiguous;
        }
    }
    result
}

impl Target {
    pub fn named(name: &str) -> NamedWindow {
        unsafe extern "system" fn collect(hwnd: HWND, data: LPARAM) -> i32 {
            // EnumWindows calls back synchronously on this thread.
            if IsWindowVisible(hwnd) != 0
                && IsIconic(hwnd) == 0
                && GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW == 0
                && GetWindowTextLengthW(hwnd) > 0
            {
                (*(data as *mut Vec<HWND>)).push(hwnd);
            }
            1
        }
        let mut handles = Vec::<HWND>::new();
        if unsafe { EnumWindows(Some(collect), &mut handles as *mut _ as LPARAM) } == 0 {
            return NamedWindow::Missing;
        }
        choose(name, handles.into_iter().filter_map(Self::identify))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn app(title: &str) -> Target {
        Target {
            title: title.into(),
            app: "DeepSeek Harness.exe".into(),
            ..Default::default()
        }
    }

    #[test]
    fn resolves_only_a_unique_user_named_window() {
        let first = app("搜索OpenAI并返回原始JSON — DeepSeek Harness");
        let second = app("其他会话 — DeepSeek Harness");
        let other = Target {
            app: "chrome.exe".into(),
            title: "DeepSeek Harness 文档".into(),
            ..Default::default()
        };
        let matches = |name, apps: Vec<Target>| choose(name, apps.into_iter());
        assert_eq!(
            matches("deepseek  HARNESS", vec![first.clone(), other]),
            NamedWindow::Found(first.clone())
        );
        assert_eq!(
            matches("deepseek harness", vec![first.clone(), second.clone()]),
            NamedWindow::Ambiguous
        );
        assert_eq!(
            matches(&first.title, vec![first.clone(), second]),
            NamedWindow::Found(first.clone())
        );
        assert_eq!(matches("seek", vec![first.clone()]), NamedWindow::Missing);
        assert_eq!(matches("deepseek harness", vec![]), NamedWindow::Missing);
        assert_eq!(
            matches("DeepSeek Harness.exe", vec![first.clone()]),
            NamedWindow::Found(first)
        );
    }

    #[test]
    #[ignore = "checks only the identity of the explicitly named local test window"]
    fn live_window_name() {
        let name = std::env::var("LUNA_TEST_WINDOW_NAME").unwrap();
        let NamedWindow::Found(target) = Target::named(&name) else {
            panic!("no unique local window")
        };
        target.verify().unwrap();
        assert!(rank(&target, &normalize(&name)) > 0);
    }
}
