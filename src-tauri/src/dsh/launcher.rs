use super::Role;
use crate::store::home;
use anyhow::{ensure, Context, Result};
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Stdio,
};
use tokio::process::{Child, Command};

const RUNTIME: &str = env!("LUNA_DSH_DIR");
const ENTRY: &str = "node_modules/@deepseek-ai/dsh/lib/bin.js";

pub struct Cli {
    pub program: PathBuf,
    pub entry: Option<PathBuf>,
}

impl Cli {
    fn bundled(dir: &Path) -> Result<Self> {
        let root = dir.join(RUNTIME);
        let program = root.join("node.exe");
        let entry = root.join(ENTRY);
        ensure!(
            program.is_file() && entry.is_file() && root.join("manifest.json").is_file(),
            "Luna 内置的 DSH 运行环境不完整，请重新安装 Luna。"
        );
        Ok(Self {
            program,
            entry: Some(entry),
        })
    }

    fn locate() -> Result<Self> {
        if let Some(p) = env::var_os("LUNA_DSH_PATH").filter(|p| !p.is_empty()) {
            let program = PathBuf::from(p);
            ensure!(
                program.is_absolute() && program.is_file(),
                "LUNA_DSH_PATH 必须指向有效的 DSH CLI 绝对路径"
            );
            return Ok(Self {
                program,
                entry: None,
            });
        }
        let exe = env::current_exe()?;
        let dir = exe.parent().context("找不到 Luna 安装目录")?;
        if dir.join("dsh-runtime").exists() {
            return Self::bundled(dir);
        }
        // Only Cargo's standard output directories use the source tree's copy.
        let target = if dir.ends_with("deps") {
            dir.parent().unwrap_or(dir)
        } else {
            dir
        };
        if target.ends_with("src-tauri/target/release")
            || target.ends_with("src-tauri/target/debug")
        {
            if let Some(repo) = target.ancestors().nth(3) {
                return Self::bundled(repo);
            }
        }
        Self::bundled(dir)
    }

    pub fn args(&self, profile: &str) -> Vec<String> {
        let mut args = Vec::new();
        if let Some(entry) = &self.entry {
            args.push(entry.to_string_lossy().into_owned());
        }
        args.extend(["--profile".to_string(), profile.to_string()]);
        args
    }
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
fn command(cli: &Cli, role: Role, dir: &Path, cwd: &Path) -> Command {
    let mut cmd = Command::new(&cli.program);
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
    ] {
        if let Some(value) = env::var_os(var) {
            cmd.env(var, value);
        }
    }
    if cli.entry.is_some() {
        let path = env::var_os("PATH").unwrap_or_default();
        let dirs = cli
            .program
            .parent()
            .into_iter()
            .map(Path::to_path_buf)
            .chain(env::split_paths(&path));
        if let Ok(value) = env::join_paths(dirs) {
            cmd.env("PATH", value);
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
    pub cli: Cli,
    pub gateway_key: String,
}

pub fn launch(role: Role, dir: Option<&Path>) -> Result<Launch> {
    let cli = Cli::locate()?;
    let gateway_key = crate::store::gateway_key()?;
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
        .env("CODIMIXA_API_KEY", &gateway_key)
        .args(cli.args("acp"))
        .args(["--patch", "luna.yml"])
        .spawn()
        .context("无法启动 DSH CLI")?;
    Ok(Launch {
        child,
        scratch,
        cli,
        gateway_key,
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn both_profiles_use_the_same_private_runtime() {
        let dir = tempfile::Builder::new()
            .prefix("Luna 安装 ")
            .tempdir()
            .unwrap();
        let root = dir.path().join(RUNTIME);
        let entry = root.join(ENTRY);
        fs::create_dir_all(entry.parent().unwrap()).unwrap();
        fs::write(&entry, "").unwrap();
        fs::write(root.join("node.exe"), "").unwrap();
        assert!(Cli::bundled(dir.path()).is_err());
        fs::write(root.join("manifest.json"), "{}").unwrap();
        let cli = Cli::bundled(dir.path()).unwrap();
        assert_eq!(cli.program, root.join("node.exe"));
        for profile in ["acp", "cua-mcp"] {
            assert_eq!(
                cli.args(profile),
                [entry.to_str().unwrap(), "--profile", profile]
            );
        }
    }
}
