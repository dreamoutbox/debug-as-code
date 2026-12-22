use std::path::Path;
use std::path::PathBuf;
use std::process::Command;

/// Discovers the active Rust toolchain sysroot via `rustc --print sysroot`.
///
/// Returns `None` if `rustc` is unavailable, exits non-zero, or emits empty output.
#[must_use]
pub fn rustc_sysroot() -> Option<PathBuf> {
    let output = Command::new("rustc")
        .args(["--print", "sysroot"])
        .output()
        .ok()?;
    if !output.status.success() {
        tracing::debug!(status = ?output.status, "rustc --print sysroot exited non-zero");
        return None;
    }
    let sysroot = String::from_utf8(output.stdout).ok()?;
    let trimmed = sysroot.trim();
    if trimmed.is_empty() {
        return None;
    }
    Some(PathBuf::from(trimmed))
}

/// Locates `<sysroot>/lib/rustlib/etc/lldb_lookup.py` dynamically at runtime.
///
/// Returns `None` if `rustc` is unavailable or the script does not exist.
#[must_use]
pub fn lldb_lookup_script() -> Option<PathBuf> {
    let sysroot = rustc_sysroot()?;
    let candidate = sysroot
        .join("lib")
        .join("rustlib")
        .join("etc")
        .join("lldb_lookup.py");
    if candidate.is_file() {
        Some(candidate)
    } else {
        tracing::debug!(path = %candidate.display(), "lldb_lookup.py not found in rustc sysroot");
        None
    }
}

/// Resolves a potentially relative path against `base_dir` first, then the process directory.
///
/// Canonicalizes the resolved path when it exists on disk so debugger adapters receive
/// stable absolute paths for breakpoints and executables.
#[must_use]
pub fn resolve_path(base_dir: &Path, raw: &str) -> PathBuf {
    let raw_path = Path::new(raw);
    let candidate = if raw_path.is_absolute() {
        raw_path.to_path_buf()
    } else {
        let relative_to_base = base_dir.join(raw_path);
        if relative_to_base.exists() {
            relative_to_base
        } else {
            raw_path.to_path_buf()
        }
    };

    candidate.canonicalize().unwrap_or(candidate)
}
