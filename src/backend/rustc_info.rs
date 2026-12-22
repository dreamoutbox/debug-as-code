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

/// Locates `<sysroot>/lib/rustlib/etc` dynamically at runtime.
///
/// Returns `None` if `rustc` is unavailable or the directory does not exist.
#[must_use]
pub fn rust_etc_dir() -> Option<PathBuf> {
    let candidate = rustc_sysroot()?.join("lib").join("rustlib").join("etc");
    if candidate.is_dir() {
        Some(candidate)
    } else {
        tracing::debug!(path = %candidate.display(), "rustlib/etc directory not found in rustc sysroot");
        None
    }
}

/// Locates `<sysroot>/lib/rustlib/src/rust` dynamically at runtime.
///
/// Returns `None` if `rustc` is unavailable or the Rust source directory is not installed.
#[must_use]
pub fn rust_src_dir() -> Option<PathBuf> {
    let candidate = rustc_sysroot()?
        .join("lib")
        .join("rustlib")
        .join("src")
        .join("rust");
    if candidate.is_dir() {
        Some(candidate)
    } else {
        tracing::debug!(path = %candidate.display(), "rustlib/src/rust directory not found in rustc sysroot");
        None
    }
}

/// Discovers the active Rust compiler commit hash from `rustc -vV`.
///
/// Returns `None` if `rustc` is unavailable, exits non-zero, or omits `commit-hash:`.
#[must_use]
pub fn rustc_commit_hash() -> Option<String> {
    let output = Command::new("rustc").arg("-vV").output().ok()?;
    if !output.status.success() {
        tracing::debug!(status = ?output.status, "rustc -vV exited non-zero");
        return None;
    }
    let stdout = String::from_utf8(output.stdout).ok()?;
    parse_commit_hash(&stdout)
}

pub(crate) fn parse_commit_hash(rustc_vv_output: &str) -> Option<String> {
    for line in rustc_vv_output.lines() {
        let Some(rest) = line.strip_prefix("commit-hash:") else {
            continue;
        };
        let hash = rest.trim();
        if !hash.is_empty() {
            return Some(hash.to_owned());
        }
    }
    None
}

/// Locates `<sysroot>/lib/rustlib/etc/lldb_lookup.py` dynamically at runtime.
///
/// Returns `None` if `rustc` is unavailable or the script does not exist.
#[must_use]
pub fn lldb_lookup_script() -> Option<PathBuf> {
    let candidate = rust_etc_dir()?.join("lldb_lookup.py");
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
