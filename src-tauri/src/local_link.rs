//! Treat file destinations in model output as untrusted until the user clicks.
use anyhow::{ensure, Context, Result};
use std::path::{Component, Path, Prefix};
use tauri_plugin_opener::OpenerExt;

const INVALID: &str = "仅支持本机绝对路径。";
const MISSING: &str = "无法访问文件，请检查它是否已移动或删除。";
const FAILED: &str = "无法打开，请检查文件关联或访问权限。";

fn drive_path(path: &Path) -> bool {
    path.is_absolute()
        && matches!(path.components().next(), Some(Component::Prefix(p)) if matches!(p.kind(), Prefix::Disk(_)))
        && path.components().all(|c| match c {
            Component::ParentDir => false,
            Component::Normal(name) => !name.to_string_lossy().contains(':'),
            _ => true,
        })
}

fn resolve(text: &str) -> Result<String> {
    let path = Path::new(text);
    ensure!(
        drive_path(path) && !text.contains(char::is_control),
        INVALID
    );
    // Check the final target, including symlinks, before deciding how to open it.
    let canonical = path.canonicalize().ok().context(MISSING)?;
    let target = canonical.to_str().context(INVALID)?;
    let target = target.strip_prefix(r"\\?\").unwrap_or(target);
    ensure!(drive_path(Path::new(target)), INVALID);
    Ok(target.to_owned())
}

// Unknown types (including executables, shortcuts and scripts) can be selected
// in Explorer, but a Markdown link must never launch them.
fn viewable(path: &Path) -> bool {
    matches!(
        path.extension()
            .and_then(|e| e.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase()
            .as_str(),
        "pptx"
            | "docx"
            | "xlsx"
            | "pdf"
            | "odt"
            | "ods"
            | "odp"
            | "csv"
            | "tsv"
            | "txt"
            | "md"
            | "log"
            | "json"
            | "png"
            | "jpg"
            | "jpeg"
            | "webp"
            | "gif"
            | "bmp"
            | "mp4"
            | "mov"
            | "webm"
            | "mp3"
            | "wav"
            | "m4a"
    )
}

pub fn open(app: &tauri::AppHandle, text: &str, reveal: bool) -> Result<()> {
    let target = resolve(text)?;
    let path = Path::new(&target);
    let opener = app.opener();
    if !reveal
        && (path.is_dir() || viewable(path))
        && opener.open_path(&target, None::<&str>).is_ok()
    {
        return Ok(());
    }
    opener
        .reveal_item_in_dir(path)
        .map_err(|_| anyhow::anyhow!(FAILED))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_real_documents_and_handles_moved_files() {
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("Luna-沟通与任务执行规范 (2).PPTX");
        std::fs::write(&file, b"sample").unwrap();
        let name = file.to_str().unwrap();
        let absolute = resolve(name).unwrap();
        assert_eq!(
            Path::new(&absolute).canonicalize().unwrap(),
            file.canonicalize().unwrap()
        );
        assert!(viewable(Path::new(&absolute)));
        assert_eq!(resolve(&name.replace('\\', "/")).unwrap(), absolute);
        std::fs::remove_file(file).unwrap();
        assert_eq!(resolve(&absolute).unwrap_err().to_string(), MISSING);
    }

    #[test]
    fn no_network_paths_devices_streams_or_traversal() {
        for input in [
            r"\\server\share\a.pptx",
            r"\\?\C:\a.pdf",
            r"\\.\pipe\file",
            r"//server/a.pdf",
            "file://host/a",
            "https://example.org/a",
            r"C:relative.pdf",
            r"folder\a.pdf",
            r"C:\a.txt:b.pdf",
            r"C:\docs\..\file.pdf",
            "C:\\a\nb.pdf",
        ] {
            assert_eq!(resolve(input).unwrap_err().to_string(), INVALID, "{input}");
        }
    }

    #[test]
    fn only_known_viewer_formats_open_directly() {
        for name in ["a.Pdf", "slides.pptx", "a.png", "a.docX", "a.xlsx"] {
            assert!(viewable(Path::new(name)));
        }
        for name in [
            "fake.pdf.exe",
            "link.lnk",
            "file.cmd",
            "code.ps1",
            "link.url",
            "macro.pptm",
            "file",
        ] {
            assert!(!viewable(Path::new(name)));
        }
    }
}
