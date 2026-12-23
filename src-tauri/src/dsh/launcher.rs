use super::Role;
use crate::store::home;
use anyhow::{bail, ensure, Context, Result};
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Stdio,
};
use tokio::process::{Child, Command};

pub fn cli() -> Result<PathBuf> {
    if let Some(p) = env::var_os("LUNA_DSH_PATH") {
        let p = PathBuf::from(p);
        ensure!(
            p.is_absolute() && p.is_file(),
            "LUNA_DSH_PATH 必须指向有效的 DSH CLI 绝对路径"
        );
        return Ok(p);
    }
    let installed = PathBuf::from(env::var_os("LOCALAPPDATA").context("缺少 LOCALAPPDATA")?)
        .join(r"Programs\DeepSeek Harness\resources\runtime\cli\bin\dsh.cmd");
    if installed.is_file() {
        return Ok(installed);
    }
    if let Some(paths) = env::var_os("PATH") {
        for dir in env::split_paths(&paths).filter(|p| p.is_absolute()) {
            for name in ["dsh.exe", "dsh.cmd"] {
                let p = dir.join(name);
                if p.is_file() {
                    return Ok(p);
                }
            }
        }
    }
    bail!("未找到 DeepSeek Harness CLI。请安装 DSH 或设置 LUNA_DSH_PATH。")
}

pub fn physical(path: &str) -> Result<String> {
    let p = Path::new(path);
    ensure!(
        p.is_absolute() && p.is_dir(),
        "工作目录不可用，请重新选择项目"
    );
    let path = p.canonicalize()?.to_string_lossy().to_string();
    Ok(if let Some(unc) = path.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{unc}")
    } else {
        path.trim_start_matches(r"\\?\").to_string()
    })
}

pub fn folder(profile: &str, role: Role) -> Result<PathBuf> {
    let profile = uuid::Uuid::parse_str(profile)?.simple().to_string();
    Ok(home().join("harness").join(profile).join(role.name()))
}

pub fn config(role: Role) -> String {
    let mut y = include_str!("codimixa.yml").to_owned();
    y += &format!(
        "- id: permission\n  config:\n    defaultPreset: {}\n",
        role.mode()
    );
    if matches!(role, Role::Workspace | Role::ReadOnly) {
        y += include_str!("workspace.yml");
    } else {
        y += include_str!("isolated.yml");
    }
    if role == Role::Search {
        y += include_str!("search.yml")
    } else {
        y += "- id: tool-web\n  disabled: true\n"
    }
    y
}

// Never inherit unrelated API keys, proxy credentials or caller profile overrides.
// DSH's own shell executor scrubs secrets from the environment of model tools.
fn command(cli: &Path, role: Role, dir: &Path, cwd: &Path) -> Command {
    let mut cmd = Command::new(cli);
    cmd.env_clear();
    for var in [
        "SystemRoot",
        "WINDIR",
        "COMSPEC",
        "PATH",
        "PATHEXT",
        "USERPROFILE",
        "LOCALAPPDATA",
        "APPDATA",
        "HOMEDRIVE",
        "HOMEPATH",
        "USERNAME",
        "USERDOMAIN",
        "TEMP",
        "TMP",
        "OS",
        "SYSTEMDRIVE",
        "ProgramData",
        "ProgramFiles",
        "ProgramFiles(x86)",
        "ProgramW6432",
        "PROCESSOR_ARCHITECTURE",
        "NUMBER_OF_PROCESSORS",
        "ALLUSERSPROFILE",
        "PSModulePath",
        "CODIMIXA_API_KEY",
    ] {
        if let Some(value) = env::var_os(var) {
            cmd.env(var, value);
        }
    }
    if role == Role::Search {
        if let Some(k) = env::var_os("DEEPSEEK_API_KEY") {
            cmd.env("DEEPSEEK_API_KEY", k);
        }
    }
    cmd.current_dir(cwd)
        .env("DSH_HOME", dir)
        .env("DSH_PERMISSION_MODE", role.mode())
        .env("DO_NOT_TRACK", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .creation_flags(0x08000000)
        .kill_on_drop(true);
    cmd
}

pub struct Launch {
    pub child: Child,
    pub scratch: tempfile::TempDir,
    pub cli: PathBuf,
}

pub fn launch(role: Role, dir: Option<&Path>) -> Result<Launch> {
    let cli = cli()?;
    ensure!(
        env::var("CODIMIXA_API_KEY").is_ok_and(|v| !v.trim().is_empty()),
        "缺少 CODIMIXA_API_KEY，请配置环境变量后重启 Luna"
    );
    let transient = home().join("transient");
    fs::create_dir_all(&transient)?;
    let scratch = tempfile::Builder::new()
        .prefix("acp-")
        .tempdir_in(transient)?;
    let cwd = scratch.path();
    // Launch from an empty trusted directory. Never load a selected project's .env as configuration.
    let ephemeral = cwd.join("home");
    let dir = dir.unwrap_or(&ephemeral);
    fs::create_dir_all(dir)?;
    fs::create_dir(cwd.join("empty"))?;
    fs::write(cwd.join("luna.yml"), config(role))?;
    let child = command(&cli, role, dir, cwd)
        .args(["--profile", "acp", "--patch", "luna.yml"])
        .spawn()
        .context("无法启动 DSH CLI")?;
    Ok(Launch {
        child,
        scratch,
        cli,
    })
}

pub fn clean_transient() {
    // Only the single-instance primary process calls this, before opening any sessions.
    let root = home().join("transient");
    if let Ok(entries) = fs::read_dir(&root) {
        for item in entries.flatten() {
            if item.file_name().to_string_lossy().starts_with("acp-")
                && item.file_type().is_ok_and(|k| k.is_dir())
                && item.path().parent() == Some(&root)
            {
                let _ = fs::remove_dir_all(item.path());
            }
        }
    }
}
