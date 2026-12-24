use anyhow::{ensure, Context, Result};
use std::{
    env,
    path::{Path, PathBuf},
    process::Stdio,
};
use tokio::process::{Child, Command};

const RUNTIME: &str = env!("LUNA_CODEX_DIR");

pub(super) fn resource(dir: &Path, name: &str) -> PathBuf {
    let mut path = dir.join(name);
    // Only Cargo targets may use the checkout. Never use a global executable.
    if !path.exists() {
        let target = if dir.ends_with("deps") {
            dir.parent().unwrap_or(dir)
        } else {
            dir
        };
        if target.ends_with("src-tauri/target/release")
            || target.ends_with("src-tauri/target/debug")
        {
            if let Some(repo) = target.ancestors().nth(3) {
                path = repo.join(name);
            }
        }
    }
    path
}

fn runtime(dir: &Path) -> Result<PathBuf> {
    let path = resource(dir, RUNTIME);
    ensure!(
        [
            "bin/codex.exe",
            "bin/codex-code-mode-host.exe",
            "codex-resources/codex-command-runner.exe",
            "codex-resources/codex-windows-sandbox-setup.exe",
            "codex-path/rg.exe",
            "codex-package.json",
            "manifest.json"
        ]
        .iter()
        .all(|n| path.join(n).is_file()),
        "内置 Codex CLI 不完整，请重新安装 Luna"
    );
    Ok(path)
}

fn command() -> Result<Command> {
    let exe = env::current_exe()?;
    let bin = runtime(exe.parent().context("找不到 Luna 安装目录")?)?;
    let dir = crate::store::home().join("runtime");
    std::fs::create_dir_all(&dir)?;
    let mut cmd = Command::new(bin.join("bin/codex.exe"));
    // Let the CLI read its own saved login. Don't inherit the parent agent's
    // session, launcher, API credentials or alternate service endpoints.
    for (name, _) in env::vars_os() {
        let key = name.to_string_lossy().to_ascii_uppercase();
        if key.starts_with("CODEX_") && key != "CODEX_HOME"
            || key.starts_with("OPENAI_")
            || key.ends_with("_API_KEY")
        {
            cmd.env_remove(name);
        }
    }
    let path = env::var_os("PATH").unwrap_or_default();
    let path = env::join_paths(
        [bin.join("bin"), bin.join("codex-path")]
            .into_iter()
            .chain(env::split_paths(&path)),
    )?;
    cmd.env("PATH", path)
        .current_dir(dir)
        .creation_flags(0x08000000)
        .kill_on_drop(true);
    Ok(cmd)
}

pub async fn login() -> Result<()> {
    use std::time::Duration;
    let mut child = command()?
        .arg("login")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .context("无法启动 Codex 登录")?;
    let status = tokio::time::timeout(Duration::from_secs(180), child.wait())
        .await
        .context("登录超时，请重试")??;
    ensure!(status.success(), "未完成 Codex 登录，请重试");
    Ok(())
}

pub fn launch() -> Result<(Child, tempfile::TempDir)> {
    let mut cmd = command()?;
    // Windows sandbox preparation can stall on a large shared TEMP tree.
    // Keep each app-server's temporary files scoped to that job.
    let temp = tempfile::Builder::new()
        .prefix("job-")
        .tempdir_in(crate::store::home().join("runtime"))?;
    let child = cmd
        .env("TEMP", temp.path())
        .env("TMP", temp.path())
        .env("TMPDIR", temp.path())
        .args(["app-server", "--listen", "stdio://"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .context("无法启动内置 Codex CLI")?;
    Ok((child, temp))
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
