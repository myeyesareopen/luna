use anyhow::{ensure, Context, Result};
use serde::Serialize;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{LazyLock, Mutex},
};
use tauri::{AppHandle as App, Emitter, Manager};
use winreg::{enums::HKEY_CURRENT_USER, RegKey};

const KEY: &str = r"Software\Luna\Preferences";
// Column order in src/messages.json. The Chinese source string is the key.
pub const LANGS: [&str; 8] = ["en", "ja", "ko", "fr", "de", "es", "pt", "zh"];
static STRINGS: LazyLock<HashMap<String, [String; 7]>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../src/messages.json")).expect("invalid translations")
});

pub fn translate<'a>(lang: &str, key: &'a str) -> &'a str {
    LANGS
        .iter()
        .position(|&id| id == lang)
        .and_then(|i| STRINGS.get(key)?.get(i))
        .map_or(key, String::as_str)
}

fn system_language(id: u16) -> &'static str {
    match id & 0x3ff {
        0x04 => "zh",
        0x11 => "ja",
        0x12 => "ko",
        0x0c => "fr",
        0x07 => "de",
        0x0a => "es",
        0x16 => "pt",
        _ => "en",
    }
}

#[derive(Clone, Serialize)]
pub struct Settings {
    pub language: String,
    pub locale: String,
    pub workspace: PathBuf,
}
pub type Shared = Mutex<Settings>;

fn effective(lang: &str) -> String {
    if LANGS.contains(&lang) {
        lang.to_owned()
    } else {
        system_language(unsafe { windows_sys::Win32::Globalization::GetUserDefaultUILanguage() })
            .to_owned()
    }
}

pub fn load(app: &App) -> Result<Settings> {
    let registry = RegKey::predef(HKEY_CURRENT_USER).open_subkey(KEY).ok();
    let value = |name: &str| registry.as_ref()?.get_value::<String, _>(name).ok();
    let language = value("Language")
        .filter(|s| LANGS.contains(&s.as_str()))
        .unwrap_or_else(|| "auto".into());
    let workspace = value("Workspace")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or(app.path().document_dir()?.join(r"Luna\Projects"));
    Ok(Settings {
        locale: effective(&language),
        language,
        workspace,
    })
}

pub fn current(app: &App) -> Settings {
    app.state::<Shared>()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
}

fn validate_workspace(path: &Path) -> Result<PathBuf> {
    ensure!(path.is_absolute(), "请输入绝对路径");
    std::fs::create_dir_all(path).context("无法创建工作目录")?;
    let dir = crate::codex::physical(&path.to_string_lossy())?;
    tempfile::NamedTempFile::new_in(&dir).context("工作目录不可写")?;
    Ok(dir.into())
}

pub fn set(app: &App, field: &str, value: &str) -> Result<()> {
    let key = RegKey::predef(HKEY_CURRENT_USER).create_subkey(KEY)?.0;
    let shared = app.state::<Shared>();
    let mut prefs = shared.lock().unwrap_or_else(|e| e.into_inner());
    match field {
        "language" => {
            ensure!(value == "auto" || LANGS.contains(&value), "不支持的语言");
            key.set_value("Language", &value)?;
            prefs.language = value.into();
            prefs.locale = effective(value);
        }
        "workspace" => {
            let path = validate_workspace(Path::new(value))?;
            key.set_value("Workspace", &path.to_string_lossy().as_ref())?;
            prefs.workspace = path;
        }
        _ => anyhow::bail!("未知设置"),
    }
    let lang = prefs.locale.clone();
    drop(prefs);
    app.emit("luna-update", ())?;
    if field == "language" {
        crate::localize_tray(app, &lang)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn regional_variants_and_fallback() {
        for (id, lang) in [
            (0x0404, "zh"),
            (0x0804, "zh"),
            (0x0409, "en"),
            (0x0411, "ja"),
            (0x0412, "ko"),
            (0x0c0c, "fr"),
            (0x0407, "de"),
            (0x080a, "es"),
            (0x0816, "pt"),
            (0x0410, "en"),
        ] {
            assert_eq!(system_language(id), lang);
        }
        for lang in LANGS {
            assert_eq!(effective(lang), lang);
            assert!(!translate(lang, "对话、任务与设置").is_empty());
        }
    }

    #[test]
    fn workspace_preserves_existing_files_and_rejects_bad_paths() {
        let temp = tempfile::tempdir().unwrap();
        let base = temp.path().join("项目 folder");
        let root = validate_workspace(&base).unwrap();
        let keep = root.join("keep.txt");
        std::fs::write(&keep, "ok").unwrap();
        assert!(validate_workspace(&keep).is_err());
        assert!(validate_workspace(Path::new("relative")).is_err());
        assert!(validate_workspace(&base).is_ok());
        let project = crate::router::create_project(&root, "sample", false).unwrap();
        assert_eq!(Path::new(&project.roots[0]).parent(), Some(root.as_path()));
        assert_eq!(std::fs::read_to_string(keep).unwrap(), "ok");
    }
}
