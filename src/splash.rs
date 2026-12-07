//! Turns a [`Profile`] into a `splash serve` command line and runs it.

use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Result, bail};

use crate::profile::Profile;

/// The splash executable; `RIPPLE_SPLASH_BIN` overrides it (used by tests).
fn splash_bin() -> String {
    std::env::var("RIPPLE_SPLASH_BIN")
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "splash".into())
}

/// Locates the splash executable (a path, or a name searched in `PATH`) and
/// fails with an install hint when it is missing.
pub fn ensure_installed() -> Result<PathBuf> {
    let bin = splash_bin();
    let found = if bin.contains(std::path::MAIN_SEPARATOR) {
        Some(PathBuf::from(&bin)).filter(|p| is_executable(p))
    } else {
        std::env::var_os("PATH").and_then(|paths| {
            std::env::split_paths(&paths)
                .map(|dir| dir.join(&bin))
                .find(|p| is_executable(p))
        })
    };
    match found {
        Some(p) => Ok(p),
        None => bail!("未找到 splash 命令（{bin}），请先安装 splash 并确认它在 PATH 中"),
    }
}

#[cfg(unix)]
fn is_executable(p: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    p.metadata()
        .map(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        .unwrap_or(false)
}

#[cfg(not(unix))]
fn is_executable(p: &Path) -> bool {
    p.is_file() || p.with_extension("exe").is_file()
}

/// Arguments after `splash`, starting with `serve`.
pub fn build_args(p: &Profile) -> Result<Vec<String>> {
    let Some(model) = p.model.as_deref().filter(|m| !m.is_empty()) else {
        bail!("缺少模型 ID（--model）");
    };
    if p.mmproj.is_some() {
        if p.model_dir.is_none() {
            bail!("--mmproj 需要同时指定模型目录（--model-dir）");
        }
        if p.language_only {
            bail!("--mmproj 与 --language-only 不能同时使用");
        }
    }
    let mut args: Vec<String> = vec!["serve".into(), "--model".into(), model.into()];
    fn opt(args: &mut Vec<String>, flag: &str, v: &Option<String>) {
        if let Some(v) = v.as_deref().filter(|v| !v.is_empty()) {
            args.push(flag.into());
            args.push(v.into());
        }
    }
    opt(&mut args, "--model-dir", &p.model_dir);
    opt(&mut args, "--draft-model", &p.draft_model);
    opt(&mut args, "--mmproj", &p.mmproj);
    for (flag, on) in [
        ("--language-only", p.language_only),
        ("--offline", p.offline),
        ("--persistent-cache", p.persistent_cache),
    ] {
        if on {
            args.push(flag.into());
        }
    }
    opt(&mut args, "--max-memory", &p.max_memory);
    opt(&mut args, "--max-context", &p.max_context);
    if let Some(port) = p.port {
        args.push("--port".into());
        args.push(port.to_string());
    }
    if let Some(name) = p.served_model_name.as_deref().filter(|n| !n.is_empty()) {
        args.push("--served-model-name".into());
        args.push(name.into());
        args.push("--announce-served-name".into());
    }
    args.extend(p.extra_args.iter().cloned());
    Ok(args)
}

/// Multi-line, shell-quoted rendering: one option per line.
pub fn format_command(args: &[String]) -> String {
    let mut lines: Vec<String> = Vec::new();
    let mut cur: Vec<String> = Vec::new();
    // args[0] is "serve" and stays on the first line with --model.
    for (i, a) in args.iter().enumerate() {
        if i > 1 && a.starts_with("--") && !cur.is_empty() {
            lines.push(cur.join(" "));
            cur.clear();
        }
        cur.push(shlex::try_quote(a).map_or_else(|_| a.clone(), |q| q.into_owned()));
    }
    if !cur.is_empty() {
        lines.push(cur.join(" "));
    }
    format!("splash {}", lines.join(" \\\n  "))
}

/// Prints the command and, unless `dry_run`, replaces this process with splash
/// (on Unix), so Ctrl+C and output behave exactly as if splash was run directly.
pub fn launch(p: &Profile, dry_run: bool) -> Result<()> {
    let args = build_args(p)?;
    println!("\n将执行:\n  {}\n", format_command(&args));
    if dry_run {
        return Ok(());
    }
    let bin = splash_bin();
    let mut cmd = Command::new(&bin);
    cmd.args(&args);
    run(cmd, &bin)
}

#[cfg(unix)]
fn run(mut cmd: Command, bin: &str) -> Result<()> {
    use std::io::Write;
    use std::os::unix::process::CommandExt;
    std::io::stdout().flush().ok();
    let err = cmd.exec();
    if err.kind() == std::io::ErrorKind::NotFound {
        bail!("找不到 {bin} 命令，请确认 splash 已安装并在 PATH 中");
    }
    bail!("启动 {bin} 失败: {err}")
}

#[cfg(not(unix))]
fn run(mut cmd: Command, bin: &str) -> Result<()> {
    let status = match cmd.status() {
        Ok(s) => s,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            bail!("找不到 {bin} 命令，请确认 splash 已安装并在 PATH 中")
        }
        Err(e) => bail!("启动 {bin} 失败: {e}"),
    };
    std::process::exit(status.code().unwrap_or(1));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn full() -> Profile {
        Profile {
            model: Some("unsloth/Inkling-2-Mini-GGUF".into()),
            model_dir: Some("/m".into()),
            draft_model: Some("/d".into()),
            offline: true,
            max_memory: Some("16G".into()),
            max_context: Some("100K".into()),
            port: Some(9000),
            served_model_name: Some("inkling".into()),
            persistent_cache: true,
            extra_args: vec!["--no-webui".into()],
            ..Default::default()
        }
    }

    #[test]
    fn builds_full_command() {
        let args = build_args(&full()).unwrap();
        assert_eq!(
            args.join(" "),
            "serve --model unsloth/Inkling-2-Mini-GGUF --model-dir /m --draft-model /d \
             --offline --persistent-cache --max-memory 16G --max-context 100K --port 9000 \
             --served-model-name inkling --announce-served-name --no-webui"
        );
    }

    #[test]
    fn vision_flags() {
        let mut p = full();
        p.mmproj = Some("/m/mmproj.gguf".into());
        let args = build_args(&p).unwrap().join(" ");
        assert!(args.contains("--draft-model /d --mmproj /m/mmproj.gguf --offline"));

        p.language_only = true;
        assert!(
            build_args(&p).is_err(),
            "mmproj conflicts with language-only"
        );

        p.mmproj = None;
        let args = build_args(&p).unwrap().join(" ");
        assert!(args.contains("--draft-model /d --language-only --offline"));
    }

    #[test]
    fn mmproj_requires_model_dir() {
        let p = Profile {
            model: Some("a/b".into()),
            mmproj: Some("/x.gguf".into()),
            ..Default::default()
        };
        assert!(build_args(&p).is_err());
    }

    #[test]
    fn minimal_command() {
        let p = Profile {
            model: Some("a/b".into()),
            ..Default::default()
        };
        assert_eq!(build_args(&p).unwrap(), ["serve", "--model", "a/b"]);
    }

    #[test]
    fn requires_model() {
        assert!(build_args(&Profile::default()).is_err());
    }

    #[test]
    fn formats_one_option_per_line_with_quoting() {
        let p = Profile {
            model: Some("a/b".into()),
            model_dir: Some("/path with space".into()),
            offline: true,
            ..Default::default()
        };
        let s = format_command(&build_args(&p).unwrap());
        assert_eq!(
            s,
            "splash serve --model a/b \\\n  --model-dir '/path with space' \\\n  --offline"
        );
    }
}
